use super::*;
use std::{
    io, thread,
    time::{Duration, Instant},
};

fn options(uri: &str, size: u32) -> Value {
    json!({"textDocument":{"uri":uri},"options":{"tabSize":size,"insertSpaces":true}})
}

fn format(e: &mut Editor, s: &str, size: u32) -> String {
    e.change(s);
    let result = e
        .client
        .request("textDocument/formatting", options(&e.uri, size))
        .unwrap();
    if result.is_null() {
        return s.to_owned();
    }
    apply_edits(s, array(&result))
}

fn verify(e: &mut Editor, s: &str, expected: &[&str]) {
    let after = format(e, s, 4);
    assert_ne!(after, s);
    for part in expected {
        assert!(after.contains(part), "{after}")
    }
    e.check(&after);
    e.change(&after);
    let edits = e
        .client
        .request("textDocument/formatting", options(&e.uri, 4))
        .unwrap();
    assert!(edits.is_null() || edits == json!([]), "{edits}");
}

pub fn run(e: &mut Editor) {
    let s=SOURCE.replace("fn main() {","fn main(){let number=1+2; let _=number; stylesheet!{H1{fg:Color::Cyan;} H2{fg:Color::Blue;} .shell{padding:TuiSpacing::uniform( 1 ); @media(max-width:60){display:Display::Flex;}}};");
    verify(
        e,
        &s,
        &[
            "let number = 1 + 2;",
            "    stylesheet! {\n        H1 { fg: Color::Cyan; }\n\n        H2 { fg: Color::Blue; }",
            "            @media (max-width: 60) {\n                display: Display::Flex;\n            }",
        ],
    );
    let s = SOURCE.to_owned()
        + "
use leptatui::stylesheet as styles;

fn local_styles(){styles!{@mixin chrome{fg:Color::Cyan;} H1{
// Keep this note.
@include chrome; padding:TuiSpacing::new(1,2,3,4); // Keep this too.
}};}
";
    verify(
        e,
        &s,
        &[
            "// Keep this note.",
            "padding: TuiSpacing::new(1, 2, 3, 4); // Keep this too.",
            "@mixin chrome {\n            fg: Color::Cyan;\n        }",
        ],
    );
    let s = SOURCE.replace(
        "fn main() {",
        "fn main() { stylesheet! { H1 { fg: Color::Red } };",
    );
    assert!(format(e, &s, 4).contains("stylesheet! { H1 { fg: Color::Red } }"));
    let s = SOURCE.replace(
        "fn main() {",
        "fn main() { stylesheet! { H1{fg:Color::Cyan;bg:Color::Black;} };",
    );
    let after = format(e, &s, 2);
    assert!(after.contains("    stylesheet! {\n      H1 {\n        fg: Color::Cyan;\n        bg: Color::Black;\n      }\n    }"));
    e.check(&after);
}

pub fn mixed(e: &mut Editor) {
    let s = SOURCE.to_owned()
        + r#"

fn formatted_view()->impl IntoView{stylesheet!{H1{fg:Color::Cyan;}};view!{<Div><Text>"Hello"</Text><Button>"Go"</Button></Div>}}
"#;
    verify(
        e,
        &s,
        &[
            "fn formatted_view() -> impl IntoView {",
            "stylesheet! {\n        H1 { fg: Color::Cyan; }\n    }",
            "view! {\n        <Div>",
        ],
    );
}

// Launch this test executable under two names so the proxy sees a deterministic
// analyzer and a formatter that blocks until the editor gets its response.

pub fn configure(cmd: &mut Command, dir: &Path) {
    let executable = env::current_exe().unwrap();
    let path = env::var_os("PATH").unwrap();
    let search =
        env::join_paths(std::iter::once(dir.to_owned()).chain(env::split_paths(&path))).unwrap();
    for name in ["analyzer", "rustfmt"] {
        fs::copy(
            &executable,
            dir.join(format!("{name}{}", env::consts::EXE_SUFFIX)),
        )
        .unwrap();
    }
    cmd.env(
        "RUST_ANALYZER",
        dir.join(format!("analyzer{}", env::consts::EXE_SUFFIX)),
    )
    .env("PATH", search)
    .env("EDITOR_TEST_PATH", path)
    .env("EDITOR_TEST_DIR", dir);
}

fn wait(path: &Path, seconds: u64) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !path.exists() {
        assert!(Instant::now() < deadline, "Timed out waiting for {path:?}");
        thread::sleep(Duration::from_millis(10))
    }
}

