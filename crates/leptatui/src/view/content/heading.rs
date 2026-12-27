//! Markdown-style semantic heading view.

use ratatui::{layout::Rect, widgets::Paragraph};

use crate::view::core::{
    capabilities::{impl_styled_view, impl_textual_view},
    measurement::{
        AvailableSpace, cells_to_u16, resolve_intrinsic_axis, rich_text_intrinsic_widths,
        sanitize_cells,
    },
    render::{line_count_height, resolve_style, semantic_paragraph},
};
use crate::view::{
    CellAlignment, StyleMetadata, View, ViewType,
    link::{RichTextWrapMode, impl_rich_text_view, resolved_rich_text},
};
use crate::{LayoutSize, RichText, TuiStyle, app::Result, component::RenderCtx};

/// One-based semantic heading level.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeadingLevel {
    /// First-level heading.
    H1,
    /// Second-level heading.
    H2,
    /// Third-level heading.
    H3,
    /// Fourth-level heading.
    H4,
    /// Fifth-level heading.
    H5,
    /// Sixth-level heading.
    H6,
}

impl HeadingLevel {
    /// Returns the numeric heading level.
    ///
    /// # Returns
    ///
    /// A [`u16`] from one through six.
    pub const fn number(self) -> u16 {
        match self {
            Self::H1 => 1,
            Self::H2 => 2,
            Self::H3 => 3,
            Self::H4 => 4,
            Self::H5 => 5,
            Self::H6 => 6,
        }
    }

    /// Returns the semantic selector identity for this heading level.
    ///
    /// # Returns
    ///
    /// A built-in [`ViewType`] heading identity.
    pub const fn view_type(self) -> ViewType {
        match self {
            Self::H1 => ViewType::H1,
            Self::H2 => ViewType::H2,
            Self::H3 => ViewType::H3,
            Self::H4 => ViewType::H4,
            Self::H5 => ViewType::H5,
            Self::H6 => ViewType::H6,
        }
    }
}

/// Markdown-style semantic heading.
#[derive(Debug, PartialEq)]
pub struct HeadingView {
    /// Rich heading content.
    pub(crate) content: RichText,
    /// Heading level controlling markers and selector identity.
    pub(crate) level: HeadingLevel,
    /// Selector and runtime metadata.
    pub(crate) metadata: StyleMetadata,
}

/// Creates a semantic heading with the requested level.
///
/// # Arguments
///
/// * `content` — Rich text content to render.
/// * `level` — Semantic heading level and selector identity.
///
/// # Returns
///
/// A [`HeadingView`] containing `content` at `level`.
fn heading(content: impl Into<RichText>, level: HeadingLevel) -> HeadingView {
    HeadingView {
        content: content.into(),
        level,
        metadata: StyleMetadata::new(level.view_type()),
    }
}

/// Creates a first-level semantic heading.
///
/// # Arguments
///
/// * `content` — Rich text content to render.
///
/// # Returns
///
/// A first-level [`HeadingView`].
pub fn h1(content: impl Into<RichText>) -> HeadingView {
    heading(content, HeadingLevel::H1)
}

/// Creates a second-level semantic heading.
///
/// # Arguments
///
/// * `content` — Rich text content to render.
///
/// # Returns
///
/// A second-level [`HeadingView`].
pub fn h2(content: impl Into<RichText>) -> HeadingView {
    heading(content, HeadingLevel::H2)
}

/// Creates a third-level semantic heading.
///
/// # Arguments
///
/// * `content` — Rich text content to render.
///
/// # Returns
///
/// A third-level [`HeadingView`].
pub fn h3(content: impl Into<RichText>) -> HeadingView {
    heading(content, HeadingLevel::H3)
}

/// Creates a fourth-level semantic heading.
///
/// # Arguments
///
/// * `content` — Rich text content to render.
///
/// # Returns
///
/// A fourth-level [`HeadingView`].
pub fn h4(content: impl Into<RichText>) -> HeadingView {
    heading(content, HeadingLevel::H4)
}

/// Creates a fifth-level semantic heading.
///
/// # Arguments
///
/// * `content` — Rich text content to render.
///
/// # Returns
///
/// A fifth-level [`HeadingView`].
pub fn h5(content: impl Into<RichText>) -> HeadingView {
    heading(content, HeadingLevel::H5)
}

/// Creates a sixth-level semantic heading.
///
/// # Arguments
///
/// * `content` — Rich text content to render.
///
/// # Returns
///
/// A sixth-level [`HeadingView`].
pub fn h6(content: impl Into<RichText>) -> HeadingView {
    heading(content, HeadingLevel::H6)
}

impl HeadingView {
    /// Returns this heading's semantic level.
    pub const fn level(&self) -> HeadingLevel {
        self.level
    }
}

