//! Completion contexts for named stylesheet palettes and selectors.

use super::{
    properties, range,
    syntax::{Block, Kind, Statement, Syntax},
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, ops::Range};

pub(super) fn palette_body(root: &Block, block: &Block) -> bool {
    palettes(root).any(|palette| std::ptr::eq(palette, block))
}

fn palettes(root: &Block) -> impl Iterator<Item = &Block> {
    root.statements
        .iter()
        .filter(|statement| statement.kind == Kind::ThemePalette)
        .filter_map(|statement| statement.body.as_ref())
}

pub(super) fn initializer(syntax: &Syntax, statement: &Statement, cursor: usize) -> bool {
    let colon = statement.head.start + 2;
    statement.kind == Kind::Variable
        && statement.head.contains(&colon)
        && syntax.at(colon) == ":"
        && syntax.tokens[colon].span.end <= cursor
}

pub(super) fn color_property<'a>(
    syntax: &Syntax,
    statement: Option<&'a Statement>,
) -> Option<&'a Statement> {
    statement.filter(|s| {
        s.kind == Kind::Property
            && properties::PROPERTIES
                .iter()
                .any(|p| p.0 == syntax.at(s.head.start) && p.1 == "Color")
    })
}

pub(super) fn members(
    syntax: &Syntax,
    root: &Block,
    statement: Option<&Statement>,
    cursor: usize,
) -> Option<Vec<Value>> {
    let statement = statement.filter(|s| s.kind == Kind::Property)?;
    let start = statement.head.start + 2;
    let word = syntax.word(cursor);
    let before: Vec<_> = syntax.tokens[start..statement.head.end]
        .iter()
        .take_while(|token| token.span.end <= word.start)
        .map(|token| token.text)
        .collect();
    if before != ["$", "theme", "."] {
        return None;
    }
    if color_property(syntax, Some(statement)).is_none() {
        return Some(Vec::new());
    }
    let keys: BTreeSet<_> = palettes(root)
        .flat_map(|palette| &palette.statements)
        .filter(|s| initializer(syntax, s, usize::MAX))
        .filter_map(|s| syntax.tokens.get(s.head.start + 1))
        .filter(|token| token.ident)
        .map(|token| token.text)
        .filter(|key| key.starts_with(&syntax.text[word.start..cursor]))
        .collect();
    Some(
        keys.into_iter()
            .map(|key| item(syntax.text, word.clone(), key, key, "Theme palette color"))
            .collect(),
    )
}

/// Adds theme syntax candidates alongside upstream Rust expression completions.
pub(crate) fn expression_completions(text: &str, cursor: usize) -> Vec<Value> {
    let syntax = Syntax::new(text);
    let Some(m) = syntax
        .stylesheet(cursor)
        .filter(|_| !syntax.excluded(cursor))
    else {
        return Vec::new();
    };
    let root = syntax.parse(m);
    let (block, statement) = root.context(cursor);
    let Some(statement) = statement else {
        return Vec::new();
    };
    let word = syntax.word(cursor);
    let prefix = &syntax.text[word.start..cursor];
    if std::ptr::eq(&root, block) && statement.kind == Kind::ThemeSelector {
        let open = statement.head.start + 2;
        let end = syntax.end(open, statement.head.end);
        let close = syntax
            .tokens
            .get(end)
            .map_or(root.span.end, |t| t.span.start);
        if cursor <= close
            && word.start >= syntax.tokens[open].span.end
            && syntax.text[syntax.tokens[open].span.end..word.start]
                .trim()
                .is_empty()
            && syntax.tokens[open + 1..end]
                .iter()
                .all(|t| t.ident && t.span == word)
        {
            let names: BTreeSet<_> = root
                .statements
                .iter()
                .filter(|s| s.kind == Kind::ThemePalette && s.body.is_some())
                .filter_map(|s| syntax.tokens.get(s.head.start + 2))
                .filter(|token| token.ident)
                .map(|token| token.text)
                .chain(std::iter::once("system"))
                .filter(|name| name.starts_with(prefix))
                .collect();
            return names
                .into_iter()
                .map(|name| {
                    let detail = if name == "system" {
                        "Follow OS appearance"
                    } else {
                        "Select a fixed palette"
                    };
                    item(text, word.clone(), name, name, detail)
                })
                .collect();
        }
    }
    if color_property(&syntax, Some(statement)).is_some() {
        let colon = &syntax.tokens[statement.head.start + 1];
        if colon.span.end <= word.start
            && syntax.text[colon.span.end..word.start].trim().is_empty()
            && "theme".starts_with(prefix)
        {
            let insert = if syntax.text[word.end..].trim_start().starts_with('.') {
                "$theme"
            } else {
                "$theme."
            };
            return vec![item(
                syntax.text,
                word,
                "$theme.",
                insert,
                "Active theme palette",
            )];
        }
    }
    Vec::new()
}

