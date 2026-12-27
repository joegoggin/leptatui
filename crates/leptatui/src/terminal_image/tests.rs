//! Tests for image capability detection, fallback rendering, and sizing.

use std::path::Path;

use ratatui::{Terminal, backend::TestBackend, layout::Size, style::Style};

use crate::{component::RenderCtx, context};

use super::{TerminalImageFallback, TerminalImageRenderOutcome};
use crate::terminal_image::fallback::terminal_image_fallback_text;

/// Verifies alt text overrides fallback reason messages.
///
/// # Example Under Test
///
/// ```text
/// reason = UnsupportedTerminal
/// alt = "logo"
/// ```
///
/// # Assertions
///
/// - The returned fallback text is the provided alt text.
#[test]
fn fallback_text_prefers_alt_text() {
    assert_eq!(
        terminal_image_fallback_text(TerminalImageFallback::UnsupportedTerminal, Some("logo")),
        "logo"
    );
}

/// Verifies fallback reasons provide deterministic text without alt text.
///
/// # Example Under Test
///
/// ```text
/// reason = DecodeFailed
/// alt = None
/// ```
///
/// # Assertions
///
/// - The returned fallback text describes the decode failure.
#[test]
fn fallback_text_uses_reason_when_alt_is_missing() {
    assert_eq!(
        terminal_image_fallback_text(TerminalImageFallback::DecodeFailed, None),
        "image could not be decoded"
    );
}

/// Verifies test backends render fallback text instead of protocol output.
///
/// # Example Under Test
///
/// ```text
/// backend = TestBackend
/// path = missing.png
/// alt = "fallback image"
/// ```
///
/// # Assertions
///
/// - Rendering reports a fallback outcome.
/// - The rendered buffer contains the fallback text.
/// - The rendered buffer does not contain escape characters.
///
/// # Why
///
/// Test rendering must remain deterministic and must not write raw terminal
/// graphics protocol data into normal text buffers.
#[test]
fn test_backend_renders_text_fallback_without_protocol_output() {
    let backend = TestBackend::new(32, 3);
    let mut terminal = Terminal::new(backend).expect("test terminal should initialize");
    let mut outcome = None;

    terminal
        .draw(|frame| {
            context::hooks::__with_context_scope(|| {
                let mut ctx = RenderCtx::new(frame);
                outcome = Some(ctx.render_terminal_image_path(
                    Path::new("missing.png"),
                    Some("fallback image"),
                    Style::default(),
                ));
            });
        })
        .expect("rendering should succeed");

    assert!(matches!(
        outcome,
        Some(TerminalImageRenderOutcome::Fallback(_))
    ));

    let rendered = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();

    assert!(rendered.contains("fallback image"));
    assert!(!rendered.contains('\u{1b}'));
}

/// Verifies clipped fallback text starts at the requested source row.
///
/// # Example Under Test
///
/// ```text
/// alt = "top\nbottom"
/// full_size = 16x2
/// source_y = 1
/// target = 16x1
/// ```
///
/// # Assertions
///
/// - The visible fallback slice contains the second fallback row.
/// - The skipped fallback row is not rendered.
#[test]
fn clipped_fallback_starts_at_source_row() {
    let backend = TestBackend::new(16, 1);
    let mut terminal = Terminal::new(backend).expect("test terminal should initialize");

    terminal
        .draw(|frame| {
            context::hooks::__with_context_scope(|| {
                let mut ctx = RenderCtx::new(frame);
                ctx.render_terminal_image_path_clipped(
                    Path::new("missing.png"),
                    Some("top\nbottom"),
                    Style::default(),
                    Size::new(16, 2),
                    0,
                    1,
                );
            });
        })
        .expect("rendering should succeed");

    let rendered = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();

    assert!(rendered.contains("bottom"));
    assert!(!rendered.contains("top"));
}

/// Verifies clipped fallback text starts at the requested source column.
///
/// # Example Under Test
///
/// ```text
/// alt = "left-right"
/// full_size = 10x1
/// source_x = 5
/// target = 5x1
/// ```
///
/// # Assertions
///
/// - The visible fallback slice contains `right`.
/// - The skipped fallback prefix is not rendered.
#[test]
fn clipped_fallback_starts_at_source_column() {
    let backend = TestBackend::new(5, 1);
    let mut terminal = Terminal::new(backend).expect("test terminal should initialize");

    terminal
        .draw(|frame| {
            context::hooks::__with_context_scope(|| {
                let mut ctx = RenderCtx::new(frame);
                ctx.render_terminal_image_path_clipped(
                    Path::new("missing.png"),
                    Some("left-right"),
                    Style::default(),
                    Size::new(10, 1),
                    5,
                    0,
                );
            });
        })
        .expect("rendering should succeed");

    let rendered = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();

    assert!(rendered.contains("right"));
    assert!(!rendered.contains("left"));
}

