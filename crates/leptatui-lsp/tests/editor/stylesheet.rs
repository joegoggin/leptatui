use super::*;
use std::collections::HashSet;

fn styled(body: &str) -> String {
    SOURCE.replace("fn main() {", &format!("fn main() {{\n    {body}\n"))
}

fn rule(body: &str) -> String {
    styled(&format!("stylesheet! {{ H1 {{ {body} }} }};"))
}

fn find<'a>(items: &'a [Value], name: &str) -> &'a Value {
    items
        .iter()
        .find(|i| label(i) == name)
        .unwrap_or_else(|| panic!("Missing {name}"))
}

fn sort(i: &Value) -> &str {
    i["sortText"].as_str().unwrap()
}

pub fn run(e: &mut Editor) {
    let items = e.items(&rule(""), "H1 { ");
    let fg = find(&items, "fg");
    assert!(sort(fg) < sort(find(&items, "Text")));
    assert!(fg["documentation"].to_string().contains("Color"));
    assert_eq!(fg["command"]["command"], "editor.action.triggerSuggest");
    for name in ["foreground", "padding", "display", "grid_row", "z_index"] {
        find(&items, name);
    }
    themes(e);
    values(e);
    symbols(e);
    selectors(e);
    resolve(e);
    diagnostics(e);
}

fn themes(e: &mut Editor) {
    let mut s = styled(
        "stylesheet! { @th (sys); @theme dark { $text: Color::Wh; $surface: Color::Black; } @theme light { $text: Color::Black; $surface: Color::White; } H1 { fg: $theme.te; bg: $theme.su; } };",
    );
    for (name, needle) in [
        ("theme", "@th"),
        ("system", "(sys"),
        ("Color::White", "Color::Wh"),
        ("text", "$theme.te"),
        ("surface", "$theme.su"),
    ] {
        s = apply(&s, &e.item(&s, needle, name));
    }
    e.check(&s);
    for (name, body) in [
        ("theme (system);", "@theme dark {} @th"),
        ("theme palette { … }", "@theme (system); @th"),
    ] {
        let s = styled(&format!("stylesheet! {{ {body} }};"));
        let item = e.item(&s, body, name);
        e.check(&apply(&s, &item));
    }
    let s = styled(
        "stylesheet! { @theme (se); @theme dark { $text: Color::White; } @theme sepia { $text: Color::Yellow; } H1 { fg: $theme.text; } };",
    );
    let item = e.item(&s, "@theme (se", "sepia");
    e.check(&apply(&s, &item));
    let names = e.labels(&s.replace("(se)", "()"), "@theme (");
    for name in ["dark", "sepia", "system"] {
        assert!(names.contains(name))
    }
    let s = styled(
        r#"let active_theme = RwSignal::new("dark"); stylesheet! { @theme (active_theme.read_only()); @theme dark { $text: Color::Red; } };"#,
    );
    assert!(e.labels(&s, "active_theme.read_").contains("read_only"));
    assert!(e.labels(&s, "$text: Color::").contains("Red"));
}

