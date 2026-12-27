//! Block-level Markdown traversal and fallback construction.

use std::{iter::Peekable, ops::Range};

use pulldown_cmark::{Event, OffsetIter, Options, Parser, Tag, TagEnd};
use ratatui::style::Style;

use crate::{AnyView, Borders, IntoView, TuiSpacing, TuiStyle, block, div, paragraph};

use crate::view::content::heading_run::{HeadingRun, can_pack};

use super::{
    MarkdownOptions,
    code::{heading, parse_code_block},
    inline::InlineText,
    inline_events::{
        parse_inline, parse_inline_event, push_footnote_reference, push_task_list_marker,
    },
    list::parse_list,
    navigation::MarkdownParseContext,
    table::parse_table,
};

/// Markdown events that retain the source range of the last consumed event.
pub(super) struct MarkdownEvents<'a> {
    /// Original document, used to count blank lines between emitted blocks.
    pub(super) source: &'a str,
    /// CommonMark events with byte ranges.
    inner: Peekable<OffsetIter<'a>>,
    /// Range of the last event returned by the cursor.
    pub(super) range: Range<usize>,
}

impl<'a> MarkdownEvents<'a> {
    /// Creates a source-aware cursor for a Markdown document.
    pub(super) fn new(source: &'a str, options: Options) -> Self {
        Self {
            source,
            inner: Parser::new_ext(source, options)
                .into_offset_iter()
                .peekable(),
            range: 0..0,
        }
    }

    /// Returns the next event and its source range without consuming it.
    pub(super) fn peek(&mut self) -> Option<&(Event<'a>, Range<usize>)> {
        self.inner.peek()
    }
}

impl<'a> Iterator for MarkdownEvents<'a> {
    type Item = Event<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let (event, range) = self.inner.next()?;
        self.range = range;
        Some(event)
    }
}

/// Parsed blocks and the source range of the most recent block.
struct Blocks<'a> {
    source: &'a str,
    quote_depth: usize,
    views: Vec<(usize, AnyView)>,
    last: Option<Range<usize>>,
}

impl Blocks<'_> {
    /// Inserts the source gap before appending a block.
    fn push(&mut self, view: AnyView, range: Range<usize>) {
        let gap = self.last.as_ref().map_or(0, |last| {
            blank_line_count(self.source, last.clone(), range.start, self.quote_depth)
        });
        self.views.push((gap, view));
        self.last = Some(range);
    }

    /// Flushes a tight-list paragraph and its accumulated inline source range.
    fn flush(&mut self, inline: &mut InlineText, range: &mut Option<Range<usize>>) {
        if let Some(range) = range.take()
            && inline.has_content()
        {
            self.push(
                paragraph(std::mem::take(inline).into_rich_text()).into_view(),
                range,
            );
        }
    }
}

/// Renders one spacer per complete blank source line between blocks.
pub(super) fn blank_rows(
    source: &str,
    previous: Range<usize>,
    next: usize,
    quote_depth: usize,
) -> impl Iterator<Item = AnyView> {
    spacer_rows(blank_line_count(source, previous, next, quote_depth))
}

fn spacer_rows(count: usize) -> impl Iterator<Item = AnyView> {
    std::iter::repeat_with(|| paragraph("").into_view()).take(count)
}

/// Counts the blank physical lines between two source blocks.
fn blank_line_count(
    source: &str,
    previous: Range<usize>,
    next: usize,
    quote_depth: usize,
) -> usize {
    let is_blank = move |line: &str| {
        let mut line = line.trim_matches([' ', '\t', '\r', '\n']);
        for _ in 0..quote_depth {
            let Some(rest) = line.strip_prefix('>') else {
                break;
            };
            line = rest.trim_start_matches([' ', '\t']);
        }
        line.is_empty()
    };
    // List ranges may include trailing blank lines. Start after the last
    // content line, including the rest of that physical line if the range ends mid-line.
    let previous_start = previous.start;
    let previous = &source[previous];
    let end = previous
        .split_inclusive('\n')
        .scan(0, |offset, line| {
            *offset += line.len();
            Some((line, *offset))
        })
        .filter(|(line, _)| !is_blank(line))
        .map(|(_, end)| end)
        .last()
        .unwrap_or(previous.len());
    let end = previous_start + end;
    let next_line = source[..next].rfind('\n').map_or(0, |at| at + 1);
    let start = if end == 0 || source.as_bytes().get(end - 1) == Some(&b'\n') {
        end
    } else {
        source[end..]
            .find('\n')
            .map_or(source.len(), |at| end + at + 1)
    };
    source
        .get(start..next_line)
        .unwrap_or_default()
        .lines()
        .filter(|line| is_blank(line))
        .count()
}

