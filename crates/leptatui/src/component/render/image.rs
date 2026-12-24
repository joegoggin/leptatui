//! Terminal-image rendering integration for [`RenderCtx`].

use std::path::Path;

use ratatui::{
    buffer::Buffer,
    layout::{Rect, Size},
    style::Style,
};

use crate::terminal_image::{
    TerminalImageFallback, TerminalImageRenderOutcome, TerminalImageSupport,
    render_terminal_image_fallback,
};

use super::RenderCtx;

impl RenderCtx<'_, '_> {
    /// Returns the active terminal graphics cell size when available.
    pub(crate) fn image_cell_pixels(&self) -> Option<(u16, u16)> {
        self.target
            .supports_terminal_images()
            .then(|| self.terminal_images.cell_pixels())
            .flatten()
    }

    /// Returns cell metrics for headings painted on the frame or in a clip buffer.
    ///
    /// # Returns
    ///
    /// An optional pair of cell width and height in pixels.
    pub(crate) fn heading_cell_pixels(&self) -> Option<(u16, u16)> {
        self.terminal_images.cell_pixels()
    }

    /// Returns the active terminal's discovered font preferences.
    pub(crate) fn terminal_font(
        &self,
    ) -> Option<&std::sync::Arc<crate::terminal_image::TerminalFont>> {
        self.terminal_images.font()
    }

    /// Returns the saved terminal colors available to graphical headings.
    pub(crate) fn terminal_palette(
        &self,
    ) -> Option<&std::sync::Arc<crate::terminal_image::TerminalPalette>> {
        self.terminal_images.palette()
    }

    /// Paints a clipped slice of an in-memory heading raster.
    pub(crate) fn render_heading_raster(
        &mut self,
        image: &std::sync::Arc<image::DynamicImage>,
        size: Size,
        source: ratatui::layout::Position,
        area: Rect,
    ) -> bool {
        let Some((local, _)) = self.hit_mapper.map_with_local_clip(area) else {
            return true;
        };
        let source = ratatui::layout::Position::new(
            source.x.saturating_add(local.x - area.x),
            source.y.saturating_add(local.y - area.y),
        );
        self.terminal_images
            .render_raster(image, size, source, local, self.target.buffer_mut())
    }

    /// Renders a path-backed terminal image or deterministic fallback text.
    #[allow(dead_code)]
    pub(crate) fn render_terminal_image_path(
        &mut self,
        path: &Path,
        alt: Option<&str>,
        fallback_style: Style,
    ) -> TerminalImageRenderOutcome {
        self.render_terminal_image_or_fallback(
            alt,
            fallback_style,
            |terminal_images, area, buffer| {
                terminal_images.render_path_to_buffer(path, area, buffer)
            },
        )
    }

    /// Renders a cropped segment of a path-backed terminal image.
    ///
    /// # Arguments
    ///
    /// * `path` — Image path decoded for terminal rendering.
    /// * `alt` — Optional fallback text.
    /// * `fallback_style` — Style applied to fallback cells.
    /// * `full_size` — Full image size before clipping.
    /// * `source_x` — First source column retained in the visible segment.
    /// * `source_y` — First source row retained in the visible segment.
    ///
    /// # Returns
    ///
    /// A [`TerminalImageRenderOutcome`] describing protocol or fallback output.
    pub(crate) fn render_terminal_image_path_clipped(
        &mut self,
        path: &Path,
        alt: Option<&str>,
        fallback_style: Style,
        full_size: Size,
        source_x: u16,
        source_y: u16,
    ) -> TerminalImageRenderOutcome {
        if !self.target.supports_terminal_images() {
            let reason = TerminalImageFallback::UnsupportedRenderTarget;
            self.render_terminal_image_fallback_clipped(
                reason,
                alt,
                fallback_style,
                full_size,
                source_x,
                source_y,
            );
            return TerminalImageRenderOutcome::Fallback(reason);
        }

        let area = self.area;
        let terminal_images = self.terminal_images.clone();
        let outcome = terminal_images.render_path_to_buffer_clipped(
            path,
            full_size,
            source_x,
            source_y,
            area,
            self.target.buffer_mut(),
        );
        if let TerminalImageRenderOutcome::Fallback(reason) = outcome {
            self.render_terminal_image_fallback_clipped(
                reason,
                alt,
                fallback_style,
                full_size,
                source_x,
                source_y,
            );
        }

        outcome
    }

    /// Runs a terminal-image render operation and writes fallback text when needed.
    fn render_terminal_image_or_fallback(
        &mut self,
        alt: Option<&str>,
        fallback_style: Style,
        render: impl FnOnce(&TerminalImageSupport, Rect, &mut Buffer) -> TerminalImageRenderOutcome,
    ) -> TerminalImageRenderOutcome {
        if !self.target.supports_terminal_images() {
            let reason = TerminalImageFallback::UnsupportedRenderTarget;
            self.render_terminal_image_fallback(reason, alt, fallback_style);
            return TerminalImageRenderOutcome::Fallback(reason);
        }

        let outcome = render(&self.terminal_images, self.area, self.target.buffer_mut());
        if let TerminalImageRenderOutcome::Fallback(reason) = outcome {
            self.render_terminal_image_fallback(reason, alt, fallback_style);
        }

        outcome
    }

    /// Writes deterministic fallback text for a terminal-image render failure.
    fn render_terminal_image_fallback(
        &mut self,
        reason: TerminalImageFallback,
        alt: Option<&str>,
        fallback_style: Style,
    ) {
        render_terminal_image_fallback(
            reason,
            alt,
            fallback_style,
            self.area,
            self.target.buffer_mut(),
        );
    }

    /// Writes fallback text into the visible slice of a clipped image area.
    ///
    /// # Arguments
    ///
    /// * `reason` — Protocol failure that selected fallback rendering.
    /// * `alt` — Optional fallback text.
    /// * `fallback_style` — Style applied to fallback cells.
    /// * `full_size` — Full image size before clipping.
    /// * `source_x` — First source column retained in the visible segment.
    /// * `source_y` — First source row retained in the visible segment.
    fn render_terminal_image_fallback_clipped(
        &mut self,
        reason: TerminalImageFallback,
        alt: Option<&str>,
        fallback_style: Style,
        full_size: Size,
        source_x: u16,
        source_y: u16,
    ) {
        if full_size.width == 0
            || full_size.height == 0
            || source_x >= full_size.width
            || source_y >= full_size.height
        {
            return;
        }

        let full_area = Rect::new(0, 0, full_size.width, full_size.height);
        let mut buffer = Buffer::empty(full_area);
        render_terminal_image_fallback(reason, alt, fallback_style, full_area, &mut buffer);

        let area = self.area;
        let width = area.width.min(full_size.width.saturating_sub(source_x));
        let height = area.height.min(full_size.height.saturating_sub(source_y));
        let target = self.target.buffer_mut();

        for y in 0..height {
            for x in 0..width {
                let source =
                    buffer[(source_x.saturating_add(x), source_y.saturating_add(y))].clone();
                let destination = (area.x.saturating_add(x), area.y.saturating_add(y));
                if let Some(cell) = target.cell_mut(destination) {
                    *cell = source;
                }
            }
        }
    }
}