fn values(e: &mut Editor) {
    // Compile every advertised value template in a single consumer.
    let mut declarations = String::new();
    for prop in [
        "fg",
        "bg",
        "modifier",
        "borders",
        "border_type",
        "padding",
        "image_size",
        "display",
        "box_sizing",
        "overflow",
        "size",
        "min_size",
        "max_size",
        "aspect_ratio",
        "margin",
        "gap",
        "flex_direction",
        "flex_wrap",
        "flex_basis",
        "flex_grow",
        "flex_shrink",
        "align_items",
        "align_self",
        "align_content",
        "justify_items",
        "justify_self",
        "justify_content",
        "grid_auto_flow",
        "grid_template_rows",
        "grid_template_columns",
        "grid_auto_rows",
        "grid_auto_columns",
        "grid_row",
        "grid_column",
        "position",
        "inset",
        "z_index",
    ] {
        let needle = format!("{prop}: ");
        let items = e.items(&rule(&needle), &needle);
        let expected: Vec<_> = items
            .iter()
            .filter(|i| present(&i["data"]["leptatuiStylesheet"]) && sort(i).starts_with("0_"))
            .collect();
        assert!(!expected.is_empty(), "{prop}");
        for item in expected {
            assert_eq!(e.resolve(item), *item);
            let expr = expand(item["textEdit"]["newText"].as_str().unwrap());
            declarations.push_str(&format!("{prop}: {expr}; "));
        }
    }
    e.check(&rule(&declarations));
    for (prop, ty) in [("fg", "Color"), ("border_type", "BorderType")] {
        let needle = format!("{prop}: ");
        let items = e.items(&rule(&needle), &needle);
        let prefix = format!("{ty}::");
        let expected: HashSet<_> = items
            .iter()
            .map(|i| label(i).strip_prefix(&prefix).unwrap_or(label(i)))
            .collect();
        let needle = needle + &prefix;
        let items = e.items(&rule(&needle), &needle);
        let native: HashSet<_> = items
            .iter()
            .filter(|i| i["kind"] == 20 && !present(&i["data"]["leptatuiStylesheet"]))
            .map(short_label)
            .collect();
        assert!(
            !native.is_empty() && native.is_subset(&expected),
            "{ty}: {native:?} vs {expected:?}"
        );
    }
    for (declaration, name) in [
        ("fg: Re", "Color::Red"),
        ("fg: Color::Li", "Color::LightRed"),
        ("fg: leptatui::Color::Rg", "Color::Rgb"),
        ("modifier: Modifier::BOLD | un", "Modifier::UNDERLINED"),
        ("borders: Borders::TOP | LE", "Borders::LEFT"),
        ("overflow: Ax", "Axes::all(Overflow::Hidden)"),
        ("grid_template_rows: ve", "vec![GridTemplateTrack::repeat]"),
    ] {
        let s = rule(&format!("{declaration};"));
        let items = e.items(&s, declaration);
        let short = name.rsplit("::").next().unwrap();
        let item = items
            .iter()
            .find(|i| label(i) == name || label(i) == short)
            .unwrap();
        e.check(&apply(&s, item));
    }
    let s = styled("let red_color = Color::Red; stylesheet! { H1 { fg: re } };");
    let items = e.items(&s, "fg: re");
    let local = items
        .iter()
        .find(|i| label(i).starts_with("red_color"))
        .unwrap();
    assert!(sort(find(&items, "Color::Red")) < sort(local));
    assert!(present(&local["data"]));
    e.resolve(local);
    let s = styled("stylesheet! { Text { flex_di; } };");
    let item = e.item(&s, "flex_di", "flex_direction");
    assert_eq!(item["textEdit"]["newText"], "flex_direction: $0");
    e.check(&apply(&s, &item).replace(
        "flex_direction: ;",
        "flex_direction: FlexDirection::Column;",
    ));
}

