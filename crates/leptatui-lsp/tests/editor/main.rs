//! End-to-end editor checks. Reuse one indexed workspace per suite.
mod client;
mod formatting;
#[allow(unused_imports)]
#[path = "../../src/protocol.rs"]
mod protocol;
mod stylesheet;
mod view;

use client::Client;
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command};
use url::Url;

const SOURCE: &str = include_str!("fixtures/main.rs");
const EXTRA: &str = include_str!("fixtures/extra.rs");

fn main() {
    if formatting::run_helper() {
        return;
    }
    let filter = env::args().nth(1).unwrap_or_default();
    let mut count = 0;
    for (name, run) in [
        ("view", view::run as fn(&mut Editor)),
        ("stylesheet", stylesheet::run),
        ("renamed", stylesheet::renamed),
        ("formatting", formatting::run),
        ("mixed", formatting::mixed),
    ] {
        if !name.contains(&filter) {
            continue;
        }
        count += 1;
        if name == "mixed" && Command::new("leptosfmt").arg("--version").output().is_err() {
            println!("Skipping mixed formatting (leptosfmt unavailable)");
            continue;
        }
        println!("Running {name}");
        run(&mut Editor::new(name));
    }
    if "lifecycle".contains(&filter) {
        count += 1;
        formatting::lifecycle()
    }
    assert!(count > 0, "Unknown editor suite {filter}");
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

fn uri(path: &Path) -> String {
    Url::from_file_path(path).unwrap().into()
}

struct Editor {
    client: Client,
    project: tempfile::TempDir,
    uri: String,
    extra_uri: String,
    extra: String,
    version: u64,
}

impl Editor {
    fn new(suite: &str) -> Self {
        let project = tempfile::tempdir().unwrap();
        let dir = project.path().canonicalize().unwrap().join("workspace");
        let renamed = suite == "renamed";
        let dependency = if renamed { "terminal-ui" } else { "leptatui" };
        let original = if renamed { "fn main() {}" } else { SOURCE };
        let mut extra = EXTRA.to_owned();
        if suite == "stylesheet" {
            extra.push_str(include_str!("fixtures/palette.rs"))
        }
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            format!(
                r#"[package]
name = "view-editor-fixture"
version = "0.0.0"
edition = "2024"
[dependencies]
{dependency} = {{ package = "leptatui", path = {} }}
"#,
                json!(root().join("crates/leptatui"))
            ),
        )
        .unwrap();
        fs::copy(root().join("Cargo.lock"), dir.join("Cargo.lock")).unwrap();
        let main = dir.join("src/main.rs");
        let other = dir.join("src/extra.rs");
        fs::write(&main, original).unwrap();
        fs::write(&other, &extra).unwrap();
        compile(&dir, false);
        // Keep compiler checks outside the tree watched by rust-analyzer.
        let check = project.path().join("check");
        fs::create_dir_all(check.join("src")).unwrap();
        for file in ["Cargo.toml", "Cargo.lock"] {
            fs::copy(dir.join(file), check.join(file)).unwrap();
        }
        let mut client = Client::new(&dir, suite);
        let uri = uri(&main);
        client.open(&uri, original);
        Self {
            client,
            project,
            uri,
            extra_uri: crate::uri(&other),
            extra,
            version: 0,
        }
    }

    fn check(&self, source: &str) {
        self.check_pair(source, &self.extra)
    }

    fn check_pair(&self, source: &str, extra: &str) {
        let dir = self.project.path().join("check");
        let main = dir.join("src/main.rs");
        let other = dir.join("src/extra.rs");
        fs::write(&main, source).unwrap();
        fs::write(&other, extra).unwrap();
        compile(&dir, true);
    }

    fn change(&mut self, s: &str) {
        self.version += 1;
        self.client.change(&self.uri, self.version, s);
    }

    fn query(
        &mut self,
        method: &str,
        s: &str,
        needle: &str,
        end: bool,
        mut params: Value,
    ) -> Result<Value, Value> {
        self.change(s);
        let offset = s
            .find(needle)
            .unwrap_or_else(|| panic!("Missing {needle:?} in {s}"))
            + if end { needle.len() } else { 0 };
        let before = &s[..offset];
        params["textDocument"] = json!({"uri":self.uri});
        params["position"] = json!({"line":before.matches('\n').count(),"character":before.rsplit('\n').next().unwrap().encode_utf16().count()});
        self.client
            .request(&format!("textDocument/{method}"), params)
    }

    fn at(&mut self, method: &str, s: &str, needle: &str) -> Value {
        self.query(method, s, needle, false, json!({})).unwrap()
    }

    fn refs(&mut self, s: &str, needle: &str, end: bool, include: bool) -> Value {
        self.query(
            "references",
            s,
            needle,
            end,
            json!({"context":{"includeDeclaration":include}}),
        )
        .unwrap()
    }

    fn rename(&mut self, s: &str, needle: &str, end: bool, new: &str) -> Result<Value, Value> {
        self.query("rename", s, needle, end, json!({"newName":new}))
    }

    fn items(&mut self, s: &str, needle: &str) -> Vec<Value> {
        let mut result = self
            .query("completion", s, needle, true, json!({}))
            .unwrap();
        if result.is_object() {
            result = result["items"].take()
        }
        serde_json::from_value(result).unwrap()
    }

    fn item(&mut self, s: &str, needle: &str, name: &str) -> Value {
        let items = self.items(s, needle);
        items
            .iter()
            .find(|i| label(i) == name || label(i).starts_with(&format!("{name} ")))
            .unwrap_or_else(|| {
                panic!(
                    "Missing {name} at {needle:?}: {:?}",
                    items.iter().map(label).collect::<Vec<_>>()
                )
            })
            .clone()
    }

    fn labels(&mut self, s: &str, needle: &str) -> std::collections::HashSet<String> {
        self.items(s, needle)
            .iter()
            .map(|i| short_label(i).to_owned())
            .collect()
    }

    fn resolve(&mut self, item: &Value) -> Value {
        self.client
            .request("completionItem/resolve", item.clone())
            .unwrap()
    }
}

