//! Saved terminal colors used when rasterizing text.

/// Foreground and indexed palette entries reported by Ghostty.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct TerminalPalette {
    /// Default terminal text color.
    pub(crate) foreground: Option<[u8; 3]>,
    /// Terminal palette colors, indexed by ANSI color number.
    indexed: [Option<[u8; 3]>; 256],
}

impl TerminalPalette {
    /// Parses the foreground and indexed colors from Ghostty configuration.
    ///
    /// # Arguments
    ///
    /// * `config` — Effective saved configuration reported by Ghostty.
    ///
    /// # Returns
    ///
    /// A palette with absent entries left available for the standard fallback.
    pub(crate) fn parse(config: &str) -> Self {
        let mut palette = Self {
            foreground: None,
            indexed: [None; 256],
        };
        for (key, value) in config.lines().filter_map(|line| line.split_once('=')) {
            match key.trim() {
                "foreground" => palette.foreground = hex_rgb(value),
                "palette" => {
                    if let Some((index, color)) = value.split_once('=')
                        && let Ok(index) = index.trim().parse::<u8>()
                        && let Some(color) = hex_rgb(color)
                    {
                        palette.indexed[usize::from(index)] = Some(color);
                    }
                }
                _ => {}
            }
        }
        palette
    }

    /// Returns the configured RGB value for a terminal palette index.
    pub(crate) fn indexed(&self, index: u8) -> Option<[u8; 3]> {
        self.indexed[usize::from(index)]
    }
}

/// Decodes a six-digit RGB color with an optional leading hash.
fn hex_rgb(value: &str) -> Option<[u8; 3]> {
    let value = value.trim().trim_start_matches('#');
    if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let rgb = u32::from_str_radix(value, 16).ok()?;
    let [_, red, green, blue] = rgb.to_be_bytes();
    Some([red, green, blue])
}
