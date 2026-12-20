/// Verifies tab navigation moves between static buttons.
///
/// # Example Under Test
///
/// ```text
/// div([button("One"), text("Gap"), button("Two")])
/// Tab, Tab, BackTab
/// ```
///
/// # Assertions
///
/// - The first tab event succeeds and focuses the first button.
/// - The second tab event succeeds and focuses the second button.
/// - The back-tab event succeeds and returns focus to the first button.
///
/// # Why
///
/// Non-focusable text views should be skipped during keyboard focus movement.
#[test]
fn tab_focus_moves_between_static_buttons() -> leptatui::app::Result<()> {
    let mut view = div((button("One"), text("Gap"), button("Two")));

    view.handle_event(key(KeyCode::Tab))?;
    assert_eq!(button_focuses(&view), vec![true, false]);

    view.handle_event(key(KeyCode::Tab))?;
    assert_eq!(button_focuses(&view), vec![false, true]);

    view.handle_event(key(KeyCode::BackTab))?;
    assert_eq!(button_focuses(&view), vec![true, false]);

    Ok(())
}

/// Verifies tab navigation includes editable controls.
///
/// # Example Under Test
///
/// ```text
/// div([button("Save"), text("Gap"), Input, TextArea, button("Submit")])
/// Tab x4, BackTab
/// ```
///
/// # Assertions
///
/// - The view reports four focusable controls.
/// - Each tab event succeeds and moves focus in render order.
/// - The back-tab event succeeds and moves focus back one control.
/// - Non-editable text is skipped.
#[test]
fn tab_focus_moves_across_buttons_and_editable_controls() -> leptatui::app::Result<()> {
    let mut view = div((
        button("Save"),
        text("Gap"),
        editable_input("Ada"),
        editable_text_area("Notes"),
        button("Submit"),
    ));

    assert_eq!(view.__focusable_count(), 4);

    view.handle_event(key(KeyCode::Tab))?;
    assert_eq!(control_focuses(&view), vec![true, false, false, false]);

    view.handle_event(key(KeyCode::Tab))?;
    assert_eq!(control_focuses(&view), vec![false, true, false, false]);

    view.handle_event(key(KeyCode::Tab))?;
    assert_eq!(control_focuses(&view), vec![false, false, true, false]);

    view.handle_event(key(KeyCode::Tab))?;
    assert_eq!(control_focuses(&view), vec![false, false, false, true]);

    view.handle_event(key(KeyCode::BackTab))?;
    assert_eq!(control_focuses(&view), vec![false, false, true, false]);

    Ok(())
}

/// Verifies tab focus scrolls an overflowing column to the focused button.
///
/// # Example Under Test
///
/// ```text
/// div([button("A1"), button("B2"), button("C3")])
/// height = 4
/// Tab, Tab, render
/// ```
///
/// # Assertions
///
/// - The second button receives focus.
/// - Rendering scrolls the column by the minimum amount needed.
/// - The focused button label is visible in the terminal buffer.
///
/// # Why
///
/// Keyboard focus should not move to an offscreen button without bringing that
/// button into view.
#[test]
fn tab_focus_scrolls_overflowing_column_to_focused_button() -> leptatui::app::Result<()> {
    let width = 18;
    let backend = TestBackend::new(width, 4);
    let mut terminal = Terminal::new(backend)?;
    let mut view = div([button("A1"), button("B2"), button("C3")]);

    view.handle_event(key(KeyCode::Tab))?;
    view.handle_event(key(KeyCode::Tab))?;

    draw_view(&mut terminal, &view)?;

    assert_eq!(button_focuses(&view), vec![false, true, false]);
    assert_eq!(scroll_offset(&view), 2);
    assert!(symbol_position_opt(&terminal, "B", width).is_some());

    Ok(())
}

