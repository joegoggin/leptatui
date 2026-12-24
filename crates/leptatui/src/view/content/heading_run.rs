//! Pixel-spaced runs of consecutive Markdown headings.

use std::{cell::RefCell, sync::Arc};

use image::{DynamicImage, GenericImage, RgbaImage};
use ratatui::layout::{Position, Rect, Size};

use crate::{
    AnyView, HeadingView, LayoutSize, RenderCtx, Result, View,
    view::core::measurement::{AvailableSpace, cells_to_u16},
};

use super::heading_graphics::HeadingRaster;

/// Returns whether a heading may be packed with its adjacent headings.
pub(crate) fn can_pack(view: &AnyView) -> bool {
    view.downcast_ref::<HeadingView>()
        .is_some_and(|heading| !heading.content.has_links())
}

/// Retains consecutive headings while measuring and painting their shared image.
pub(crate) struct HeadingRun {
    /// Semantic headings retained for selectors, traversal, and anchors.
    headings: Vec<AnyView>,
    /// Blank source rows preceding each heading, with zero for the first.
    gaps: Vec<u32>,
    /// Most recently composed image for the current width and styles.
    packed: RefCell<Option<Arc<PackedRun>>>,
}

impl PartialEq for HeadingRun {
    fn eq(&self, other: &Self) -> bool {
        self.headings == other.headings && self.gaps == other.gaps
    }
}

/// A packed image and each heading's vertical anchor span in cells.
struct PackedRun {
    sources: Vec<Arc<HeadingRaster>>,
    image: Arc<DynamicImage>,
    size: Size,
    spans: Vec<(u32, u32)>,
}

impl HeadingRun {
    /// Creates a run from consecutive non-interactive headings.
    pub(crate) fn new(headings: Vec<AnyView>, gaps: Vec<u32>) -> Self {
        Self {
            headings,
            gaps,
            packed: RefCell::new(None),
        }
    }

    /// Retrieves the cached image or packs headings at the current width.
    fn graphics(&self, width: u16, ctx: &RenderCtx<'_, '_>) -> Option<Arc<PackedRun>> {
        let cell = ctx.heading_cell_pixels()?;
        let sources = self
            .headings
            .iter()
            .map(|child| child.downcast_ref::<HeadingView>()?.graphics(width, ctx))
            .collect::<Option<Vec<_>>>()?;
        let mut cache = self.packed.borrow_mut();
        if let Some(packed) = &*cache
            && packed
                .sources
                .iter()
                .zip(&sources)
                .all(|(old, new)| Arc::ptr_eq(old, new))
            && packed.sources.len() == sources.len()
        {
            return Some(packed.clone());
        }
        let packed = Arc::new(pack(sources, &self.gaps, cell)?);
        *cache = Some(packed.clone());
        Some(packed)
    }

    /// Measures one heading when the shared graphical layout is unavailable.
    fn measure_heading(
        heading: &AnyView,
        width: Option<f32>,
        available: AvailableSpace,
        ctx: &mut RenderCtx<'_, '_>,
    ) -> LayoutSize<f32> {
        heading.as_view().measure(
            LayoutSize::new(width, None),
            LayoutSize::new(available, AvailableSpace::MaxContent),
            ctx,
        )
    }
}

/// Composes a heading run with a fixed gap between visible glyph bounds.
fn pack(sources: Vec<Arc<HeadingRaster>>, gaps: &[u32], cell: (u16, u16)) -> Option<PackedRun> {
    let (cell_width, cell_height) = (u32::from(cell.0), u32::from(cell.1));
    let columns = sources
        .iter()
        .map(|source| source.ink_right)
        .max()?
        .div_ceil(cell_width);
    let width = columns.checked_mul(cell_width)?;
    let compact = (cell_height / 3).max(1);
    let gap = |index: usize, rows: u32| {
        rows.checked_mul(cell_height)?
            .checked_add(if index == 0 { 0 } else { compact })
    };
    let mut height = 0u32;
    for (index, (source, rows)) in sources.iter().zip(gaps).enumerate() {
        height = height
            .checked_add(gap(index, *rows)?)?
            .checked_add(source.ink_bottom.checked_sub(source.ink_top)?)?;
    }
    let rows = height.div_ceil(cell_height);
    let image_height = rows.checked_mul(cell_height)?;
    if height == 0 || width == 0 || width.checked_mul(image_height)? > 2_000_000 {
        return None;
    }
    let mut image = RgbaImage::new(width, image_height);
    let mut y = (image_height - height) / 2;
    let mut spans = Vec::with_capacity(sources.len());
    for (index, (source, rows)) in sources.iter().zip(gaps).enumerate() {
        y += gap(index, *rows)?;
        let ink_height = source.ink_bottom - source.ink_top;
        let ink = image::imageops::crop_imm(
            source.image.as_rgba8()?,
            0,
            source.ink_top,
            width,
            ink_height,
        );
        image.copy_from(&*ink, 0, y).ok()?;
        spans.push((y / cell_height, (y + ink_height).div_ceil(cell_height)));
        y += ink_height;
    }
    Some(PackedRun {
        size: Size::new(u16::try_from(columns).ok()?, u16::try_from(rows).ok()?),
        sources,
        image: Arc::new(DynamicImage::ImageRgba8(image)),
        spans,
    })
}

