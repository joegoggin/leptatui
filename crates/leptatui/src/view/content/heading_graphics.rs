//! Shapes Markdown heading text and caches terminal-sized raster images.

use std::{cell::RefCell, collections::VecDeque, sync::Arc};

use cosmic_text::{
    Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Stretch, SwashCache, Weight, fontdb,
};
use image::{DynamicImage, Pixel, Rgba, RgbaImage};
use ratatui::{
    layout::Size,
    style::{Color as TerminalColor, Modifier, Style},
    text::Text,
};

use crate::terminal_image::TerminalPalette;

/// Maximum number of recent heading rasters retained per rendering thread.
const CACHE_CAPACITY: usize = 16;

/// Content, styling, and terminal metrics that determine a heading raster.
#[derive(PartialEq)]
struct RasterKey {
    text: Text<'static>,
    style: Style,
    level: u16,
    columns: u16,
    cell: (u16, u16),
    font: Option<Arc<crate::terminal_image::TerminalFont>>,
    palette: Option<Arc<TerminalPalette>>,
}

/// Image data and the terminal cell rectangle it occupies.
pub(super) struct HeadingRaster {
    pub(super) ink_top: u32,
    pub(super) ink_right: u32,
    pub(super) ink_bottom: u32,
    pub(super) image: Arc<DynamicImage>,
    pub(super) size: Size,
}

type RasterCache = VecDeque<(RasterKey, Option<Arc<HeadingRaster>>)>;

thread_local! {
    static FONTS: RefCell<(FontSystem, SwashCache)> =
        RefCell::new((FontSystem::new(), SwashCache::new()));
    static RASTERS: RefCell<RasterCache> = const { RefCell::new(VecDeque::new()) };
}

/// Looks up or generates an image for the given heading layout.
pub(super) fn raster(
    text: &Text<'static>,
    style: Style,
    level: u16,
    columns: u16,
    cell: (u16, u16),
    font: Option<&Arc<crate::terminal_image::TerminalFont>>,
    palette: Option<&Arc<TerminalPalette>>,
) -> Option<Arc<HeadingRaster>> {
    let key = RasterKey {
        text: text.clone(),
        style,
        level,
        columns,
        cell,
        font: font.cloned(),
        palette: palette.cloned(),
    };
    RASTERS.with_borrow_mut(|cache| {
        if let Some(index) = cache.iter().position(|(cached, _)| cached == &key) {
            let entry = cache.remove(index)?;
            let result = entry.1.clone();
            cache.push_back(entry);
            return result;
        }
        let result = FONTS.with_borrow_mut(|(fonts, glyphs)| render(&key, fonts, glyphs));
        if cache.len() == CACHE_CAPACITY {
            cache.pop_front();
        }
        cache.push_back((key, result.clone()));
        result
    })
}

/// Returns the heading's font size relative to the terminal's normal font.
fn scale(level: u16) -> f32 {
    [2.4, 2.0, 1.7, 1.45, 1.25, 1.1][usize::from(level - 1)]
}

