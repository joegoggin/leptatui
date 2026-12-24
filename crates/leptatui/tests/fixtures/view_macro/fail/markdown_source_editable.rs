//! Rejects invalid in-memory Markdown attributes.

use leptatui::prelude::*;

/// Supplies incompatible Markdown attributes.
fn main() {
    let _ = view! {
        <Markdown source="# Guide" editable=true />
    };
}
