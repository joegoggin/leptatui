//! Markdown list conversion.

use pulldown_cmark::{Event, Tag, TagEnd};

use crate::{AnyView, IntoView, list_item, ordered_list, unordered_list};

use super::{
    MarkdownOptions,
    block::{MarkdownEvents, blank_rows, parse_blocks},
    navigation::MarkdownParseContext,
};

/// Parses a CommonMark ordered or unordered list.
///
/// # Arguments
///
/// * `events` — CommonMark event stream positioned after the list opening tag.
/// * `start` — First ordered marker, or [`None`] for an unordered list.
/// * `quote_depth` — Number of enclosing block quote prefixes in the source.
/// * `options` — Code-block presentation defaults for nested list content.
///
/// # Returns
///
/// A semantic ordered or unordered list retaining item order and nesting.
pub(super) fn parse_list<'a>(
    events: &mut MarkdownEvents<'a>,
    start: Option<u64>,
    quote_depth: usize,
    options: MarkdownOptions,
    context: &mut MarkdownParseContext<'_>,
) -> AnyView {
    let mut items = Vec::new();

    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::Item) => {
                let range = events.range.clone();
                let mut children =
                    parse_blocks(events, Some(TagEnd::Item), quote_depth, options, context);
                if let Some((Event::Start(Tag::Item), next)) = events.peek() {
                    let next = next.start;
                    children.extend(blank_rows(events.source, range, next, quote_depth));
                }
                items.push(list_item(children));
            }
            Event::End(TagEnd::List(_)) => break,
            _ => {}
        }
    }

    match start {
        Some(start) => {
            let start = usize::try_from(start).unwrap_or(usize::MAX);
            ordered_list(items).start(start)
        }
        None => unordered_list(items),
    }
    .into_view()
}