/// Shapes the heading at its requested width and paints its glyphs into RGBA pixels.
fn render(
    key: &RasterKey,
    fonts: &mut FontSystem,
    glyphs: &mut SwashCache,
) -> Option<Arc<HeadingRaster>> {
    let (cell_width, cell_height) = key.cell;
    let width = u32::from(key.columns) * u32::from(cell_width);
    if width == 0 || cell_height == 0 || width > 4096 {
        return None;
    }

    let font_size = f32::from(cell_height) * scale(key.level) * 0.8;
    let line_height = (font_size * 1.25).ceil();
    let mut buffer = Buffer::new(fonts, Metrics::new(font_size, line_height));
    buffer.set_size(fonts, Some(width as f32), None);

    let style = key.style.patch(key.text.style);
    let faces = [
        Modifier::empty(),
        Modifier::BOLD,
        Modifier::ITALIC,
        Modifier::BOLD | Modifier::ITALIC,
    ]
    .map(|modifiers| {
        key.font
            .as_ref()
            .and_then(|font| resolve_face(fonts.db(), font, modifiers))
    });
    let palette = key.palette.as_deref();
    let attrs = |style| attrs(style, &faces, palette);
    let spans = key.text.lines.iter().enumerate().flat_map(|(index, line)| {
        let style = style.patch(line.style);
        (index > 0)
            .then_some(("\n", attrs(style)))
            .into_iter()
            .chain(
                line.spans
                    .iter()
                    .map(move |span| (span.content.as_ref(), attrs(style.patch(span.style)))),
            )
    });
    buffer.set_rich_text(fonts, spans, &attrs(style), Shaping::Advanced, None);
    let mut runs = 0u32;
    let mut has_glyphs = false;
    for run in buffer.layout_runs() {
        runs += 1;
        has_glyphs |= !run.glyphs.is_empty();
        if run.glyphs.iter().any(|glyph| glyph.glyph_id == 0) {
            return None;
        }
    }
    if !has_glyphs {
        return None;
    }
    let rows = ((runs as f32 * line_height).ceil() as u32).div_ceil(u32::from(cell_height));
    let height = rows.checked_mul(u32::from(cell_height))?;
    if width.checked_mul(height)? > 2_000_000 {
        return None;
    }

    let background = style
        .bg
        .filter(|color| *color != TerminalColor::Reset)
        .map_or(Rgba([0, 0, 0, 0]), |color| {
            let [r, g, b] = rgb(color, palette);
            Rgba([r, g, b, 255])
        });
    let mut image = RgbaImage::from_pixel(width, height, background);
    let mut ink_top = height;
    let mut ink_bottom = 0;
    let mut ink_right = if background[3] == 0 { 0 } else { width };
    buffer.draw(
        fonts,
        glyphs,
        Color::rgb(224, 224, 224),
        |x, y, _, _, color| {
            if color.a() > 0 && x >= 0 && y >= 0 && (x as u32) < width && (y as u32) < height {
                ink_top = ink_top.min(y as u32);
                ink_bottom = ink_bottom.max(y as u32 + 1);
                ink_right = ink_right.max(x as u32 + 1);
                image.get_pixel_mut(x as u32, y as u32).blend(&Rgba([
                    color.r(),
                    color.g(),
                    color.b(),
                    color.a(),
                ]));
            }
        },
    );
    // Keep the shaped baselines and remove only whole rows below the final glyph.
    let rows = ink_bottom.div_ceil(u32::from(cell_height)).max(1);
    let visible_height = rows * u32::from(cell_height);
    if visible_height < height {
        image = image::imageops::crop_imm(&image, 0, 0, width, visible_height).to_image();
    }
    Some(Arc::new(HeadingRaster {
        ink_top: ink_top.min(ink_bottom),
        ink_right,
        ink_bottom,
        image: Arc::new(DynamicImage::ImageRgba8(image)),
        size: Size::new(key.columns, u16::try_from(rows).ok()?),
    }))
}

/// A configured family and the concrete shaping attributes of its installed face.
type InstalledFace = (String, Weight, cosmic_text::Style, Stretch);

/// Resolves the closest installed face in the first available configured family.
///
/// # Arguments
///
/// * `database` — System font database.
/// * `font` — Configured terminal font families.
/// * `modifiers` — Requested heading emphasis.
///
/// # Returns
///
/// An optional face with the actual weight, slant, and stretch used for shaping.
fn resolve_face(
    database: &fontdb::Database,
    font: &crate::terminal_image::TerminalFont,
    modifiers: Modifier,
) -> Option<InstalledFace> {
    let bold = modifiers.contains(Modifier::BOLD);
    let italic = modifiers.contains(Modifier::ITALIC);
    let (weight, style) = emphasis(bold, italic);
    font.candidates(bold, italic).find_map(|name| {
        let (family, _) = database
            .faces()
            .flat_map(|face| &face.families)
            .find(|(family, _)| family.eq_ignore_ascii_case(name))?;
        let id = database.query(&fontdb::Query {
            families: &[Family::Name(family)],
            weight,
            stretch: Stretch::Normal,
            style,
        })?;
        let face = database.face(id)?;
        Some((family.clone(), face.weight, face.style, face.stretch))
    })
}

/// Converts requested emphasis into a nominal weight and slant.
fn emphasis(bold: bool, italic: bool) -> (Weight, cosmic_text::Style) {
    (
        if bold { Weight::BOLD } else { Weight::NORMAL },
        if italic {
            cosmic_text::Style::Italic
        } else {
            cosmic_text::Style::Normal
        },
    )
}

/// Maps heading spans to shaping attributes, preferring the resolved terminal face.
fn attrs<'a>(
    style: Style,
    faces: &'a [Option<InstalledFace>; 4],
    palette: Option<&TerminalPalette>,
) -> Attrs<'a> {
    let [r, g, b] = rgb(style.fg.unwrap_or(TerminalColor::Reset), palette);
    let bold = style.add_modifier.contains(Modifier::BOLD);
    let italic = style.add_modifier.contains(Modifier::ITALIC);
    let index = usize::from(bold) + 2 * usize::from(italic);
    let attrs = Attrs::new().color(Color::rgb(r, g, b));
    if let Some((family, weight, slant, stretch)) = &faces[index] {
        return attrs
            .family(Family::Name(family))
            .weight(*weight)
            .style(*slant)
            .stretch(*stretch);
    }
    let (weight, slant) = emphasis(bold, italic);
    attrs.family(Family::SansSerif).weight(weight).style(slant)
}