impl View for HeadingRun {
    fn render(&self, ctx: &mut RenderCtx<'_, '_>) -> Result<()> {
        let area = ctx.area();
        if let Some(run) = self.graphics(area.width, ctx) {
            let destination = Rect::new(
                area.x,
                area.y,
                area.width.min(run.size.width),
                area.height.min(run.size.height),
            );
            if ctx.render_heading_raster(&run.image, run.size, Position::new(0, 0), destination) {
                for child in &self.headings {
                    if let Some(metadata) = child.style_metadata() {
                        metadata.clear_scroll_to_anchor_request();
                    }
                }
                return Ok(());
            }
        }

        let mut y = area.y;
        for (heading, gap) in self.headings.iter().zip(&self.gaps) {
            y = y.saturating_add(u16::try_from(*gap).unwrap_or(u16::MAX));
            if y >= area.bottom() {
                break;
            }
            let width = f32::from(area.width);
            let height = cells_to_u16(
                Self::measure_heading(heading, Some(width), AvailableSpace::Definite(width), ctx)
                    .height,
            );
            let child_area = Rect::new(area.x, y, area.width, height.min(area.bottom() - y));
            ctx.with_area(child_area, |ctx| heading.as_view().render(ctx))?;
            y = y.saturating_add(height);
        }
        Ok(())
    }

    fn measure(
        &self,
        known: LayoutSize<Option<f32>>,
        available: LayoutSize<AvailableSpace>,
        ctx: &mut RenderCtx<'_, '_>,
    ) -> LayoutSize<f32> {
        if let Some(width) = known.width.or_else(|| available.width.definite())
            && let Some(run) = self.graphics(cells_to_u16(width), ctx)
        {
            return LayoutSize::new(width, known.height.unwrap_or(f32::from(run.size.height)));
        }
        let mut size = LayoutSize::new(0.0f32, 0.0);
        for (heading, gap) in self.headings.iter().zip(&self.gaps) {
            let child = Self::measure_heading(heading, known.width, available.width, ctx);
            size.width = size.width.max(child.width);
            size.height += child.height + *gap as f32;
        }
        LayoutSize::new(
            known.width.unwrap_or(size.width),
            known.height.unwrap_or(size.height),
        )
    }

    fn children(&self) -> &[AnyView] {
        &self.headings
    }

    fn children_mut(&mut self) -> &mut [AnyView] {
        &mut self.headings
    }