/// Returns the horizontal offset after a Markdown heading marker.
fn heading_content_offset(level: u16) -> u16 {
    level.saturating_add(1)
}

/// Renders a Markdown-style semantic heading with a hanging content indent.
///
/// The marker occupies only the first row while wrapped content remains aligned
/// beneath the heading text.
///
/// # Arguments
///
/// * `content` — Rich heading text to render.
/// * `metadata` — Selector metadata used to resolve the heading style.
/// * `level` — One-based semantic heading level.
/// * `ctx` — Rendering context containing the target area and stylesheets.
fn render_heading(
    content: &RichText,
    metadata: &StyleMetadata,
    level: u16,
    ctx: &mut RenderCtx<'_, '_>,
) {
    let style = resolve_style(metadata, ctx);
    let rendered = resolved_rich_text(content, metadata, &style, ctx);
    let area = if let Some(geometry) = ctx.active_layout_geometry(metadata) {
        ctx.with_area(geometry.border_box, |ctx| {
            ctx.render_widget(style.to_block());
        });
        geometry.content_box
    } else {
        ctx.area()
    };
    if area.width == 0 || area.height == 0 {
        return;
    }

    let content_offset = heading_content_offset(level).min(area.width);
    let marker = format!("{} ", "#".repeat(usize::from(level)));
    let marker_area = Rect {
        width: content_offset,
        height: 1,
        ..area
    };
    ctx.with_area(marker_area, |ctx| {
        ctx.render_widget(Paragraph::new(marker).style(style.to_ratatui_style()));
    });

    if content_offset < area.width {
        let content_area = Rect {
            x: area.x.saturating_add(content_offset),
            width: area.width.saturating_sub(content_offset),
            ..area
        };
        ctx.with_area(content_area, |ctx| {
            ctx.render_widget(semantic_paragraph(&rendered, style));
        });
        content.record_link_hit_areas(
            content_area,
            content_area.width,
            CellAlignment::Left,
            RichTextWrapMode::Word,
            ctx,
        );
    } else if area.height > 1 {
        let content_area = Rect {
            y: area.y.saturating_add(1),
            height: area.height.saturating_sub(1),
            ..area
        };
        ctx.with_area(content_area, |ctx| {
            ctx.render_widget(semantic_paragraph(&rendered, style));
        });
        content.record_link_hit_areas(
            content_area,
            content_area.width,
            CellAlignment::Left,
            RichTextWrapMode::Word,
            ctx,
        );
    }
    content.clear_link_scroll_requests();
}

/// Returns the minimum height required by a Markdown-style semantic heading.
///
/// # Arguments
///
/// * `content` — Rich heading text to measure.
/// * `style` — Resolved style applied beneath rich-text spans.
/// * `level` — One-based semantic heading level.
/// * `width` — Available heading width in terminal cells.
///
/// # Returns
///
/// A [`u16`] row count that includes wrapping after the heading marker.
fn heading_min_height(content: &RichText, style: TuiStyle, level: u16, width: u16) -> u16 {
    let content_width = width.saturating_sub(heading_content_offset(level));
    if content_width == 0 {
        if width == 0 {
            return 0;
        }

        return 1u16.saturating_add(line_count_height(
            semantic_paragraph(content.text(), style).line_count(width),
        ));
    }

    line_count_height(semantic_paragraph(content.text(), style).line_count(content_width)).max(1)
}

impl HeadingView {
    pub(crate) fn focused_inline_link_rect(
        &self,
        ctx: &RenderCtx<'_, '_>,
    ) -> Option<ratatui::layout::Rect> {
        let area = ctx
            .active_layout_geometry(&self.metadata)
            .map_or(ctx.area(), |geometry| geometry.content_box);
        let offset = heading_content_offset(self.level.number()).min(area.width);
        let width = area.width.saturating_sub(offset);
        let (x, y, width) = if width == 0 {
            (area.x, area.y.saturating_add(1), area.width)
        } else {
            (area.x.saturating_add(offset), area.y, width)
        };
        let mut rect = self.content.focused_link_rect(width)?;
        rect.x = rect.x.saturating_add(x);
        rect.y = rect.y.saturating_add(y);
        Some(rect)
    }
}

impl HeadingView {
    /// Retrieves the scalable heading raster for the current content width.
    pub(super) fn graphics(
        &self,
        width: u16,
        ctx: &RenderCtx<'_, '_>,
    ) -> Option<std::sync::Arc<super::heading_graphics::HeadingRaster>> {
        if self.content.has_links() {
            return None;
        }
        let cell = ctx.heading_cell_pixels()?;
        let style = resolve_style(&self.metadata, ctx).to_ratatui_style();
        super::heading_graphics::raster(
            self.content.text(),
            style,
            self.level.number(),
            width,
            cell,
            ctx.terminal_font(),
            ctx.terminal_palette(),
        )
    }

