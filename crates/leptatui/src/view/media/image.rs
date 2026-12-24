//! Path-backed terminal image view.

use std::path::PathBuf;

use ratatui::layout::Rect;

use crate::view::core::{
    capabilities::impl_styled_view,
    measurement::{AvailableSpace, measure_fixed},
    render::resolve_style,
};
use crate::view::{StyleMetadata, View, ViewType};
use crate::{LayoutSize, TuiSize, app::Result, component::RenderCtx};

/// Source data used by an image view.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ImageSource {
    /// Image loaded from a filesystem path.
    Path(PathBuf),
}

impl From<PathBuf> for ImageSource {
    /// Converts a path buffer into a path-backed image source.
    ///
    /// # Arguments
    ///
    /// * `value` — Path to load when rendering the image.
    ///
    /// # Returns
    ///
    /// An [`ImageSource::Path`] containing `value`.
    fn from(value: PathBuf) -> Self {
        Self::Path(value)
    }
}

impl From<&str> for ImageSource {
    /// Converts a borrowed path into a path-backed image source.
    ///
    /// # Arguments
    ///
    /// * `value` — Path to copy into the image source.
    ///
    /// # Returns
    ///
    /// An [`ImageSource::Path`] containing `value`.
    fn from(value: &str) -> Self {
        Self::Path(PathBuf::from(value))
    }
}

impl From<String> for ImageSource {
    /// Converts an owned path string into a path-backed image source.
    ///
    /// # Arguments
    ///
    /// * `value` — Path string to move into the image source.
    ///
    /// # Returns
    ///
    /// An [`ImageSource::Path`] containing `value`.
    fn from(value: String) -> Self {
        Self::Path(PathBuf::from(value))
    }
}

/// Path-backed terminal image with deterministic text fallback.
#[derive(Debug, PartialEq)]
pub struct ImageView {
    /// Image source to render.
    pub(crate) source: ImageSource,
    /// Intrinsic pixel dimensions for responsive Markdown images.
    pixel_dimensions: Option<(u32, u32)>,
    /// Optional fallback text.
    pub(crate) alt: Option<String>,
    /// Selector and runtime metadata.
    pub(crate) metadata: StyleMetadata,
}

impl ImageView {
    /// Enables responsive sizing for a Markdown image.
    ///
    /// # Arguments
    ///
    /// * `dimensions` — Native image dimensions in pixels.
    ///
    /// # Returns
    ///
    /// An image view measured using its intrinsic dimensions.
    pub(crate) fn with_pixel_dimensions(mut self, dimensions: (u32, u32)) -> Self {
        self.pixel_dimensions = Some(dimensions);
        self
    }

    /// Stores fallback text for unavailable image rendering.
    ///
    /// # Arguments
    ///
    /// * `alt` — Text displayed when terminal image rendering is unavailable.
    ///
    /// # Returns
    ///
    /// This image view with fallback text configured.
    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = Some(alt.into());
        self
    }
}

/// Creates an image view.
///
/// # Arguments
///
/// * `source` — Filesystem-backed image source.
///
/// # Returns
///
/// An [`ImageView`] with no fallback text.
pub fn image(source: impl Into<ImageSource>) -> ImageView {
    ImageView {
        source: source.into(),
        pixel_dimensions: None,
        alt: None,
        metadata: StyleMetadata::new(ViewType::Image),
    }
}

impl ImageView {
    /// Returns the configured image source.
    pub fn source(&self) -> &ImageSource {
        &self.source
    }

    /// Returns optional fallback text.
    pub fn alt_text(&self) -> Option<&str> {
        self.alt.as_deref()
    }
}

impl ImageView {
    /// Bounds the painted image to its configured or responsive content size.
    ///
    /// # Arguments
    ///
    /// * `area` — Available content rectangle.
    /// * `image_size` — Authored image size.
    /// * `ctx` — Render context supplying terminal cell dimensions.
    ///
    /// # Returns
    ///
    /// A rectangle containing only the image or its fallback.
    pub(crate) fn render_area(
        &self,
        area: Rect,
        image_size: Option<TuiSize>,
        ctx: &RenderCtx<'_, '_>,
    ) -> Rect {
        let size = image_size.or_else(|| {
            let dimensions = self.pixel_dimensions?;
            let cells = ctx.image_cell_pixels()?;
            let size = responsive_size(dimensions, cells, f32::from(area.width));
            Some(TuiSize::new(size.width as u16, size.height as u16))
        });
        let Some(size) = size else {
            return area;
        };
        Rect {
            width: size.width.min(area.width),
            height: size.height.min(area.height),
            ..area
        }
    }
}