fn symbols(e: &mut Editor) {
    for (body, needle, name) in [
        ("fg: colors.$ac", "colors.$ac", "accent"),
        ("@include colors.ch", "colors.ch", "chrome"),
    ] {
        let s = styled(&format!(
            "stylesheet! {{ @use extra::palette as colors; Text {{ {body} }} }};"
        ));
        assert_eq!(e.item(&s, needle, name)["textEdit"]["newText"], name);
    }
    let s = styled("stylesheet! { @use extra::palette as colors; Text { fg: colors.$accent; } };");
    assert_eq!(e.at("definition", &s, "accent;")["uri"], e.extra_uri);
    let change = e.rename(&s, "accent;", false, "primary").unwrap();
    let a = array(&change["changes"][&e.uri]);
    let b = array(&change["changes"][&e.extra_uri]);
    assert_eq!((a.len(), b.len()), (1, 2));
    e.check_pair(&apply_edits(&s, a), &apply_edits(&e.extra, b));
    for (body, needle, name) in [
        ("Text { fg: Color:: }", "fg: Color::", "Red"),
        (
            "$accent: Color::; Text { fg: $accent; }",
            "$accent: Color::",
            "Red",
        ),
        (
            "Text { padding: TuiSpacing { le }; }",
            "TuiSpacing { le",
            "left",
        ),
        ("@mi", "@mi", "mixin"),
        (".panel { @in }", "@in", "include"),
        (".panel { &:fo }", "&:fo", "focus"),
        ("@media (max-wi) {}", "max-wi", "max-width"),
        ("@mixin chrome { pad }", "chrome { pad", "padding"),
        ("Gree", "stylesheet! { Gree", "Greeting"),
    ] {
        let s = styled(&format!("stylesheet! {{ {body} }};"));
        assert!(e.labels(&s, needle).contains(name), "{needle}");
    }
    let s = styled("stylesheet! { Text { fg: Color::Red; } };");
    assert!(present(&e.at("hover", &s, "Color::Red;")));
    let s = styled("stylesheet! { Text { flex_direction: FlexDirection::Column; } };");
    assert!(
        e.at("hover", &s, "flex_direction:")
            .to_string()
            .contains("FlexDirection")
    );
    assert!(present(&e.at("definition", &s, "flex_direction:")));
    let s = SOURCE
        .replacen(
            "use leptatui::prelude::*;",
            "use leptatui::prelude::*;\nuse leptatui::stylesheet as styles;",
            1,
        )
        .replace("fn main() {", "fn main() { let _ = styl;");
    let item = e
        .items(&s, "let _ = styl")
        .into_iter()
        .find(|i| label(i).starts_with("styles!"))
        .unwrap();
    assert_eq!(e.resolve(&item)["textEdit"]["newText"], "styles! { $0 }");
    let s = styled(
        "stylesheet! { $accent: Color::Red; Text { fg: $accent; } }; stylesheet! { $accent: Color::Blue; Text { fg: $accent; } };",
    );
    assert_eq!(array(&e.refs(&s, "fg: $accent", true, true)).len(), 2);
    let s = styled(
        "stylesheet! { @use extra::palette as colors; $accent: Color::Red; Text { fg:  } };",
    );
    let labels = e.labels(&s, "fg: ");
    assert!(labels.contains("$accent") && labels.contains("colors"));
    let s = styled("stylesheet! { @use extra::palette; Text { fg: palette.$accent; } };");
    let change = e.rename(&s, "fg: palette", true, "colors").unwrap();
    assert_eq!(
        new_texts(&change["changes"][&e.uri]),
        HashSet::from([" as colors", "colors"])
    );
    let change = e
        .rename(&s, "extra::palette", true, "color_tokens")
        .unwrap();
    assert_eq!(array(&change["changes"][&e.uri]).len(), 2);
    assert_eq!(
        new_texts(&change["changes"][&e.uri]),
        HashSet::from(["color_tokens"])
    );
    let s =
        styled("stylesheet! { @use extra::alternate::palette as colors; Text { fg: colors.$ } };");
    let labels = e.labels(&s, "colors.$");
    assert!(labels.contains("different") && !labels.contains("accent"));
}

fn new_texts(edits: &Value) -> HashSet<&str> {
    array(edits)
        .iter()
        .map(|i| i["newText"].as_str().unwrap())
        .collect()
}