    /// Paints a heading image into the visible part of its assigned content box.
    pub(crate) fn render_graphics(
        &self,
        content: Rect,
        source: ratatui::layout::Position,
        destination: Rect,
        ctx: &mut RenderCtx<'_, '_>,
    ) -> bool {
        let Some(raster) = self.graphics(content.width, ctx) else {
            return false;
        };
        let image = Rect::new(
            content.x,
            content.y,
            raster.size.width,
            raster.size.height.min(content.height),
        );
        let visible = image.intersection(Rect::new(
            source.x,
            source.y,
            destination.width,
            destination.height,
        ));
        if visible.is_empty() {
            self.metadata.clear_scroll_to_anchor_request();
            return true;
        }
        let area = Rect::new(
            destination.x + (visible.x - source.x),
            destination.y + (visible.y - source.y),
            visible.width,
            visible.height,
        );
        let rendered = ctx.render_heading_raster(
            &raster.image,
            raster.size,
            ratatui::layout::Position::new(visible.x - image.x, visible.y - image.y),
            area,
        );
        if rendered {
            self.metadata.clear_scroll_to_anchor_request();
        }
        rendered
    }
}

impl View for HeadingView {
    crate::view::core::events::impl_builtin_event_dispatch!();

    fn render(&self, ctx: &mut RenderCtx<'_, '_>) -> Result<()> {
        let geometry = ctx.active_layout_geometry(&self.metadata);
        let area = geometry.map_or(ctx.area(), |geometry| geometry.content_box);
        if self.graphics(area.width, ctx).is_some() {
            let style = resolve_style(&self.metadata, ctx);
            let border = geometry.map_or(area, |geometry| geometry.border_box);
            ctx.with_area(border, |ctx| ctx.render_widget(style.to_block()));
            if self.render_graphics(area, area.as_position(), area, ctx) {
                return Ok(());
            }
        }
        render_heading(&self.content, &self.metadata, self.level.number(), ctx);
        self.metadata.clear_scroll_to_anchor_request();
        Ok(())
    }

    fn measure(
        &self,
        known_dimensions: LayoutSize<Option<f32>>,
        available_space: LayoutSize<AvailableSpace>,
        ctx: &mut RenderCtx<'_, '_>,
    ) -> LayoutSize<f32> {
        if let Some(width) = known_dimensions
            .width
            .or_else(|| available_space.width.definite())
            && let Some(raster) = self.graphics(cells_to_u16(width), ctx)
        {
            return LayoutSize::new(
                width,
                known_dimensions
                    .height
                    .unwrap_or(f32::from(raster.size.height)),
            );
        }
        let style = resolve_style(&self.metadata, ctx);
        let marker_width = heading_content_offset(self.level.number());
        let (min_content, max_content) = rich_text_intrinsic_widths(self.content.text());
        let width = resolve_intrinsic_axis(
            known_dimensions.width,
            available_space.width,
            f32::from(min_content.saturating_add(marker_width)),
            f32::from(max_content.saturating_add(marker_width)),
        );
        let height = known_dimensions.height.map_or_else(
            || {
                f32::from(heading_min_height(
                    &self.content,
                    style,
                    self.level.number(),
                    cells_to_u16(width),
                ))
            },
            sanitize_cells,
        );
        LayoutSize::new(width, height)
    }

    fn style_metadata(&self) -> Option<&StyleMetadata> {
        Some(&self.metadata)
    }
    fn style_metadata_mut(&mut self) -> Option<&mut StyleMetadata> {
        Some(&mut self.metadata)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    impl_rich_text_view!();

    fn can_reconcile_from(&self, previous: &dyn View) -> bool {
        previous
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|previous| self.level == previous.level)
    }

    fn __focused_control_span(&self, ctx: &mut RenderCtx<'_, '_>) -> Option<(u32, u32)> {
        let area = ctx.area();
        if self.metadata.scroll_to_anchor_requested() {
            return Some((0, u32::from(area.height)));
        }
        if !self.content.focused_link_requested_scroll() {
            return None;
        }

        let offset = heading_content_offset(self.level.number()).min(area.width);
        let content_width = area.width.saturating_sub(offset);
        if content_width > 0 {
            self.content
                .focused_link_span(content_width)
                .map(|span| span.into_tuple())
        } else {
            self.content
                .focused_link_span(area.width)
                .map(|span| span.offset_by(1).into_tuple())
        }
    }
}

impl_styled_view!(HeadingView);
impl_textual_view!(HeadingView);
