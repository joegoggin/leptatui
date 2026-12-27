use super::*;
const TAG: &str = "<Greeting title={person.name.clone()} />";

pub fn run(e: &mut Editor) {
    tag_shapes(e);
    snippets(e);
    completions(e);
    navigation(e);
    diagnostics(e);
}

fn tag_shapes(e: &mut Editor) {
    let paired = [
        "Block",
        "Div",
        "Form",
        "Text",
        "H1",
        "H2",
        "H3",
        "H4",
        "H5",
        "H6",
        "Paragraph",
        "Link",
        "A",
        "Routes",
        "ParentRoute",
        "CodeBlock",
        "OrderedList",
        "UnorderedList",
        "ListItem",
        "Table",
        "TableHead",
        "TableBody",
        "TableRow",
        "TableCell",
        "Button",
    ];
    let leaves = [
        "Input",
        "TextArea",
        "Image",
        "ProgressBar",
        "Markdown",
        "Outlet",
        "Route",
    ];
    for name in paired.into_iter().chain(leaves) {
        let s = SOURCE.replace(TAG, &format!("<{name}"));
        let item = e.item(&s, &format!("            <{name}"), name);
        let expected = if paired.contains(&name) {
            format!("<{name}>$0</{name}>")
        } else {
            format!("<{name} $0 />")
        };
        assert_eq!(item["textEdit"]["newText"], expected);
        assert!(!apply(&s, &item).contains("<<"));
    }
    for name in ["Panel", "RepeatPanel", "MutPanel", "DefaultPanel"] {
        let prefix = &name[..3];
        let s = SOURCE.replace(TAG, prefix);
        let item = e.item(&s, &format!("            {prefix}"), name);
        assert_eq!(item["textEdit"]["newText"], format!("<{name}>$0</{name}>"));
        let result = apply(&s, &item).replace(
            &format!("<{name}></{name}>"),
            &format!("<{name}><Text>\"Child\"</Text></{name}>"),
        );
        e.check(&result);
    }
    let s = SOURCE
        .replace("mod extra;", "mod extra;\nuse extra::Panel as Wrapper;")
        .replace(TAG, "<Wrap");
    assert_eq!(
        e.item(&s, "<Wrap", "Wrapper")["textEdit"]["newText"],
        "<Wrapper>$0</Wrapper>"
    );
    let s = SOURCE
        .replacen(
            "#[prop(into)] title: String,",
            "#[prop(into)] title: String, children: Children,",
            1,
        )
        .replace(TAG, "<Gree");
    assert_eq!(
        e.item(&s, "<Gree", "Greeting")["textEdit"]["newText"],
        "<Greeting>$0</Greeting>"
    );
    for (original, expected) in [
        ("<For />", "<Form></Form>"),
        ("<For>", "<Form></Form>"),
        (r#"<For class="panel" />"#, r#"<Form class="panel"></Form>"#),
        (
            r#"<For class="panel"><Text>"Nested"</Text></For>"#,
            r#"<Form class="panel"><Text>"Nested"</Text></Form>"#,
        ),
        (
            r#"<For><Text>"Nested"</Text></Form>"#,
            r#"<Form><Text>"Nested"</Text></Form>"#,
        ),
    ] {
        let s = SOURCE.replace(TAG, original);
        let result = apply(&s, &e.item(&s, "<For", "Form"));
        assert!(result.contains(expected), "{result}");
        assert_eq!(result.matches("</Form>").count(), 1);
    }
}

fn snippets(e: &mut Editor) {
    let s = SOURCE.replace(TAG, r#"<For><Text>"Child"</Text></For>"#);
    let item = e.item(&s, "<For", "Form");
    let resolved = e.resolve(&item);
    assert_eq!(resolved["textEdit"], item["textEdit"]);
    assert_eq!(resolved["data"], item["data"]);
    let result = apply(&s, &resolved);
    assert!(result.contains(r#"<Form><Text>"Child"</Text></Form>"#));
    e.check(&result);
    for (input, needle) in [
        ("", "<Div>\n            "),
        ("<Pan", "<Pan"),
        ("<  For />", "< "),
    ] {
        let s = SOURCE.replace(TAG, input);
        let item = e.item(&s, needle, "Form");
        let resolved = e.resolve(&item);
        if input != "<  For />" {
            assert_eq!(resolved["textEdit"]["newText"], "<Form>$0</Form>")
        }
        assert!(apply(&s, &resolved).contains("<Form></Form>"));
    }
    let s = SOURCE.replace(TAG, "{Pane}");
    assert!(
        !e.item(&s, "{Pane", "Panel")["textEdit"]["newText"]
            .as_str()
            .unwrap()
            .starts_with('<')
    );
    let s = SOURCE.replace("</Div>", "</Di");
    assert_eq!(e.item(&s, "</Di", "Div")["textEdit"]["newText"], "Div");
    for (input, needle, name, text) in [
        ("<For", "<For", "Form", "<Form>$0</Form>"),
        ("<Inp", "<Inp", "Input", "<Input $0 />"),
        ("Gree", "            Gree", "Greeting", "<Greeting $0 />"),
    ] {
        let s = SOURCE.replace(TAG, input);
        let item = e.item(&s, needle, name);
        assert_eq!(item["textEdit"]["newText"], text);
        assert_eq!(item["insertTextFormat"], 2);
    }
    e.client
        .request(
            "textDocument/completion",
            json!({"textDocument":{"uri":"not a URI"},"position":{"line":0,"character":0}}),
        )
        .unwrap_err();
    for (prefix, name) in [("vie", "view!"), ("stylesh", "stylesheet!")] {
        let needle = format!("fn main() {{\n    let _ = {prefix}");
        let s = SOURCE.replace("fn main() {", &format!("{needle};"));
        let item = e
            .items(&s, &needle)
            .into_iter()
            .find(|i| label(i).starts_with(name))
            .unwrap();
        assert_eq!(item["textEdit"]["newText"], format!("{name} {{ $0 }}"));
        if name == "view!" {
            e.check(&apply(&s, &item).replace("view! {  }", r#"view! { <Text>"Macro"</Text> }"#))
        }
    }
    let s = SOURCE.replace(
        "fn main() {",
        "fn main() {\n    stylesheet! { .panel { flex_di } };",
    );
    let item = e.item(&s, "flex_di", "flex_direction");
    assert_eq!(item["textEdit"]["newText"], "flex_direction: $0;");
    assert_eq!(e.resolve(&item), item);
}

fn completions(e: &mut Editor) {
    for (from, to, needle, name) in [
        (
            "title={person.name.clone()}",
            "tit",
            "<Greeting tit",
            "title",
        ),
        ("on_press={|| {}}", "on_", "<Button on_", "on_press"),
        (TAG, "<Gree", "<Gree", "Greeting"),
        (
            "{person.name.clone()}",
            "{person.na}",
            "<Greeting title={person.na",
            "name",
        ),
        ("title={person.name.clone()}", "", "<Greeting ", "title"),
        ("on_press={|| {}}", "", "<Button ", "on_press"),
        (
            TAG,
            r#""🙂 café" <Greeting tit />"#,
            "<Greeting tit",
            "title",
        ),
        (TAG, "<Butt", "<Butt", "Button"),
        (
            "{person.name.clone()}",
            "{person.}",
            "<Greeting title={person.",
            "name",
        ),
        (
            "on_press={|| {}}",
            r#"class="primary" on_"#,
            r#"<Button class="primary" on_"#,
            "on_press",
        ),
    ] {
        assert!(
            e.labels(&SOURCE.replacen(from, to, 1), needle)
                .contains(name),
            "{needle}"
        );
    }
    let s = SOURCE.replace(
        TAG,
        r#"<Routes fallback={|| text("Missing")}><Route pa /></Routes>"#,
    );
    let labels = e.labels(&s, "<Route pa");
    assert!(labels.contains("path") && labels.contains("view") && !labels.contains("class"));
}

fn navigation(e: &mut Editor) {
    let s = SOURCE.replace(
        "fn main() {",
        "fn main() {\n    stylesheet! { $accent: Color::Red; Text { fg: $accent; } };",
    );
    assert_eq!(e.at("definition", &s, "accent;")["uri"], e.uri);
    assert_eq!(
        array(&e.rename(&s, "accent;", false, "primary").unwrap()["changes"][&e.uri]).len(),
        2
    );
    assert!(
        e.at("hover", SOURCE, "title={person")
            .to_string()
            .contains("displayed title")
    );
    assert!(
        e.at("definition", SOURCE, "Greeting title=")
            .to_string()
            .contains(&e.uri)
    );
    assert!(present(&e.at("definition", SOURCE, "Div>\n    }")));
    let refs = e.refs(SOURCE, "title={person", false, false);
    assert!(array(&refs).len() >= 5 && array(&refs).iter().any(|i| i["uri"] == e.extra_uri));
    assert!(array(&e.refs(SOURCE, "Greeting title=", false, true)).len() >= 3);
    let s = SOURCE
        .replace(
            "use widgets::{Greeting, GreetingProps};",
            "use widgets::{Greeting as Hello, GreetingProps};",
        )
        .replace("<Greeting ", "<Hello ")
        .replace("Greeting::with_props", "Hello::with_props");
    assert!(
        e.at("hover", &s, "title={person")
            .to_string()
            .contains("displayed title")
    );
    e.check(&s);
    if let Ok(result) = e.rename(SOURCE, "Button on_press", false, "Action") {
        assert!(!present(&result))
    }
    for (needle, new, main, extra) in [
        (
            "title={person",
            "caption",
            &[
                "caption={person",
                "caption: String",
                "caption.get()",
                r#".caption("Hello")"#,
                r#".title("Footer")"#,
            ][..],
            &[r#"caption="Extra""#, r#".caption("Builder")"#][..],
        ),
        (
            "Greeting title=",
            "Welcome",
            &["fn Welcome(", "<Welcome title=", "WelcomeProps::builder()"][..],
            &["</Welcome>"][..],
        ),
    ] {
        let result = e.rename(SOURCE, needle, false, new).unwrap();
        let edited = |uri: &str, text: &str| {
            let mut edits = result["changes"][uri]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if let Some(changes) = result["documentChanges"].as_array() {
                for change in changes {
                    if change["textDocument"]["uri"] == uri {
                        edits.extend_from_slice(array(&change["edits"]))
                    }
                }
            }
            apply_edits(text, &edits)
        };
        let a = edited(&e.uri, SOURCE);
        let b = edited(&e.extra_uri, &e.extra);
        for expected in main {
            assert!(a.contains(expected), "{a}")
        }
        for expected in extra {
            assert!(b.contains(expected), "{b}")
        }
        e.check_pair(&a, &b);
    }
}

fn diagnostics(e: &mut Editor) {
    let s = SOURCE.replace("<Button on_press={|| {}}>", "<Button wrong=1>");
    assert!(present(&e.at("hover", &s, "other.name.clone()}</Text>")));
    // Force a change before checking the empty report.
    e.at(
        "hover",
        &SOURCE.replace("<Button on_press", "<Button wrong"),
        "title={person",
    );
    let errors = e.client.errors(&e.uri, e.version);
    assert!(
        errors
            .iter()
            .any(|i| i["message"].to_string().contains("attribute")),
        "{errors:?}"
    );
    e.at("hover", SOURCE, "title={person");
    assert!(e.client.errors(&e.uri, e.version).is_empty());
}