/// Verifies image decoding and fit sizing are deterministic.
///
/// # Example Under Test
///
/// ```text
/// 1x1 PNG
/// area = 2x2 cells
/// font = 10x20 pixels
/// ```
///
/// # Assertions
///
/// - The PNG fixture writes, opens, and decodes successfully.
/// - `Resize::Fit` returns an image matching the target pixel area.
#[test]
fn decode_and_fit_sizing_are_deterministic() {
    use ratatui_image::{FontSize, Resize};

    /// Encoded 1x1 PNG fixture bytes.
    const ONE_BY_ONE_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 0, 1, 0, 0, 5, 0, 1,
        13, 10, 45, 180, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let path = std::env::temp_dir().join(format!(
        "leptatui-image-decode-fit-{}.png",
        std::process::id()
    ));

    std::fs::write(&path, ONE_BY_ONE_PNG).expect("png fixture should be written");
    let decoded = image::ImageReader::open(&path)
        .expect("png fixture should open")
        .decode()
        .expect("png fixture should decode");
    let resized = Resize::Fit(None).resize(&decoded, FontSize::new(10, 20), Size::new(2, 2), None);
    let _ = std::fs::remove_file(path);

    assert_eq!(resized.width(), 20);
    assert_eq!(resized.height(), 40);
}

/// Verifies that Markdown emits Kitty graphics while linked headings retain text.
///
/// # Example Under Test
///
/// ```text
/// # Graphics heading
/// ## [Linked heading](https://example.com)
/// ```
///
/// # Assertions
///
/// - With usable fonts, the full document and clipped heading emit graphics.
/// - The linked heading retains its text and remains focusable.
#[test]
fn markdown_heading_uses_graphics_in_a_clipped_kitty_frame() -> crate::Result<()> {
    use ratatui::layout::{Position, Rect};
    let document =
        crate::markdown("# Graphics heading\n\n## [Linked heading](https://example.com)");
    let children = document
        .downcast_ref::<crate::DivView>()
        .unwrap()
        .children();
    let heading = children[0].downcast_ref::<crate::HeadingView>().unwrap();
    let linked = children.last().unwrap();
    let mut terminal = Terminal::new(TestBackend::new(40, 7))?;
    let mut full_payload_present = false;
    let mut full_result = Ok(());
    terminal.draw(|frame| {
        context::hooks::__with_context_scope(|| {
            context::provide_context(super::TerminalImageSupport::test_kitty());
            full_result = document.render(&mut RenderCtx::new(frame));
        });
        full_payload_present = frame
            .buffer_mut()
            .content()
            .iter()
            .any(|cell| cell.symbol().contains("\x1b_G"));
    })?;
    full_result?;
    let mut clipped_rendered = false;
    let mut payload_present = false;
    let mut linked_result = Ok(());
    terminal.draw(|frame| {
        context::hooks::__with_context_scope(|| {
            context::provide_context(super::TerminalImageSupport::test_kitty());
            {
                let mut ctx = RenderCtx::new(frame);
                clipped_rendered = heading.render_graphics(
                    Rect::new(0, 0, 40, 3),
                    Position::new(0, 1),
                    Rect::new(0, 0, 40, 2),
                    &mut ctx,
                );
                ctx.with_area(Rect::new(0, 4, 40, 3), |ctx| {
                    linked_result = linked.as_view().render(ctx);
                });
            }
            payload_present = frame
                .buffer_mut()
                .content()
                .iter()
                .any(|cell| cell.symbol().contains("\x1b_G"));
        });
    })?;
    linked_result?;
    assert_eq!(linked.as_view().__focusable_count(), 1);
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(text.contains("## Linked heading"));
    if cosmic_text::FontSystem::new().db().faces().next().is_some() {
        assert!(
            clipped_rendered,
            "system fonts should produce a heading raster"
        );
    }
    assert_eq!(payload_present, clipped_rendered);
    assert_eq!(full_payload_present, clipped_rendered);
    Ok(())
}