/// Verifies back-tab focus scrolls upward to a previously offscreen button.
///
/// # Example Under Test
///
/// ```text
/// div([button("A1"), button("B2"), button("C3")])
/// height = 4
/// Tab x3, render, BackTab, render, BackTab, render
/// ```
///
/// # Assertions
///
/// - Forward tabbing scrolls down to the third button.
/// - Back-tab to the second button scrolls just enough to reveal it.
/// - Back-tab to the first button returns to the top.
///
/// # Why
///
/// Reverse focus movement should use the same focus visibility rule as forward
/// movement.
#[test]
fn backtab_focus_scrolls_overflowing_column_up_to_focused_button() -> leptatui::app::Result<()> {
    let width = 18;
    let backend = TestBackend::new(width, 4);
    let mut terminal = Terminal::new(backend)?;
    let mut view = div([button("A1"), button("B2"), button("C3")]);

    view.handle_event(key(KeyCode::Tab))?;
    view.handle_event(key(KeyCode::Tab))?;
    view.handle_event(key(KeyCode::Tab))?;
    draw_view(&mut terminal, &view)?;

    assert_eq!(scroll_offset(&view), 5);
    assert!(symbol_position_opt(&terminal, "C", width).is_some());

    view.handle_event(key(KeyCode::BackTab))?;
    draw_view(&mut terminal, &view)?;

    assert_eq!(button_focuses(&view), vec![false, true, false]);
    assert_eq!(scroll_offset(&view), 3);
    assert!(symbol_position_opt(&terminal, "B", width).is_some());

    view.handle_event(key(KeyCode::BackTab))?;
    draw_view(&mut terminal, &view)?;

    assert_eq!(button_focuses(&view), vec![true, false, false]);
    assert_eq!(scroll_offset(&view), 0);
    assert!(symbol_position_opt(&terminal, "A", width).is_some());

    Ok(())
}

/// Verifies focus scrolling does not pin later manual scroll movement.
///
/// # Example Under Test
///
/// ```text
/// div([button("A1"), button("B2"), button("C3")])
/// Tab, Tab, render, PageDown, render
/// ```
///
/// # Assertions
///
/// - Focus scrolling first reveals the second button.
/// - A later page-down scroll is preserved after rendering.
///
/// # Why
///
/// Automatic focus visibility should be a response to focus movement, not a
/// permanent constraint that prevents normal scrolling.
#[test]
fn focus_scroll_request_does_not_override_later_manual_scroll() -> leptatui::app::Result<()> {
    let width = 18;
    let backend = TestBackend::new(width, 4);
    let mut terminal = Terminal::new(backend)?;
    let mut view = div([button("A1"), button("B2"), button("C3")]);

    view.handle_event(key(KeyCode::Tab))?;
    view.handle_event(key(KeyCode::Tab))?;
    draw_view(&mut terminal, &view)?;
    assert_eq!(scroll_offset(&view), 2);

    view.handle_event(key(KeyCode::PageDown))?;
    draw_view(&mut terminal, &view)?;

    assert_eq!(scroll_offset(&view), 5);

    Ok(())
}

/// Verifies anchor scrolling takes priority over an earlier focused control.
///
/// # Example Under Test
///
/// ```text
/// div([focused button("A1"), text("Gap"), h1("Target")])
/// height = 4
/// request scroll to "target", render
/// ```
///
/// # Assertions
///
/// - The anchor request is accepted.
/// - Rendering scrolls the column to the target heading.
/// - The target heading is visible in the terminal buffer.
///
/// # Why
///
/// A focused control earlier in source order must not supply the bounds used
/// for a pending anchor-navigation request.
#[test]
fn anchor_scroll_takes_priority_over_earlier_focused_control() -> leptatui::app::Result<()> {
    let width = 18;
    let backend = TestBackend::new(width, 4);
    let mut terminal = Terminal::new(backend)?;
    let mut view = div((
        button("A1").with_focus(true),
        text("Gap"),
        h1("Target").with_id("target"),
    ));

    assert!(view.__request_scroll_to_id("target"));
    draw_view(&mut terminal, &view)?;

    assert_eq!(scroll_offset(&view), 1);
    assert!(symbol_position_opt(&terminal, "T", width).is_some());

    Ok(())
}

#[test]
fn tab_reveals_buttons_in_a_reactive_fragment() -> leptatui::app::Result<()> {
    Owner::new().with(|| {
        let show_gap = RwSignal::new(true);
        let mut root = div((dynamic(move || {
            let mut children = vec![button("First").into_view()];
            if show_gap.get() {
                children.push(text("gap\ngap\ngap\n").into_view());
            }
            children.push(button("Last").into_view());
            leptatui::__private::__fragment(children)
        }),));
        let mut terminal = Terminal::new(TestBackend::new(16, 4))?;

        draw_view(&mut terminal, &root)?;
        root.handle_event(key(KeyCode::Tab))?;
        draw_view(&mut terminal, &root)?;
        assert!(rendered_text(&terminal).contains("First"));
        assert_eq!(scroll_offset(&root), 0);

        root.handle_event(key(KeyCode::Tab))?;
        draw_view(&mut terminal, &root)?;
        assert!(rendered_text(&terminal).contains("Last"));

        root.handle_event(key(KeyCode::BackTab))?;
        draw_view(&mut terminal, &root)?;
        assert!(rendered_text(&terminal).contains("First"));
        assert_eq!(scroll_offset(&root), 0);
        Ok(())
    })
}

