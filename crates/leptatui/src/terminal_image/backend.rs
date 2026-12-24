//! Terminal image backend support.
//!
//! This module detects terminal graphics protocol support at runtime, renders
//! path-backed images when possible, and provides deterministic text fallback
//! when the active terminal or render target cannot display images.

use std::{
    fmt,
    path::Path,
    sync::{Arc, Mutex},
};

use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect, Size},
    widgets::Widget,
};
use ratatui_image::sliced::{SignedPosition, SlicedImage};

use super::{
    cache::TerminalImageCache,
    fallback::{TerminalImageFallback, TerminalImageRenderOutcome},
};

/// Runtime support for terminal image rendering.
#[derive(Clone)]
pub(crate) struct TerminalImageSupport {
    inner: TerminalImageSupportInner,
    cache: Arc<Mutex<TerminalImageCache>>,
    font: Option<Arc<super::TerminalFont>>,
    palette: Option<Arc<super::TerminalPalette>>,
}

/// Concrete terminal image support state.
#[derive(Clone, Debug)]
enum TerminalImageSupportInner {
    /// No graphics protocol was detected.
    Unavailable,
    /// A real terminal graphics protocol is available.
    Protocol(ratatui_image::picker::Picker),
}

impl Default for TerminalImageSupport {
    /// Returns fallback-only terminal image support.
    ///
    /// # Returns
    ///
    /// A [`TerminalImageSupport`] value that reports unavailable graphics
    /// protocol support.
    fn default() -> Self {
        Self::unavailable()
    }
}

impl fmt::Debug for TerminalImageSupport {
    /// Formats terminal image support without exposing cached protocol data.
    ///
    /// # Arguments
    ///
    /// * `formatter` — Formatter receiving the debug representation.
    ///
    /// # Returns
    ///
    /// A [`fmt::Result`] indicating whether formatting succeeded.
    ///
    /// # Errors
    ///
    /// Returns [`fmt::Error`] if writing to the formatter fails.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cached_images = self.cache.try_lock().map(|cache| cache.len()).ok();

        formatter
            .debug_struct("TerminalImageSupport")
            .field("inner", &self.inner)
            .field("cached_images", &cached_images)
            .finish()
    }
}

impl TerminalImageSupport {
    /// Creates a Kitty graphics backend with fixed metrics for rendering tests.
    #[cfg(test)]
    pub(crate) fn test_kitty() -> Self {
        use ratatui_image::picker::{Picker, ProtocolType};
        let mut picker = Picker::halfblocks();
        picker.set_protocol_type(ProtocolType::Kitty);
        Self::with_inner(TerminalImageSupportInner::Protocol(picker))
    }

    /// Returns the pixel dimensions of a cell on a graphics-capable terminal.
    pub(crate) fn cell_pixels(&self) -> Option<(u16, u16)> {
        match &self.inner {
            TerminalImageSupportInner::Protocol(picker) => {
                let size = picker.font_size();
                Some((size.width, size.height))
            }
            TerminalImageSupportInner::Unavailable => None,
        }
    }

    /// Paints a clipped portion of an encoded in-memory raster.
    pub(crate) fn render_raster(
        &self,
        image: &Arc<image::DynamicImage>,
        size: Size,
        source: Position,
        area: Rect,
        buffer: &mut Buffer,
    ) -> bool {
        let TerminalImageSupportInner::Protocol(picker) = &self.inner else {
            return false;
        };
        let Ok(mut cache) = self.cache.lock() else {
            return false;
        };
        let Some(protocol) = cache.raster_protocol(picker, image, size) else {
            return false;
        };
        let x = -i16::try_from(source.x).unwrap_or(i16::MAX);
        let y = -i16::try_from(source.y).unwrap_or(i16::MAX);
        SlicedImage::new(protocol, SignedPosition::from((x, y))).render(area, buffer);
        true
    }

    /// Returns the font preferences discovered at terminal startup.
    pub(crate) fn font(&self) -> Option<&Arc<super::TerminalFont>> {
        self.font.as_ref()
    }

    /// Returns the saved terminal palette used by graphical text.
    pub(crate) fn palette(&self) -> Option<&Arc<super::TerminalPalette>> {
        self.palette.as_ref()
    }

    /// Detects terminal image support from stdio.
    ///
    /// # Returns
    ///
    /// A [`TerminalImageSupport`] value containing the detected image backend
    /// or deterministic fallback state.
    pub(crate) fn query_stdio() -> Self {
        query_stdio()
    }

    /// Returns support state for unavailable image support.
    ///
    /// # Returns
    ///
    /// A [`TerminalImageSupport`] value that falls back because no supported
    /// terminal image protocol is available.
    fn unavailable() -> Self {
        Self::with_inner(TerminalImageSupportInner::Unavailable)
    }

    /// Creates support state with an empty shared image cache.
    fn with_inner(inner: TerminalImageSupportInner) -> Self {
        Self {
            inner,
            cache: Arc::new(Mutex::new(TerminalImageCache::default())),
            font: None,
            palette: None,
        }
    }

    /// Returns whether a terminal graphics protocol is available.
    ///
    /// # Returns
    ///
    /// A [`bool`] indicating whether this support state can attempt image
    /// protocol rendering.
    pub(crate) fn supports_protocol(&self) -> bool {
        matches!(self.inner, TerminalImageSupportInner::Protocol(_))
    }