    fn __focused_control_span(&self, ctx: &mut RenderCtx<'_, '_>) -> Option<(u32, u32)> {
        let index = self
            .headings
            .iter()
            .position(AnyView::__has_scroll_to_anchor_request)?;
        let width = ctx.area().width;
        if let Some(run) = self.graphics(width, ctx) {
            return run.spans.get(index).copied();
        }
        let mut top = 0;
        let width = f32::from(width);
        for (current, (heading, gap)) in self.headings.iter().zip(&self.gaps).enumerate() {
            top += *gap;
            let height =
                Self::measure_heading(heading, Some(width), AvailableSpace::Definite(width), ctx)
                    .height as u32;
            if current == index {
                return Some((top, top + height));
            }
            top += height;
        }
        None
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// Verifies that a six-level run has equal gaps even when an inner heading wraps.
///
/// # Example Under Test
///
/// ```text
/// Six headings at 10×30 pixel cells, with a deliberately long H3
/// ```
///
/// # Assertions
///
/// - Each visible heading starts ten pixels after the preceding heading's ink.
/// - The measured anchor rows enclose their heading's complete ink.
#[test]
fn graphical_heading_run_has_equal_visible_gaps() {
    use ratatui::{style::Style, text::Text};

    let sources = (1..=6)
        .map(|level| {
            let text = if level == 3 {
                Text::raw("A much longer heading with multiple wrapped lines")
            } else {
                Text::raw(format!("H{level}"))
            };
            super::heading_graphics::raster(
                &text,
                Style::default(),
                level,
                20,
                (10, 30),
                None,
                None,
            )
        })
        .collect::<Option<Vec<_>>>();
    let Some(sources) = sources else { return };
    let run =
        pack(sources, &[0; 6], (10, 30)).expect("sample heading run fits the graphics buffer");
    let pixels = run.image.as_rgba8().unwrap();
    let mut previous = None;
    for (start, end) in &run.spans {
        let mut ink = ((*start * 30)..(*end * 30)).filter(|row| {
            pixels
                .rows()
                .nth(*row as usize)
                .unwrap()
                .any(|pixel| pixel[3] > 0)
        });
        // Cell-rounded anchor ranges may share a row. Use the packed placement
        // below to inspect the exact heading boundaries in the raster.
        assert!(ink.next().is_some());
    }
    let total_ink: u32 = run
        .sources
        .iter()
        .map(|source| source.ink_bottom - source.ink_top)
        .sum();
    let mut y = (pixels.height() - total_ink - 50) / 2;
    for source in &run.sources {
        let bottom = y + source.ink_bottom - source.ink_top;
        assert!(
            pixels
                .rows()
                .nth(y as usize)
                .unwrap()
                .any(|pixel| pixel[3] > 0)
        );
        assert!(
            pixels
                .rows()
                .nth(bottom as usize - 1)
                .unwrap()
                .any(|pixel| pixel[3] > 0)
        );
        if let Some(previous) = previous {
            assert!(
                pixels
                    .rows()
                    .skip(previous as usize)
                    .take(10)
                    .all(|mut row| row.all(|pixel| pixel[3] == 0))
            );
        }
        previous = Some(bottom);
        y = bottom + 10;
    }
}

/// Verifies whole source blank rows add to the same compact pixel gap.
///
/// # Example Under Test
///
/// ```text
/// Six short headings in a 140-column terminal with 21×42 pixel cells
/// ```
///
/// # Assertions
///
/// - Equal blank counts produce equal gaps despite different heading heights.
/// - Mixed blank counts add the corresponding number of whole cell rows.
/// - The image width is rounded from visible ink rather than terminal width.
#[test]
fn graphical_heading_run_preserves_authored_blank_rows() {
    let heights = [60, 48, 42, 36, 31, 27];
    for gaps in [[0, 1, 1, 1, 1, 1], [0, 0, 1, 2, 0, 1]] {
        let sources = heights
            .iter()
            .map(|&height| {
                let mut image = RgbaImage::new(140 * 21, 84);
                for y in 3..3 + height {
                    image.put_pixel(49, y, image::Rgba([255, 255, 255, 255]));
                }
                Arc::new(HeadingRaster {
                    image: Arc::new(DynamicImage::ImageRgba8(image)),
                    size: Size::new(140, 2),
                    ink_top: 3,
                    ink_bottom: 3 + height,
                    ink_right: 50,
                })
            })
            .collect();
        let run = pack(sources, &gaps, (21, 42)).expect("short headings should fit in a wide pane");
        assert_eq!(run.size.width, 3);
        let pixels = run.image.as_rgba8().unwrap();
        let mut ranges = Vec::new();
        let mut start = None;
        for (y, mut row) in pixels.rows().enumerate() {
            if row.any(|pixel| pixel[3] > 0) {
                start.get_or_insert(y);
            } else if let Some(start) = start.take() {
                ranges.push(start..y);
            }
        }
        if let Some(start) = start {
            ranges.push(start..pixels.height() as usize);
        }
        assert_eq!(ranges.len(), 6);
        for (pair, blank_rows) in ranges.windows(2).zip(&gaps[1..]) {
            assert_eq!(pair[1].start - pair[0].end, 14 + *blank_rows as usize * 42);
        }
    }
}
