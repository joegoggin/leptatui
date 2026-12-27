/// Verifies Markdown documents use the existing vertical scroll commands.
///
/// # Example Under Test
///
/// ```text
/// ten Markdown paragraphs rendered into a 3-row terminal
/// Down, Up, PageDown, PageUp, Ctrl-D, Ctrl-U, G, gg
/// ```
///
/// # Assertions
///
/// - Rendering establishes an overflowing scroll range on the document column.
/// - Arrow keys move one row down and up.
/// - Page keys and Vim control keys move five rows down and up.
/// - `G` reaches the maximum offset and `gg` returns to zero.
#[test]
fn markdown_documents_use_existing_vertical_scroll_keys() -> Result<()> {
    let source = (1..=10)
        .map(|index| format!("Paragraph {index}."))
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut view = markdown(source);
    let mut terminal = Terminal::new(TestBackend::new(20, 3))?;
    let mut render_result = Ok(());
    terminal.draw(|frame| {
        let mut ctx = RenderCtx::new(frame);
        render_result = view.render(&mut ctx);
    })?;
    render_result?;

    let (offset, max_offset) = markdown_scroll_state(&view);
    assert_eq!(offset, 0);
    assert!(max_offset >= 6);

    view.handle_key_event(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE))?;
    assert_eq!(markdown_scroll_state(&view).0, 1);
    view.handle_key_event(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE))?;
    assert_eq!(markdown_scroll_state(&view).0, 0);

    view.handle_key_event(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE))?;
    assert_eq!(markdown_scroll_state(&view).0, 5);
    view.handle_key_event(KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE))?;
    assert_eq!(markdown_scroll_state(&view).0, 0);

    view.handle_key_event(KeyEvent::new(
        KeyCode::Char('d'),
        KeyModifiers::CONTROL,
    ))?;
    assert_eq!(markdown_scroll_state(&view).0, 5);
    view.handle_key_event(KeyEvent::new(
        KeyCode::Char('u'),
        KeyModifiers::CONTROL,
    ))?;
    assert_eq!(markdown_scroll_state(&view).0, 0);

    view.handle_key_event(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::NONE))?;
    assert_eq!(markdown_scroll_state(&view).0, max_offset);
    view.handle_key_event(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE))?;
    view.handle_key_event(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE))?;
    assert_eq!(markdown_scroll_state(&view).0, 0);

    Ok(())
}

/// Verifies Markdown headings map to every semantic heading level.
///
/// # Example Under Test
///
/// ```text
/// # One
/// ## Two
/// ### Three
/// #### Four
/// ##### Five
/// ###### Six
/// ```
///
/// # Assertions
///
/// - Parsing succeeds without a fallible API.
/// - H1 through H6 appear in source order.
/// - Every heading retains its text content.
/// - Blank source lines separate each heading.
#[test]
fn markdown_maps_all_heading_levels() {
    let source = concat!(
        "# One\n\n",
        "## Two\n\n",
        "### Three\n\n",
        "#### Four\n\n",
        "##### Five\n\n",
        "###### Six\n",
    );

    assert_eq!(
        markdown(source),
        div(separate_blocks(views![
            crate::markdown::code::heading(pulldown_cmark::HeadingLevel::H1, "One".into()),
            crate::markdown::code::heading(pulldown_cmark::HeadingLevel::H2, "Two".into()),
            crate::markdown::code::heading(pulldown_cmark::HeadingLevel::H3, "Three".into()),
            crate::markdown::code::heading(pulldown_cmark::HeadingLevel::H4, "Four".into()),
            crate::markdown::code::heading(pulldown_cmark::HeadingLevel::H5, "Five".into()),
            crate::markdown::code::heading(pulldown_cmark::HeadingLevel::H6, "Six".into()),
        ])),
    );
}

/// Verifies Markdown paragraphs flow soft breaks, preserve hard breaks, and retain Unicode.
///
/// # Example Under Test
///
/// ```text
/// Soft
/// break\
/// hard 界 `code`
/// ```
///
/// # Assertions
///
/// - Parsing succeeds without a fallible API.
/// - Soft breaks become spaces and hard breaks remain explicit line boundaries.
/// - Unicode remains intact and inline code uses reverse-video styling.
#[test]
fn markdown_preserves_paragraph_breaks_and_unicode() {
    let source = "Soft\nbreak  \nhard 界 `code`\n";

    assert_eq!(
        markdown(source),
        div([paragraph(Text::from(vec![
            Line::raw("Soft break"),
            Line::from(vec![
                Span::raw("hard 界 "),
                Span::styled("code", Style::new().add_modifier(Modifier::REVERSED),),
            ]),
        ]))]),
    );
}

/// Verifies Markdown blocks retain a blank terminal row between them.
///
/// # Example Under Test
///
/// ```text
/// One
///
/// Two
/// ```
///
/// # Assertions
///
/// - Parsing inserts one empty semantic paragraph between the blocks.
/// - Rendering retains the empty row between the visible paragraph rows.
#[test]
fn markdown_separates_blocks_with_blank_terminal_rows() -> Result<()> {
    let source = "One\n\nTwo\n";

    assert_eq!(
        markdown(source),
        div([paragraph("One"), paragraph(""), paragraph("Two")]),
    );
    assert_eq!(
        rendered_markdown_lines(source, 8, 3)?,
        ["One     ", "        ", "Two     "],
    );

    Ok(())
}