/// Verifies that clipping a Markdown container preserves its heading graphics.
///
/// # Example Under Test
///
/// ```text
/// # Graphics heading
/// A 40-column preview with the first row clipped.
/// ```
///
/// # Assertions
///
/// - The clipped heading's Kitty payload reaches the frame at the viewport edge.
/// - The frame retains the graphic instead of showing plain heading markers.
#[test]
fn markdown_heading_graphics_survive_a_clipped_parent() -> crate::Result<()> {
    use crate::{LayoutGeometry, StyleMetadata, TuiStyle, ViewType};
    use ratatui::layout::{Position, Rect};

    if cosmic_text::FontSystem::new().db().faces().next().is_none() {
        return Ok(());
    }

    let document = crate::markdown("# Graphics heading\n\n## Second heading");
    let mut terminal = Terminal::new(TestBackend::new(40, 7))?;
    let mut render_result = Ok(());
    terminal.draw(|frame| {
        context::hooks::__with_context_scope(|| {
            context::provide_context(super::TerminalImageSupport::test_kitty());
            render_result = document.render(&mut RenderCtx::new(frame));
        });
    })?;
    render_result?;

    let bounds = Rect::new(0, 0, 40, 7);
    let clip = Rect::new(0, 1, 40, 2);
    let destination = Rect::new(0, 4, 40, 2);
    let geometry = LayoutGeometry {
        border_box: bounds,
        padding_box: bounds,
        content_box: bounds,
        viewport: bounds,
        clip,
    };
    let mut payload = false;
    let mut render_result = Ok(());
    terminal.draw(|frame| {
        context::hooks::__with_context_scope(|| {
            context::provide_context(super::TerminalImageSupport::test_kitty());
            render_result = RenderCtx::new(frame).render_view_clipped(
                &document,
                geometry,
                Position::new(clip.x, clip.y),
                destination,
                TuiStyle::default(),
                StyleMetadata::new(ViewType::Div),
            );
        });
        payload = frame.buffer_mut()[(destination.x, destination.y)]
            .symbol()
            .contains("\x1b_G");
    })?;
    render_result?;
    assert!(
        payload,
        "clipped preview should emit a Kitty heading payload"
    );
    Ok(())
}

/// Verifies standalone H1–H6 tags and the equivalent builders use terminal graphics.
///
/// # Example Under Test
///
/// ```text
/// Standalone H1–H6 in a Kitty frame, plus an H1 clipped by one terminal row
/// ```
///
/// # Assertions
///
/// - Every heading emits Kitty graphics on a terminal with usable fonts.
/// - Clipping the builder-generated H1 retains its graphical output.
#[test]
fn standalone_headings_render_kitty_graphics() -> crate::Result<()> {
    use crate::prelude::*;
    use ratatui::layout::{Position, Rect};

    if cosmic_text::FontSystem::new().db().faces().next().is_none() {
        return Ok(());
    }
    let headings = [
        view! { <H1>"Heading"</H1> },
        view! { <H2>"Heading"</H2> },
        view! { <H3>"Heading"</H3> },
        view! { <H4>"Heading"</H4> },
        view! { <H5>"Heading"</H5> },
        view! { <H6>"Heading"</H6> },
    ];
    let mut terminal = Terminal::new(TestBackend::new(40, 4))?;
    for heading in headings {
        let mut result = Ok(());
        terminal.draw(|frame| {
            context::hooks::__with_context_scope(|| {
                context::provide_context(super::TerminalImageSupport::test_kitty());
                result = heading.into_view().render(&mut RenderCtx::new(frame));
            });
            assert!(
                frame
                    .buffer_mut()
                    .content()
                    .iter()
                    .any(|cell| cell.symbol().contains("\x1b_G"))
            );
        })?;
        result?;
    }

    terminal.draw(|frame| {
        context::hooks::__with_context_scope(|| {
            context::provide_context(super::TerminalImageSupport::test_kitty());
            let mut ctx = RenderCtx::new(frame);
            assert!(h1("Clipped Heading").render_graphics(
                Rect::new(0, 0, 40, 3),
                Position::new(0, 1),
                Rect::new(0, 0, 40, 2),
                &mut ctx,
            ));
        });
        assert!(
            frame
                .buffer_mut()
                .content()
                .iter()
                .any(|cell| cell.symbol().contains("\x1b_G"))
        );
    })?;
    Ok(())
}