/// Fits native image pixels into the available terminal columns.
///
/// # Arguments
///
/// * `dimensions` — Image width and height in pixels.
/// * `cells` — Terminal cell width and height in pixels.
/// * `available` — Available width in terminal columns.
///
/// # Returns
///
/// A layout size in terminal cells, rounded up to contain the fitted image.
fn responsive_size(
    (width, height): (u32, u32),
    (cell_width, cell_height): (u16, u16),
    available: f32,
) -> LayoutSize<f32> {
    let natural_width = (width as f32 / f32::from(cell_width.max(1))).max(1.0);
    let columns = natural_width.ceil().min(available);
    let scale = (columns / natural_width).min(1.0);
    let rows = (height as f32 * scale / f32::from(cell_height.max(1)))
        .ceil()
        .max(1.0);
    LayoutSize::new(columns, rows)
}

impl View for ImageView {
    crate::view::core::events::impl_builtin_event_dispatch!();

    fn render(&self, ctx: &mut RenderCtx<'_, '_>) -> Result<()> {
        let style = resolve_style(&self.metadata, ctx);
        let ImageSource::Path(path) = &self.source;
        let area = if let Some(geometry) = ctx.active_layout_geometry(&self.metadata) {
            ctx.with_area(geometry.border_box, |ctx| {
                ctx.render_widget(style.to_block());
            });
            self.render_area(geometry.content_box, style.image_size, ctx)
        } else {
            self.render_area(ctx.area(), style.image_size, ctx)
        };
        ctx.with_area(area, |ctx| {
            ctx.render_terminal_image_path(path, self.alt.as_deref(), style.to_ratatui_style());
        });
        Ok(())
    }

    fn measure(
        &self,
        known_dimensions: LayoutSize<Option<f32>>,
        available_space: LayoutSize<AvailableSpace>,
        ctx: &mut RenderCtx<'_, '_>,
    ) -> LayoutSize<f32> {
        let configured = resolve_style(&self.metadata, ctx).image_size;
        if configured.is_none()
            && let Some(dimensions) = self.pixel_dimensions
        {
            if let Some(cells) = ctx.image_cell_pixels() {
                let available = known_dimensions
                    .width
                    .or_else(|| available_space.width.definite())
                    .unwrap_or(f32::from(ctx.area().width));
                return measure_fixed(
                    responsive_size(dimensions, cells, available),
                    known_dimensions,
                );
            }
            return crate::paragraph(self.alt.as_deref().unwrap_or("Image")).measure(
                known_dimensions,
                available_space,
                ctx,
            );
        }
        let size = configured.unwrap_or_else(|| TuiSize::new(1, 1));
        measure_fixed(
            LayoutSize::new(f32::from(size.width), f32::from(size.height)),
            known_dimensions,
        )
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
}

impl_styled_view!(ImageView);

impl ImageView {
    /// Updates the caller-owned property without replacing retained view state.
    ///
    /// # Arguments
    ///
    /// * `value` — Latest property value.
    /// * `_initial` — Whether this is the first supplied property value.
    ///
    /// # Returns
    ///
    /// This view with the updated property.
    #[doc(hidden)]
    pub fn __value(mut self, value: impl Into<ImageSource>, _initial: bool) -> Self {
        self.source = value.into();
        self
    }
}

/// Verifies responsive images fit the terminal width without growing past native size.
///
/// # Example Under Test
///
/// ```text
/// 800x400 image, 10x20 pixel cells, 40 or 120 available columns
/// ```
///
/// # Assertions
///
/// - The narrower layout scales both dimensions.
/// - The wider layout uses the native dimensions in cells.
#[test]
fn responsive_image_size_preserves_aspect_ratio() {
    assert_eq!(
        responsive_size((800, 400), (10, 20), 40.0),
        LayoutSize::new(40.0, 10.0),
    );
    assert_eq!(
        responsive_size((800, 400), (10, 20), 120.0),
        LayoutSize::new(80.0, 20.0),
    );
}