/// Resolves saved terminal colors with standard xterm RGB as a fallback.
fn rgb(color: TerminalColor, palette: Option<&TerminalPalette>) -> [u8; 3] {
    use TerminalColor::*;
    const ANSI: [[u8; 3]; 16] = [
        [0, 0, 0],
        [128, 0, 0],
        [0, 128, 0],
        [128, 128, 0],
        [0, 0, 128],
        [128, 0, 128],
        [0, 128, 128],
        [192, 192, 192],
        [128, 128, 128],
        [255, 0, 0],
        [0, 255, 0],
        [255, 255, 0],
        [0, 0, 255],
        [255, 0, 255],
        [0, 255, 255],
        [255, 255, 255],
    ];
    let index = match color {
        Rgb(r, g, b) => return [r, g, b],
        Reset => {
            return palette
                .and_then(|palette| palette.foreground)
                .unwrap_or([224, 224, 224]);
        }
        Black => 0,
        Red => 1,
        Green => 2,
        Yellow => 3,
        Blue => 4,
        Magenta => 5,
        Cyan => 6,
        Gray => 7,
        DarkGray => 8,
        LightRed => 9,
        LightGreen => 10,
        LightYellow => 11,
        LightBlue => 12,
        LightMagenta => 13,
        LightCyan => 14,
        White => 15,
        Indexed(index) => index,
    };
    if let Some(rgb) = palette.and_then(|palette| palette.indexed(index)) {
        return rgb;
    }
    match index {
        0..=15 => ANSI[usize::from(index)],
        16..=231 => {
            let index = index - 16;
            let levels = [0, 95, 135, 175, 215, 255];
            [index / 36, index / 6 % 6, index % 6].map(|component| levels[usize::from(component)])
        }
        _ => [8 + (index - 232) * 10; 3],
    }
}

/// Verifies the rendered glyphs change size and wrap at narrow widths.
///
/// # Example Under Test
///
/// ```text
/// "Markdown heading", H1 through H6, 10×20 pixel cells
/// ```
///
/// # Assertions
///
/// - The configured scales decrease from H1 through H6.
/// - With system fonts, the pixel ink height decreases at each level.
/// - Narrowing the first-level heading increases its layout height.
/// - The wrapped heading has glyphs in its final terminal row.
#[test]
fn heading_rasters_have_distinct_glyph_sizes_and_wrap() {
    let text = Text::raw("Markdown heading");
    let style = Style::default();
    assert!((1..6).all(|level| scale(level) > scale(level + 1)));
    if !FONTS.with_borrow(|(fonts, _)| fonts.db().faces().next().is_some()) {
        // Fontless test hosts exercise the semantic fallback instead.
        return;
    }
    let largest = raster(&text, style, 1, 60, (10, 20), None, None)
        .expect("system fonts should render the sample heading");
    let ink_height = |raster: &HeadingRaster| {
        let pixels = raster.image.as_rgba8().unwrap();
        pixels
            .rows()
            .filter(|row| row.clone().any(|pixel| pixel[3] > 0))
            .count()
    };
    let mut previous = ink_height(&largest);
    for level in 2..=6 {
        let heading = raster(&text, style, level, 60, (10, 20), None, None).unwrap();
        let height = ink_height(&heading);
        assert!(
            height > 0 && height < previous,
            "H{level}: {height} vs {previous}"
        );
        previous = height;
    }
    let narrow = raster(&text, style, 1, 14, (10, 20), None, None).unwrap();
    assert!(narrow.size.height > largest.size.height);
    assert!(
        narrow
            .image
            .as_rgba8()
            .unwrap()
            .rows()
            .rev()
            .take(20)
            .any(|row| row.clone().any(|pixel| pixel[3] > 0))
    );
}

/// Verifies that the configured terminal family affects the rendered pixels.
///
/// # Example Under Test
///
/// ```text
/// The same heading rendered with two installed font families
/// ```
///
/// # Assertions
///
/// - Different font families produce different raster images.
/// - An unavailable family produces the default sans-serif raster.
#[test]
fn heading_rasters_follow_the_terminal_family() {
    let families = FONTS.with_borrow(|(fonts, _)| {
        ["Menlo", "Helvetica", "DejaVu Sans Mono", "DejaVu Serif"]
            .into_iter()
            .filter(|name| {
                fonts
                    .db()
                    .faces()
                    .any(|face| face.families.iter().any(|(family, _)| family == name))
            })
            .take(2)
            .collect::<Vec<_>>()
    });
    let text = Text::raw("Markdown heading");
    let style = Style::default();
    let render = |name: &str| {
        let font = Arc::new(crate::terminal_image::TerminalFont::parse(&format!(
            "font-family = {name}",
        )));
        raster(&text, style, 1, 60, (10, 20), Some(&font), None)
    };
    if let [first, second] = families.as_slice() {
        assert!(render(first).unwrap().image != render(second).unwrap().image);
    }
    if let Some(default) = raster(&text, style, 1, 60, (10, 20), None, None) {
        assert!(render("Leptatui Missing Test Family").unwrap().image == default.image);
    }
}