/// Verifies local-only image rendering and fallback placement.
///
/// # Example Under Test
///
/// ```text
/// ![Local photo](local%20photo.png?v=2#preview)
/// See ![inline](local%20photo.png).
/// ![Remote photo](https://example.com/image.png)
/// ```
///
/// # Assertions
///
/// - The standalone local image resolves against the source file's directory.
/// - Inline and remote images remain descriptive text.
/// - An unsupported terminal shows the standalone image's alt text.
#[test]
fn markdown_renders_standalone_local_images_with_text_fallback() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("local photo.png");
    image::RgbImage::new(32, 16)
        .save(&path)
        .expect("test PNG should be writable");
    let source = concat!(
        "![Local photo](local%20photo.png?v=2#preview)\n\n",
        "See ![inline](local%20photo.png).\n\n",
        "![Remote photo](https://example.com/image.png)\n",
    );
    let identity = directory.path().join("document.md");
    let document = markdown_with_options_and_source(
        source,
        MarkdownOptions::default(),
        directory.path(),
        Some(&identity),
    );
    let children = document.downcast_ref::<DivView>().unwrap().children();
    let image = children[0].downcast_ref::<ImageView>().unwrap();
    assert_eq!(image.source(), &ImageSource::Path(path));
    assert!(children[2].downcast_ref::<ParagraphView>().is_some());
    assert!(children[4].downcast_ref::<ParagraphView>().is_some());
    let lines = rendered_view_lines(&document, 60, 10)?;
    assert!(lines.iter().any(|line| line.trim() == "Image: Local photo"));
    assert!(lines.iter().any(|line| line.contains("Image: Remote photo")));
    Ok(())
}

/// Verifies that headings sit close to their content while prose retains spacing.
///
/// # Example Under Test
///
/// ```text
/// Before
///
/// # Heading
/// ## Subhead
///
/// Body
///
/// After
/// ```
///
/// # Assertions
///
/// - One blank row precedes the first heading.
/// - Consecutive headings and the first body line have no blank separators.
/// - The two body paragraphs have one blank separator.
#[test]
fn markdown_heading_spacing_is_compact() -> Result<()> {
    let source = "Before\n\n# Heading\n## Subhead\nBody\n\nAfter";
    let lines = rendered_markdown_lines(source, 20, 7)?;
    assert_eq!(
        lines.iter().map(|line| line.trim_end()).collect::<Vec<_>>(),
        ["Before", "", "# Heading", "## Subhead", "Body", "", "After"],
    );
    Ok(())
}

/// Verifies that each blank source line between Markdown blocks becomes one row.
///
/// # Example Under Test
///
/// ```text
/// Six heading levels with blank lines, followed by a paragraph.
/// The first gap contains a whitespace-only line and an additional blank line.
/// ```
///
/// # Assertions
///
/// - Both first-gap blank lines render, including the whitespace-only line.
/// - Each remaining gap renders as one blank row.
/// - Leading and trailing source whitespace do not add rows.
#[test]
fn markdown_preserves_blank_lines_between_headings_and_body() -> Result<()> {
    let source = "\r\n# h1  \r\n \t\r\n\r\n## h2\r\n\r\n### h3\r\n\r\n#### h4\r\n\r\n##### h5\r\n\r\n###### h6\r\n\r\nThis is a note\r\n\r\n";
    let document = markdown(source);
    let children = document.downcast_ref::<DivView>().unwrap().children();
    assert_eq!(children.len(), 3);
    let lines = rendered_view_lines(&document, 24, 14)?;
    assert_eq!(
        lines.iter().map(|line| line.trim_end()).collect::<Vec<_>>(),
        ["# h1", "", "", "## h2", "", "### h3", "", "#### h4", "", "##### h5", "", "###### h6", "", "This is a note"]
    );
    Ok(())
}

/// Verifies source spacing in quotes, list items, and fences.
///
/// # Example Under Test
///
/// ```text
/// A quote with two empty quoted lines, two list items with two blank lines
/// between them, and a fenced code block with an empty interior line.
/// ```
///
/// # Assertions
///
/// - The quote retains both blank rows and their quote borders.
/// - The list retains the item spacing without adding a bullet.
/// - The fenced block retains its empty code line.
#[test]
fn markdown_preserves_nested_and_code_blank_lines() -> Result<()> {
    let quote = rendered_markdown_lines("> First\n>\n>\n> Second", 24, 5)?;
    let quote = quote.iter().map(|line| line.trim_end()).collect::<Vec<_>>();
    assert_eq!(&quote[..4], ["│ First", "│", "│", "│ Second"]);

    let list = rendered_markdown_lines("- First\n\n\n- Second", 24, 5)?;
    let list = list.iter().map(|line| line.trim_end()).collect::<Vec<_>>();
    assert_eq!(&list[..4], ["- First", "", "", "- Second"]);

    let code = rendered_markdown_lines("```\nFirst\n\nSecond\n```", 24, 8)?;
    let first = code.iter().position(|row| row.contains("First")).unwrap();
    assert!(code[first + 2].contains("Second"));
    Ok(())
}