    /// Renders a path-backed image into a Ratatui buffer when possible.
    ///
    /// # Arguments
    ///
    /// * `path` — Image file path to decode and render.
    /// * `area` — Terminal cell area assigned to the image.
    /// * `buffer` — Ratatui buffer receiving protocol output.
    ///
    /// # Returns
    ///
    /// A [`TerminalImageRenderOutcome`] describing whether protocol rendering
    /// succeeded or fallback text should be used.
    pub(crate) fn render_path_to_buffer(
        &self,
        path: &Path,
        area: Rect,
        buffer: &mut Buffer,
    ) -> TerminalImageRenderOutcome {
        if area.width == 0 || area.height == 0 {
            return TerminalImageRenderOutcome::Fallback(
                TerminalImageFallback::UnsupportedRenderTarget,
            );
        }

        self.render_path_to_buffer_sized(
            path,
            Size::new(area.width, area.height),
            0,
            0,
            area,
            buffer,
        )
    }

    /// Renders a cropped segment of a path-backed image into a Ratatui buffer.
    ///
    /// # Arguments
    ///
    /// * `path` — Image file path to decode and render.
    /// * `full_size` — Full terminal-cell size used before clipping.
    /// * `source_x` — Left column offset into the full image.
    /// * `source_y` — Top row offset into the full image.
    /// * `area` — Terminal cell area assigned to the visible image segment.
    /// * `buffer` — Ratatui buffer receiving protocol output.
    ///
    /// # Returns
    ///
    /// A [`TerminalImageRenderOutcome`] describing whether protocol rendering
    /// succeeded or fallback text should be used.
    pub(crate) fn render_path_to_buffer_clipped(
        &self,
        path: &Path,
        full_size: Size,
        source_x: u16,
        source_y: u16,
        area: Rect,
        buffer: &mut Buffer,
    ) -> TerminalImageRenderOutcome {
        if area.width == 0 || area.height == 0 || full_size.width == 0 || full_size.height == 0 {
            return TerminalImageRenderOutcome::Fallback(
                TerminalImageFallback::UnsupportedRenderTarget,
            );
        }

        self.render_path_to_buffer_sized(path, full_size, source_x, source_y, area, buffer)
    }

    /// Renders a path-backed image segment after size validation.
    ///
    /// # Arguments
    ///
    /// * `path` — Image file path to decode and render.
    /// * `full_size` — Full terminal-cell size used before clipping.
    /// * `source_x` — Left column offset into the full image.
    /// * `source_y` — Top row offset into the full image.
    /// * `area` — Terminal cell area assigned to the visible image segment.
    /// * `buffer` — Ratatui buffer receiving protocol output.
    ///
    /// # Returns
    ///
    /// A [`TerminalImageRenderOutcome`] describing protocol or fallback output.
    fn render_path_to_buffer_sized(
        &self,
        path: &Path,
        full_size: Size,
        source_x: u16,
        source_y: u16,
        area: Rect,
        buffer: &mut Buffer,
    ) -> TerminalImageRenderOutcome {
        match &self.inner {
            TerminalImageSupportInner::Unavailable => {
                TerminalImageRenderOutcome::Fallback(TerminalImageFallback::UnsupportedTerminal)
            }
            TerminalImageSupportInner::Protocol(picker) => render_cached_sliced_protocol(
                picker,
                &self.cache,
                path,
                full_size,
                Position::new(source_x, source_y),
                area,
                buffer,
            ),
        }
    }
}

/// Queries stdio for supported terminal image protocols.
///
/// # Returns
///
/// A [`TerminalImageSupport`] value with a protocol picker when Kitty, Sixel,
/// or iTerm2 support is detected, otherwise fallback-only support.
fn query_stdio() -> TerminalImageSupport {
    use ratatui_image::picker::{Picker, ProtocolType};

    let Ok(picker) = Picker::from_query_stdio() else {
        return TerminalImageSupport::unavailable();
    };

    match picker.protocol_type() {
        ProtocolType::Sixel | ProtocolType::Kitty | ProtocolType::Iterm2 => {
            let mut support =
                TerminalImageSupport::with_inner(TerminalImageSupportInner::Protocol(picker));
            if let Some(config) = super::terminal_font::ghostty_config() {
                support.font = Some(Arc::new(super::TerminalFont::parse(&config)));
                support.palette = Some(Arc::new(super::TerminalPalette::parse(&config)));
            }
            support
        }
        ProtocolType::Halfblocks => TerminalImageSupport::unavailable(),
    }
}

/// Renders a cached sliced protocol with a detected protocol picker.
///
/// # Arguments
///
/// * `picker` — Detected protocol picker used to create cached image state.
/// * `cache` — Shared path-backed terminal-image cache.
/// * `path` — Image file path to decode and render.
/// * `full_size` — Full terminal-cell size used before clipping.
/// * `source` — Left column and top row offsets into the full image.
/// * `area` — Terminal cell area assigned to the visible image segment.
/// * `buffer` — Ratatui buffer receiving protocol output.
///
/// # Returns
///
/// A [`TerminalImageRenderOutcome`] describing protocol rendering success or
/// fallback behavior.
fn render_cached_sliced_protocol(
    picker: &ratatui_image::picker::Picker,
    cache: &Arc<Mutex<TerminalImageCache>>,
    path: &Path,
    full_size: Size,
    source: Position,
    area: Rect,
    buffer: &mut Buffer,
) -> TerminalImageRenderOutcome {
    let Ok(mut cache) = cache.lock() else {
        return TerminalImageRenderOutcome::Fallback(TerminalImageFallback::RenderFailed);
    };
    let protocol = match cache.sliced_protocol(picker, path, full_size) {
        Ok(protocol) => protocol,
        Err(reason) => return TerminalImageRenderOutcome::Fallback(reason),
    };
    let x = -i16::try_from(source.x).unwrap_or(i16::MAX);
    let y = -i16::try_from(source.y).unwrap_or(i16::MAX);

    SlicedImage::new(protocol, SignedPosition::from((x, y))).render(area, buffer);
    TerminalImageRenderOutcome::Rendered
}