/// Parses semantic blocks until the requested closing tag or end of input.
///
/// Direct inline events are collected into a paragraph because pulldown-cmark
/// omits paragraph tags inside tight list items.
///
/// # Arguments
///
/// * `events` — CommonMark event stream positioned inside a block.
/// * `end` — Optional closing tag that terminates the current block sequence.
/// * `quote_depth` — Number of block quote prefixes active in the source.
/// * `options` — Code-block presentation defaults for the document.
/// * `context` — Shared link-resolution and heading-slug state for the document.
///
/// # Returns
///
/// A [`Vec`] containing converted semantic views with empty paragraphs between
/// blocks in event order.
pub(super) fn parse_blocks<'a>(
    events: &mut MarkdownEvents<'a>,
    end: Option<TagEnd>,
    quote_depth: usize,
    options: MarkdownOptions,
    context: &mut MarkdownParseContext<'_>,
) -> Vec<AnyView> {
    let mut views = Blocks {
        source: events.source,
        quote_depth,
        views: Vec::new(),
        last: None,
    };
    let mut inline = InlineText::new();
    let mut inline_range: Option<Range<usize>> = None;

    while let Some(event) = events.next() {
        let range = events.range.clone();
        match event {
            Event::Start(Tag::Paragraph) => {
                views.flush(&mut inline, &mut inline_range);
                if let Some((Event::Start(Tag::Image { .. }), _)) = events.peek() {
                    let image = events.next().expect("peeked image");
                    let prefix = image_events(image, events);
                    if matches!(events.peek(), Some((Event::End(TagEnd::Paragraph), _)))
                        && let Some(view) = standalone_image(&prefix, context)
                    {
                        events.next();
                        views.push(view, range.clone());
                        continue;
                    }
                    let mut paragraph_events = prefix.into_iter().chain(events.by_ref());
                    views.push(
                        paragraph(parse_inline(
                            &mut paragraph_events,
                            TagEnd::Paragraph,
                            context,
                        ))
                        .into_view(),
                        range,
                    );
                } else {
                    views.push(
                        paragraph(parse_inline(events, TagEnd::Paragraph, context)).into_view(),
                        range,
                    );
                }
            }
            image @ Event::Start(Tag::Image { .. }) if !inline.has_content() => {
                let prefix = image_events(image, events);
                if matches!(
                    events.peek(),
                    None | Some((Event::End(TagEnd::Item), _))
                        | Some((Event::Start(Tag::List(_)), _))
                ) && let Some(view) = standalone_image(&prefix, context)
                {
                    views.push(view, range.clone());
                } else {
                    let mut prefix = prefix.into_iter();
                    if let Some(image) = prefix.next() {
                        inline_range = Some(range);
                        parse_inline_event(
                            &mut prefix,
                            image,
                            Style::new(),
                            None,
                            context,
                            &mut inline,
                        );
                    }
                }
            }
            Event::Start(Tag::Heading { level, .. }) => {
                views.flush(&mut inline, &mut inline_range);
                let content = parse_inline(events, TagEnd::Heading(level), context);
                let slug = context
                    .has_source_path()
                    .then(|| context.heading_slug(&content));
                let mut view = heading(level, content);
                if let Some(slug) = slug {
                    view = view.with_id(slug);
                }
                views.push(view, range.clone());
            }
            Event::Start(Tag::List(start)) => {
                views.flush(&mut inline, &mut inline_range);
                views.push(
                    parse_list(events, start, quote_depth, options, context),
                    range,
                );
            }
            Event::Start(Tag::Table(alignments)) => {
                views.flush(&mut inline, &mut inline_range);
                views.push(parse_table(events, &alignments, context), range);
            }
            Event::Start(Tag::BlockQuote(kind)) => {
                views.flush(&mut inline, &mut inline_range);
                views.push(
                    block_quote(parse_blocks(
                        events,
                        Some(TagEnd::BlockQuote(kind)),
                        quote_depth + 1,
                        options,
                        context,
                    )),
                    range,
                );
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                views.flush(&mut inline, &mut inline_range);
                views.push(parse_code_block(events, kind, options), range);
            }
            Event::Start(Tag::HtmlBlock) => {
                views.flush(&mut inline, &mut inline_range);
                views.push(parse_html_block(events), range);
            }
            Event::Rule => {
                views.flush(&mut inline, &mut inline_range);
                views.push(thematic_break(), range);
            }
            Event::End(tag) if Some(tag) == end => {
                views.flush(&mut inline, &mut inline_range);
                break;
            }
            event => {
                parse_inline_event(events, event, Style::new(), None, context, &mut inline);
                if inline.has_content() {
                    let range = inline_range.get_or_insert(range);
                    range.end = range.end.max(events.range.end);
                }
            }
        }
    }

    views.flush(&mut inline, &mut inline_range);
    group_headings(views.views)
}

/// Packs consecutive headings while retaining the blank rows authored between them.
fn group_headings(blocks: Vec<(usize, AnyView)>) -> Vec<AnyView> {
    let mut separated = Vec::with_capacity(blocks.len());
    let mut blocks = blocks.into_iter().peekable();
    while let Some((gap, block)) = blocks.next() {
        separated.extend(spacer_rows(gap));
        if can_pack(&block) && blocks.peek().is_some_and(|(_, view)| can_pack(view)) {
            let mut headings = vec![block];
            let mut gaps = vec![0];
            while let Some((gap, view)) = blocks.next_if(|(_, view)| can_pack(view)) {
                gaps.push(gap as u32);
                headings.push(view);
            }
            separated.push(AnyView::new(HeadingRun::new(headings, gaps)));
        } else {
            separated.push(block);
        }
    }
    separated
}