pub fn run_helper() -> bool {
    let Some(dir) = env::var_os("EDITOR_TEST_DIR") else {
        return false;
    };
    let dir = Path::new(&dir);
    if env::current_exe().unwrap().file_stem().unwrap() == "rustfmt" {
        fs::write(dir.join("ready"), "").unwrap();
        wait(&dir.join("release"), 10);
        let path = env::var_os("EDITOR_TEST_PATH").unwrap();
        let real = env::split_paths(&path)
            .map(|p| p.join(format!("rustfmt{}", env::consts::EXE_SUFFIX)))
            .find(|p| p.is_file())
            .unwrap();
        let status = Command::new(real)
            .args(env::args_os().skip(1))
            .env("PATH", path)
            .status()
            .unwrap();
        std::process::exit(status.code().unwrap_or(1));
    }
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while let Some(m) = protocol::read(&mut input).unwrap() {
        let method = m["method"].as_str().unwrap_or_default();
        if method == "exit" {
            break;
        }
        if method == "initialized" {
            protocol::write(&mut output,&json!({"jsonrpc":"2.0","method":"experimental/serverStatus","params":{"quiescent":true}})).unwrap()
        }
        if let Some(id) = m.get("id") {
            if matches!(method, "textDocument/rename" | "textDocument/references")
                && fs::read_to_string(dir.join("delay")).as_deref().ok() == Some(method)
            {
                fs::write(dir.join("ready"), "").unwrap();
                // Wait until the proxy has forwarded the interrupting notification.
                let notification = protocol::read(&mut input).unwrap().unwrap();
                assert!(matches!(
                    notification["method"].as_str(),
                    Some("$/cancelRequest" | "textDocument/didChange")
                ));
            }
            let result = match method {
                "initialize" => json!({"capabilities":{"documentFormattingProvider":true}}),
                "textDocument/formatting" => json!([]),
                "textDocument/rename" => module_edit(dir),
                _ => Value::Null,
            };
            protocol::write(
                &mut output,
                &json!({"jsonrpc":"2.0","id":id,"result":result}),
            )
            .unwrap()
        }
    }
    true
}

/// Builds the analyzer's versioned module edit and file rename.
///
/// # Arguments
///
/// * `dir` — Workspace containing the module.
///
/// # Returns
///
/// A workspace edit in execution order.
fn module_edit(dir: &Path) -> Value {
    json!({"documentChanges": [
        {"textDocument":{"uri":uri(&dir.join("main.rs")), "version":0},
         "edits":[{"range":{"start":{"line":0,"character":4},
                            "end":{"line":0,"character":7}}, "newText":"new"}]},
        {"kind":"rename","oldUri":uri(&dir.join("old.rs")),"newUri":uri(&dir.join("new.rs"))}
    ]})
}

/// Checks that ordinary renames pass through the proxy unchanged.
///
/// # Example Under Test
///
/// Rename `mod old;` to `mod new;`.
///
/// # Assertions
///
/// The document version, text edit and file rename survive in order.
fn module_rename() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path().canonicalize().unwrap();
    let mut client = Client::new(&dir, "lifecycle");
    let file = uri(&dir.join("main.rs"));
    client.open(&file, "mod old;");
    let result = client
        .request(
            "textDocument/rename",
            json!({
                "textDocument":{"uri":file},"position":{"line":0,"character":4},"newName":"new"
            }),
        )
        .unwrap();
    assert_eq!(result, module_edit(&dir));
}

/// Checks interrupted requests against a delayed analyzer.
///
/// # Example Under Test
///
/// Cancel a rename or edit the document during a fallback references request.
///
/// # Assertions
///
/// Both methods reject cancellation and stale results with distinct error codes.
fn interrupted_requests() {
    for method in ["textDocument/rename", "textDocument/references"] {
        for cancel in [true, false] {
            let project = tempfile::tempdir().unwrap();
            let dir = project.path().canonicalize().unwrap();
            fs::write(dir.join("delay"), method).unwrap();
            let mut client = Client::new(&dir, "lifecycle");
            let file = uri(&dir.join("main.rs"));
            client.open(&file, "mod old;");
            let mut params =
                json!({"textDocument":{"uri":file},"position":{"line":0,"character":4}});
            if method == "textDocument/rename" {
                params["newName"] = json!("new");
            } else {
                params["context"] = json!({"includeDeclaration":true});
            }
            let id = client.start(method, &params);
            wait(&dir.join("ready"), 5);
            if cancel {
                client.send("$/cancelRequest", json!({"id":id}));
            } else {
                client.change(&file, 1, "mod changed;");
            }
            let msg = client.response(id, Duration::from_secs(5));
            assert_eq!(
                msg["error"]["code"],
                if cancel { -32800 } else { -32801 },
                "{method}: {msg}"
            );
        }
    }
}

pub fn lifecycle() {
    interrupted_requests();
    module_rename();
    for cancel in [true, false] {
        let project = tempfile::tempdir().unwrap();
        let dir = project.path().canonicalize().unwrap();
        let file = dir.join("main.rs");
        let uri = uri(&file);
        let s = "fn main() { stylesheet! { H1 { fg: Color::Cyan; } } }";
        fs::write(file, s).unwrap();
        let mut client = Client::new(&dir, "lifecycle");
        client.open(&uri, s);
        let id = client.start("textDocument/formatting", &options(&uri, 4));
        wait(&dir.join("ready"), 5);
        if cancel {
            client.send("$/cancelRequest", json!({"id":id}))
        } else {
            client.change(&uri, 1, &format!("{s}\n"))
        }
        let msg = client.response(id, Duration::from_secs(5));
        fs::write(dir.join("release"), "").unwrap();
        assert_eq!(
            msg["error"]["code"],
            if cancel { -32800 } else { -32801 },
            "{msg}"
        );
    }
}