fn item(text: &str, span: Range<usize>, label: &str, insert: &str, detail: &str) -> Value {
    json!({
        "label": label, "kind": 6, "detail": detail,
        "filterText": label.trim_start_matches('$'),
        "textEdit": {"range": range(text, span), "newText": insert},
        "insertTextFormat": 1, "data": {"leptatuiStylesheet": true}
    })
}

#[cfg(test)]
mod tests {
    use super::super::{complete, values};

    fn labels(source: &str, local: bool) -> Vec<String> {
        let cursor = source.find('~').unwrap();
        let text = source.replace('~', "");
        let items = if local {
            complete(&text, cursor, false).unwrap_or_default()
        } else {
            values::complete(&text, cursor, false)
                .into_iter()
                .chain(super::expression_completions(&text, cursor))
                .collect()
        };
        items
            .iter()
            .map(|item| item["label"].as_str().unwrap().into())
            .collect()
    }

    #[test]
    fn theme_vocabulary_and_initializer_contexts() {
        assert_eq!(labels("stylesheet! { @th~ (system); }", true), ["theme"]);
        assert!(labels("stylesheet! { H1 {} @th~", true).is_empty());
        assert!(labels("stylesheet! { @theme dark { ~ } }", true).is_empty());
        assert_eq!(labels("stylesheet! { @theme (sy~); }", false), ["system"]);
        assert_eq!(labels("stylesheet! { @theme (sy~", false), ["system"]);
        assert!(labels("stylesheet! { @theme (reader.sy~); }", false).is_empty());
        assert_eq!(
            labels("stylesheet! { @theme dark { $text: Color::Wh~", false),
            ["Color::White"]
        );
        assert!(labels("stylesheet! { $text: Color::Wh~", false).is_empty());
    }

    #[test]
    fn directive_templates_respect_existing_syntax() {
        for prefix in ["@", "@th"] {
            let text = format!("stylesheet! {{ {prefix}");
            for snippets in [false, true] {
                let items = complete(&text, text.len(), snippets).unwrap();
                let edit = |label| {
                    items.iter().find(|item| item["label"] == label).unwrap()["textEdit"]["newText"]
                        .as_str()
                        .unwrap()
                };
                assert_eq!(edit("theme (system);"), "theme (system);");
                assert_eq!(
                    edit("theme palette { … }"),
                    if snippets {
                        "theme ${1:palette} { $0 }"
                    } else {
                        "theme palette {  }"
                    }
                );
            }
        }
        assert_eq!(labels("stylesheet! { @th~ dark {} }", true), ["theme"]);
        assert_eq!(
            labels("stylesheet! { @theme (system); @th~", true),
            ["theme", "theme palette { … }"]
        );
        assert!(labels("stylesheet! { H1 { @th~", true).is_empty());
    }

    #[test]
    fn palette_keys_stay_in_color_values_and_the_current_invocation() {
        let root = "stylesheet! { @theme dark { $text: Color::White; } @theme light { $text: Color::Black; $surface: Color::White; }";
        let previous = "stylesheet! { @theme dark { $other: Color::Blue; } };";
        assert_eq!(
            labels(
                &format!("{previous}{root} @mixin heading {{ fg: $theme.~"),
                true
            ),
            ["surface", "text"]
        );
        assert_eq!(
            labels(&format!("{root} H1 {{ fg: $theme.te~xt"), true),
            ["text"]
        );
        assert!(labels(&format!("{root} H1 {{ padding: $theme.~"), true).is_empty());
        assert!(labels(&format!("{root} H1 {{ fg: \"$theme.~\""), true).is_empty());
        assert!(labels(&format!("{root} H1 {{ fg: /* $theme.~ */"), true).is_empty());
        assert_eq!(labels(&format!("{root} H1 {{ fg: $~"), true), ["theme"]);
        assert!(labels(&format!("{root} H1 {{ fg: th~"), false).contains(&"$theme.".into()));
    }
}
