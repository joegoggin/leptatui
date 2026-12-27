use super::*;
use std::{
    io::BufReader,
    process::{Child, Stdio},
    sync::mpsc::{Receiver, channel},
    thread,
    time::{Duration, Instant},
};
const TIMEOUT: Duration = Duration::from_secs(180);

pub struct Client {
    child: Child,
    messages: Receiver<Value>,
    sequence: u64,
    pub diagnostics: Vec<Value>,
}

impl Client {
    pub fn new(dir: &Path, suite: &str) -> Self {
        let mut cmd = Command::new(
            env::var_os("LEPTATUI_LSP")
                .unwrap_or_else(|| env!("CARGO_BIN_EXE_leptatui-lsp").into()),
        );
        if suite == "lifecycle" {
            formatting::configure(&mut cmd, dir)
        }
        if env::var_os("LEPTATUI_LSP_DEBUG").is_none() {
            cmd.stderr(Stdio::null());
        }
        let mut child = cmd
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let (tx, messages) = channel();
        thread::spawn(move || {
            while let Some(msg) = protocol::read(&mut reader).unwrap() {
                if tx.send(msg).is_err() {
                    break;
                }
            }
        });
        let mut c = Self {
            child,
            messages,
            sequence: 0,
            diagnostics: vec![],
        };
        let snippets = suite != "renamed";
        let mut options = json!({"cargo":{"targetDir":root().join("target")},"checkOnSave":false});
        if suite == "mixed" {
            options["rustfmt"] = json!({"overrideCommand":["leptosfmt","--stdin","--rustfmt"]})
        }
        let commands = if snippets {
            vec!["editor.action.triggerSuggest"]
        } else {
            vec![]
        };
        let capabilities = json!({
            "experimental": {
                "serverStatusNotification": true,
                "commands": {"commands": commands}
            },
            "textDocument": {
                "publishDiagnostics": {"versionSupport": true},
                "completion": {
                    "completionItem": {
                        "snippetSupport": snippets,
                        "insertReplaceSupport": true,
                        "resolveSupport": {
                            "properties": ["documentation", "detail", "additionalTextEdits"]
                        }
                    }
                }
            }
        });
        c.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": uri(dir),
                "capabilities": capabilities,
                "initializationOptions": options
            }),
        )
        .unwrap();
        c.send("initialized", json!({}));
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let m = c.receive(deadline);
            if m["method"] == "experimental/serverStatus" && m["params"]["quiescent"] == true {
                break;
            }
        }
        c
    }

    fn write(&mut self, msg: Value) {
        protocol::write(self.child.stdin.as_mut().unwrap(), &msg).unwrap()
    }

    pub fn send(&mut self, method: &str, params: Value) {
        self.write(json!({"jsonrpc":"2.0","method":method,"params":params}))
    }

    pub fn open(&mut self, uri: &str, s: &str) {
        self.send(
            "textDocument/didOpen",
            json!({"textDocument":{"uri":uri,"languageId":"rust","version":0,"text":s}}),
        )
    }

    pub fn change(&mut self, uri: &str, version: u64, s: &str) {
        self.diagnostics.clear();
        self.send(
            "textDocument/didChange",
            json!({"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":s}]}),
        )
    }

    fn receive(&mut self, deadline: Instant) -> Value {
        let msg = self
            .messages
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("LSP timed out or exited");
        if msg.get("method").is_some() && msg.get("id").is_some() {
            self.write(json!({"jsonrpc":"2.0","id":msg["id"],"result":null}))
        }
        if msg["method"] == "textDocument/publishDiagnostics" {
            self.diagnostics.push(msg["params"].clone())
        }
        msg
    }

    pub fn errors(&mut self, uri: &str, version: u64) -> Vec<Value> {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(d) = self
                .diagnostics
                .iter()
                .find(|d| d["uri"] == uri && d["version"] == version)
            {
                return array(&d["diagnostics"])
                    .iter()
                    .filter(|i| i["severity"] == 1)
                    .cloned()
                    .collect();
            }
            self.receive(deadline);
        }
    }

    pub fn start(&mut self, method: &str, params: &Value) -> u64 {
        self.sequence += 1;
        self.write(json!({"jsonrpc":"2.0","id":self.sequence,"method":method,"params":params}));
        self.sequence
    }

    pub fn response(&mut self, id: u64, timeout: Duration) -> Value {
        let deadline = Instant::now() + timeout;
        loop {
            let m = self.receive(deadline);
            if m.get("method").is_none() && m["id"] == id {
                return m;
            }
        }
    }

    pub fn request(&mut self, method: &str, params: Value) -> Result<Value, Value> {
        for attempt in 0..=5 {
            let id = self.start(method, &params);
            let mut m = self.response(id, TIMEOUT);
            if m["error"]["code"] == -32801 && attempt < 5 {
                continue;
            }
            if let Some(e) = m.get("error") {
                assert!(m.get("result").is_none());
                return Err(e.clone());
            }
            return Ok(m["result"].take());
        }
        unreachable!()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        if !thread::panicking() && self.child.try_wait().ok() == Some(None) {
            self.request("shutdown", Value::Null).unwrap();
            self.send("exit", Value::Null);
            for _ in 0..100 {
                if self.child.try_wait().unwrap().is_some() {
                    return;
                }
                thread::sleep(Duration::from_millis(100))
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