fn compile(dir: &Path, offline: bool) {
    let mut cmd = Command::new(env!("CARGO"));
    cmd.current_dir(dir)
        .args(["check", "--quiet", "--target-dir"])
        .arg(root().join("target"));
    if offline {
        cmd.arg("--offline");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn label(i: &Value) -> &str {
    i["label"].as_str().unwrap()
}

fn short_label(i: &Value) -> &str {
    label(i).split('(').next().unwrap().trim()
}

fn array(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}

fn offset(s: &str, p: &Value) -> usize {
    let line = p["line"].as_u64().unwrap() as usize;
    let start = s
        .split_inclusive('\n')
        .take(line)
        .map(str::len)
        .sum::<usize>();
    let units = p["character"].as_u64().unwrap() as usize;
    let utf16: Vec<_> = s[start..].encode_utf16().take(units).collect();
    start + String::from_utf16(&utf16).unwrap().len()
}

fn expand(text: &str) -> String {
    use regex::Regex;
    use std::sync::LazyLock;
    static PLACEHOLDER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\$\{\d+:([^}]*)\}").unwrap());
    static ESCAPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\([\\$}])").unwrap());
    ESCAPE
        .replace_all(
            &PLACEHOLDER.replace_all(&text.replace("$0", ""), "$1"),
            "$1",
        )
        .into_owned()
}

fn apply(s: &str, item: &Value) -> String {
    let mut edits = vec![item["textEdit"].clone()];
    if item["insertTextFormat"] == 2 {
        edits[0]["newText"] = json!(expand(edits[0]["newText"].as_str().unwrap()))
    }
    if let Some(more) = item["additionalTextEdits"].as_array() {
        edits.extend_from_slice(more)
    }
    apply_edits(s, &edits)
}

fn apply_edits(s: &str, edits: &[Value]) -> String {
    let mut edits: Vec<_> = edits
        .iter()
        .map(|edit| {
            let range = ["range", "replace", "insert"]
                .iter()
                .find_map(|key| edit.get(key))
                .unwrap();
            (
                offset(s, &range["start"]),
                offset(s, &range["end"]),
                edit["newText"].as_str().unwrap(),
            )
        })
        .collect();
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut result = s.to_string();
    for (start, end, text) in edits {
        result.replace_range(start..end, text)
    }
    result
}

fn present(v: &Value) -> bool {
    !v.is_null()
        && v.as_array().is_none_or(|a| !a.is_empty())
        && v.as_object().is_none_or(|o| !o.is_empty())
}