/// Verifies that headings keep the configured family when only its regular face exists.
///
/// # Example Under Test
///
/// ```text
/// Bold and italic headings with a terminal family that has only its regular face
/// ```
///
/// # Assertions
///
/// - The rasterizer uses the regular face for every heading style.
/// - The shaped glyphs use the configured family.
#[test]
fn heading_shaping_keeps_regular_face_when_variants_are_missing() {
    let mut fonts = FontSystem::new();
    let Some(family) = ["CaskaydiaCove Nerd Font", "Menlo", "DejaVu Sans Mono"]
        .into_iter()
        .find(|family| {
            fonts.db().faces().any(|face| {
                face.weight == Weight::NORMAL
                    && face.style == cosmic_text::Style::Normal
                    && face.families.iter().any(|(name, _)| name == family)
            })
        })
    else {
        return;
    };
    let variants: Vec<_> = fonts
        .db()
        .faces()
        .filter(|face| face.weight != Weight::NORMAL || face.style != cosmic_text::Style::Normal)
        .filter(|face| face.families.iter().any(|(name, _)| name == family))
        .map(|face| face.id)
        .collect();
    for id in variants {
        fonts.db_mut().remove_face(id);
    }
    let font = crate::terminal_image::TerminalFont::parse(&format!("font-family = {family}"));
    let mut buffer = Buffer::new(&mut fonts, Metrics::new(24.0, 30.0));
    for modifiers in [
        Modifier::empty(),
        Modifier::BOLD,
        Modifier::ITALIC,
        Modifier::BOLD | Modifier::ITALIC,
    ] {
        let face = resolve_face(fonts.db(), &font, modifiers).unwrap();
        assert_eq!(
            (face.1, face.2),
            (Weight::NORMAL, cosmic_text::Style::Normal)
        );
        let faces = std::array::from_fn(|_| Some(face.clone()));
        let style = Style::default().add_modifier(modifiers);
        buffer.set_text(
            &mut fonts,
            "Heading",
            &attrs(style, &faces, None),
            Shaping::Advanced,
        );
        let glyphs: Vec<_> = buffer.layout_runs().flat_map(|run| run.glyphs).collect();
        assert!(!glyphs.is_empty());
        assert!(
            glyphs.into_iter().all(|glyph| {
                fonts
                    .db()
                    .face(glyph.font_id)
                    .unwrap()
                    .families
                    .iter()
                    .any(|(name, _)| name == family)
            }),
            "shaping should retain {family} for {modifiers:?}"
        );
    }
}

/// Verifies that named and indexed heading colors follow the saved terminal palette.
///
/// # Example Under Test
///
/// ```text
/// foreground = #426644
/// palette = 15=#678c61
/// ```
///
/// # Assertions
///
/// - White and indexed color 15 resolve to the same configured green.
/// - Reset uses the configured foreground.
/// - Explicit RGB and absent palette entries retain their existing colors.
/// - With system fonts available, heading pixels use the configured green.
#[test]
fn heading_graphics_use_the_configured_terminal_palette() {
    let palette = Arc::new(TerminalPalette::parse(
        "foreground = #426644\npalette = 15=#678c61\n",
    ));
    let green = [0x67, 0x8c, 0x61];
    assert_eq!(rgb(TerminalColor::White, Some(&palette)), green);
    assert_eq!(rgb(TerminalColor::Indexed(15), Some(&palette)), green);
    assert_eq!(
        rgb(TerminalColor::Reset, Some(&palette)),
        [0x42, 0x66, 0x44]
    );
    assert_eq!(rgb(TerminalColor::Rgb(1, 2, 3), Some(&palette)), [1, 2, 3]);
    assert_eq!(rgb(TerminalColor::LightCyan, Some(&palette)), [0, 255, 255]);
    let style = Style::default().fg(TerminalColor::White);
    if let Some(heading) = raster(
        &Text::raw("Heading"),
        style,
        1,
        30,
        (10, 20),
        None,
        Some(&palette),
    ) {
        let pixels = heading.image.as_rgba8().unwrap();
        assert!(
            pixels
                .pixels()
                .any(|pixel| pixel[3] > 0 && pixel.0[..3] == green)
        );
    }
}