#[test]
fn tab_reveals_a_button_through_nested_scrollports() -> leptatui::app::Result<()> {
    let inner = div((text("gap\ngap\ngap\ngap\n"), button("Target"))).with_inline_style(
        TuiStyle::new().size(LayoutSize::new(
            Dimension::Auto,
            Dimension::from(Length::cells(4.0)),
        )),
    );
    let mut root = div((text("outer\nouter\n"), inner));
    let mut terminal = Terminal::new(TestBackend::new(16, 4))?;

    draw_view(&mut terminal, &root)?;
    root.handle_event(key(KeyCode::Tab))?;
    draw_view(&mut terminal, &root)?;
    let painted = rendered_text(&terminal);
    for part in ["Target", "┏", "┓", "┗", "┛"] {
        assert!(painted.contains(part), "{part} missing from:\n{painted}");
    }
    assert!(scroll_offset(&root) > 0);
    assert!(scroll_offset(root.children()[1].as_view()) > 0);
    Ok(())
}

#[test]
fn scrolling_away_from_tab_focus_survives_redraw() -> leptatui::app::Result<()> {
    let mut root = div((button("First"), text("gap\n".repeat(10)), button("Last")));
    let mut terminal = Terminal::new(TestBackend::new(16, 4))?;

    root.handle_event(key(KeyCode::BackTab))?;
    draw_view(&mut terminal, &root)?;
    let revealed_offset = scroll_offset(&root);
    assert!(rendered_text(&terminal).contains("Last"));

    root.handle_event(mouse(MouseEventKind::ScrollUp, 0, 0))?;
    draw_view(&mut terminal, &root)?;
    assert_eq!(scroll_offset(&root), revealed_offset - 1);
    root.handle_event(key(KeyCode::PageUp))?;
    draw_view(&mut terminal, &root)?;
    draw_view(&mut terminal, &root)?;
    assert_eq!(scroll_offset(&root), revealed_offset - 6);
    assert_eq!(button_focuses(&root), vec![false, true]);
    assert!(!rendered_text(&terminal).contains("Last"));
    Ok(())
}

#[test]
fn pointer_focus_preserves_a_partially_visible_buttons_scroll_offset() -> leptatui::app::Result<()>
{
    let mut root = div((button("First"), text("gap\n".repeat(10))));
    let mut terminal = Terminal::new(TestBackend::new(16, 4))?;

    draw_view(&mut terminal, &root)?;
    root.handle_event(mouse(MouseEventKind::ScrollDown, 0, 0))?;
    draw_view(&mut terminal, &root)?;
    assert_eq!(scroll_offset(&root), 1);

    root.handle_event(mouse(MouseEventKind::Moved, 1, 0))?;
    draw_view(&mut terminal, &root)?;
    assert_eq!(button_focuses(&root), vec![true]);
    assert_eq!(scroll_offset(&root), 1);
    Ok(())
}

#[test]
fn tab_reveals_the_entire_text_area_border() -> leptatui::app::Result<()> {
    for (height, tab_key) in [(4u16, KeyCode::Tab), (7, KeyCode::BackTab)] {
        let field = editable_text_area("value").with_inline_style(
            TuiStyle::new()
                .box_sizing(BoxSizing::BorderBox)
                .size(LayoutSize::new(
                    Dimension::from(Length::cells(10.0)),
                    Dimension::from(Length::cells(f32::from(height))),
                )),
        );
        let mut root = div((text("above\nabove\n"), field));
        let mut terminal = Terminal::new(TestBackend::new(16, 4))?;

        draw_view(&mut terminal, &root)?;
        root.handle_event(key(tab_key))?;
        draw_view(&mut terminal, &root)?;

        assert_eq!(scroll_offset(&root), 2);
        assert_eq!(cell_symbol(&terminal, 0, 0, 16), "┏");
        assert_eq!(cell_symbol(&terminal, 9, 0, 16), "┓");
        let painted = rendered_text(&terminal);
        assert_eq!(painted.contains("┗"), height == 4);
        assert_eq!(painted.contains("┛"), height == 4);
    }
    Ok(())
}
