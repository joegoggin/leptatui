//! Rejects a Markdown element with both input modes.

use leptatui::prelude::*;

/// Supplies in-memory Markdown and a file path to the same element.
fn main() {
    let _ = view! {
        <Markdown source="# Guide" src="guide.md" />
    };
}
