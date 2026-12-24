/// Verifies code fixtures preserve fence selection and fallback behavior.
///
/// # Example Under Test
///
/// ```text
/// tests/fixtures/markdown/code.md
/// ```
///
/// # Assertions
///
/// - Fenced code uses only the first info-string token.
/// - The `rust` token and `rs` alias retain highlighted semantic code blocks.
/// - Unknown languages remain labeled while falling back to plain source.
/// - Empty, indented, long, and Unicode code sources remain intact.
/// - Empty separator paragraphs retain one terminal row between code blocks.
#[test]
fn markdown_code_fixture_builds_semantic_views() {
    let actual = markdown(CODE_FIXTURE);
    let expected = div(separated_blocks([
        padded_code_block("fn main() {\n    println!(\"界\");\n}\n").language("rust"),
        padded_code_block("let value = true;\n").language("rs"),
        padded_code_block("plain\n").language("unknown-language"),
        padded_code_block(""),
        padded_code_block("indented 界\n"),
        padded_code_block("abcdefghijklmnopqrstuvwxyz界\n").language("text"),
    ]));
    assert_views_render_equally(&actual, &expected);
}


/// Builds the equivalent standalone code block for visual comparison.
fn padded_code_block(source: &str) -> leptatui::CodeBlockView {
    use leptatui::TuiSpacing;
    code_block(source).with_inline_style(TuiStyle::new().padding(TuiSpacing::new(2, 2, 1, 1)))
}