fn selectors(e: &mut Editor) {
    let s = styled("stylesheet! { .panel { &__title { fg: Color::Red; } } };");
    let err = e.rename(&s, "__title", true, "card__title").unwrap_err();
    assert!(err.to_string().contains("BEM parent"));
    let s = s.replacen(
        "<Div>",
        r#"<Div class="panel"><Text class="panel__title">"Title"</Text>"#,
        1,
    );
    assert_eq!(array(&e.refs(&s, ".panel", true, true)).len(), 2);
    let change = e.rename(&s, ".panel", true, "card").unwrap();
    let edits = &change["changes"][&e.uri];
    assert_eq!(array(edits).len(), 3);
    assert_eq!(new_texts(edits), HashSet::from(["card", "card__title"]));
    e.check(&apply_edits(&s, array(edits)));
    let s = styled("stylesheet! { .panel { fg: Color::Red; } #panel { fg: Color::Blue; } };");
    assert_eq!(array(&e.refs(&s, ".panel", true, true)).len(), 1);
    let s = styled("stylesheet! { .pa };").replacen("<Div>", r#"<Div class="panel">"#, 1);
    assert_eq!(e.item(&s, ".pa", "panel")["textEdit"]["newText"], "panel");
    let base = styled("stylesheet! { .panel { fg: Color::Red; } };");
    let s = base.replacen("<Div>", r#"<Div class="pa">"#, 1);
    assert_eq!(
        e.item(&s, r#"class="pa"#, "panel")["textEdit"]["newText"],
        "panel"
    );
    let s = base.replacen("<Div>", r#"<Div class="pan\u{65}l">"#, 1);
    let change = e.rename(&s, ".panel", false, "card").unwrap();
    let edits = array(&change["changes"][&e.uri]);
    assert_eq!(edits.len(), 2);
    assert!(apply_edits(&s, edits).contains(r#"class="card""#));
}

fn resolve(e: &mut Editor) {
    let s = styled("stylesheet! { Text { flex_di } };");
    let item = e.item(&s, "flex_di", "flex_direction");
    e.at("hover", &s.replace("flex_di", "flex_dir"), "App");
    for _ in 0..2 {
        assert_eq!(e.resolve(&item), item)
    }
    let item = e.item(&s, "flex_di", "flex_direction");
    e.client.open(&e.extra_uri, &e.extra);
    e.client
        .change(&e.extra_uri, 1, &format!("{}\n// Unsaved edit\n", e.extra));
    assert_eq!(e.resolve(&item), item);
    e.client.send(
        "textDocument/didClose",
        json!({"textDocument":{"uri":e.extra_uri}}),
    );
}

fn diagnostics(e: &mut Editor) {
    let s = styled("stylesheet! { Text { unknown: 1; fg: $missing; } };");
    e.at("hover", &s, "unknown");
    let messages = json!(e.client.diagnostics).to_string();
    assert!(
        messages.contains("unsupported stylesheet declaration")
            && messages.contains("unknown stylesheet variable")
    );
    let s = styled("stylesheet! { @use extra::palette as colors; Text { fg: colors.$missing; } };");
    e.at("definition", &s, "missing");
    assert!(
        json!(e.client.diagnostics)
            .to_string()
            .contains("unknown imported stylesheet variable")
    );
    let s = styled(
        "stylesheet! { @use extra::dynamic_palette as colors; Text { fg: colors.$runtime; } };",
    );
    e.at("definition", &s, "runtime;");
    assert!(
        !json!(e.client.diagnostics)
            .to_string()
            .contains("unknown imported")
    );
}

pub fn renamed(e: &mut Editor) {
    let s = "fn main() { terminal_ui::stylesheet! { H1 { pa } }; }";
    let item = e.item(s, "H1 { pa", "padding");
    assert_eq!(item["textEdit"]["newText"], "padding: ;");
    assert!(item.get("command").is_none());
    let s = "use terminal_ui::prelude::*; fn main() { terminal_ui::stylesheet! { @theme dark { $text: Color::White; } H1 { fg: th; } }; }";
    let item = e.item(s, "fg: th", "$theme.");
    assert_eq!(item["insertTextFormat"], 1);
    assert!(apply(s, &item).contains("fg: $theme.;"));
    let s =
        "use terminal_ui::prelude::*; fn main() { terminal_ui::stylesheet! { H1 { size: La; } }; }";
    let item = e.item(s, "size: La", "LayoutSize::new");
    assert_eq!(
        item["textEdit"]["newText"],
        "LayoutSize::new(Dimension::Length(Length::percent(100.0)), Dimension::Auto)"
    );
    assert_eq!(item["insertTextFormat"], 1);
    e.check(&apply(s, &item));
}