/// Wraps parsed quote children in a visible, wrap-aware terminal prefix.
///
/// A left border marks every rendered quote row, including wrapped content.
/// One cell of padding separates the marker from the content, and nested quote
/// blocks naturally stack their prefixes.
///
/// # Arguments
///
/// * `children` — Semantic and fallback views parsed inside the blockquote.
///
/// # Returns
///
/// A left-bordered [`crate::BlockView`] containing the quote children.
pub(super) fn block_quote(children: Vec<AnyView>) -> AnyView {
    block(div(children))
        .with_inline_style(
            TuiStyle::new()
                .borders(Borders::LEFT)
                .padding(TuiSpacing::new(1, 0, 0, 0)),
        )
        .into_view()
}

/// Creates a width-responsive horizontal terminal rule.
///
/// # Returns
///
/// A one-row [`crate::BlockView`] whose top border fills the available width.
pub(super) fn thematic_break() -> AnyView {
    block(div(Vec::<AnyView>::new()))
        .with_inline_style(TuiStyle::new().borders(Borders::TOP))
        .into_view()
}

/// Collects one raw HTML block as literal terminal text.
///
/// Pulldown-cmark includes source line endings in block HTML events. Feeding
/// those payloads through [`InlineText`] retains the exact logical line shape
/// without interpreting tags or entities inside the raw block.
///
/// # Arguments
///
/// * `events` — CommonMark event stream positioned inside an HTML block.
///
/// # Returns
///
/// A semantic paragraph containing the literal HTML block payload.
fn parse_html_block<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> AnyView {
    let mut content = InlineText::new();

    for event in events.by_ref() {
        match event {
            Event::End(TagEnd::HtmlBlock) => break,
            Event::Text(text)
            | Event::Code(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text)
            | Event::Html(text)
            | Event::InlineHtml(text) => content.push_text(&text, Style::new()),
            Event::FootnoteReference(label) => {
                push_footnote_reference(&mut content, &label, Style::new(), None);
            }
            Event::SoftBreak | Event::HardBreak => content.push_break(),
            Event::TaskListMarker(checked) => {
                push_task_list_marker(&mut content, checked, Style::new(), None);
            }
            Event::Start(_) | Event::End(_) | Event::Rule => {}
        }
    }

    paragraph(content.into_rich_text()).into_view()
}

/// Buffers an image and its balanced alternate-text events.
///
/// # Arguments
///
/// * `start` — Opening image event.
/// * `events` — Remaining event stream.
///
/// # Returns
///
/// A vector containing the image events in source order.
fn image_events<'a>(
    start: Event<'a>,
    events: &mut impl Iterator<Item = Event<'a>>,
) -> Vec<Event<'a>> {
    let mut image = vec![start];
    let mut depth = 1;
    for event in events {
        match event {
            Event::Start(Tag::Image { .. }) => depth += 1,
            Event::End(TagEnd::Image) => depth -= 1,
            _ => {}
        }
        image.push(event);
        if depth == 0 {
            break;
        }
    }
    image
}

/// Creates a responsive image for a readable standalone local destination.
///
/// # Arguments
///
/// * `events` — Buffered image events.
/// * `context` — Document path and inline parsing context.
///
/// # Returns
///
/// An optional image view. The ordinary inline parser handles other destinations.
fn standalone_image(events: &[Event<'_>], context: &MarkdownParseContext<'_>) -> Option<AnyView> {
    let [
        Event::Start(Tag::Image { dest_url, .. }),
        alt @ ..,
        Event::End(TagEnd::Image),
    ] = events
    else {
        return None;
    };
    let path = context.image_path(dest_url)?;
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let dimensions = image::ImageReader::open(&path)
        .ok()?
        .into_dimensions()
        .ok()?;
    let alt = parse_inline(&mut alt.iter().cloned(), TagEnd::Image, context);
    let label = alt
        .text()
        .lines
        .iter()
        .flat_map(|line| &line.spans)
        .map(|span| span.content.as_ref())
        .collect::<String>();
    let label = if label.is_empty() {
        dest_url.as_ref()
    } else {
        label.as_str()
    };
    Some(
        crate::image(path)
            .alt(format!("Image: {label}"))
            .with_pixel_dimensions(dimensions)
            .into_view(),
    )
}

/// Builds expected fixture blocks with one blank source line between each.
#[cfg(test)]
pub(super) fn separate_blocks(blocks: Vec<AnyView>) -> Vec<AnyView> {
    group_headings(
        blocks
            .into_iter()
            .enumerate()
            .map(|(index, view)| (usize::from(index > 0), view))
            .collect(),
    )
}
