//! Discovers font preferences from a local Ghostty configuration.

use std::{env, path::PathBuf, process::Command};

/// Ordered font families for regular, bold, italic, and bold italic text.
#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct TerminalFont {
    families: [Vec<String>; 4],
}

/// Reads Ghostty's saved terminal configuration once at graphics startup.
pub(super) fn ghostty_config() -> Option<String> {
    if env::var_os("SSH_CONNECTION").is_some() {
        return None;
    }
    let bin_dir = env::var_os("GHOSTTY_BIN_DIR");
    let direct = env::var("TERM_PROGRAM").is_ok_and(|name| name.eq_ignore_ascii_case("ghostty"))
        || env::var("TERM").is_ok_and(|name| name == "xterm-ghostty");
    if bin_dir.is_none() && !direct && env::var_os("GHOSTTY_RESOURCES_DIR").is_none() {
        return None;
    }
    let executable = bin_dir
        .map(PathBuf::from)
        .filter(|directory| directory.is_absolute())
        .map_or_else(
            || PathBuf::from("ghostty"),
            |directory| directory.join("ghostty"),
        );
    let output = Command::new(executable).arg("+show-config").output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

impl TerminalFont {
    /// Reads font families in the order reported by Ghostty.
    pub(crate) fn parse(config: &str) -> Self {
        let mut font = Self::default();
        for (key, value) in config.lines().filter_map(|line| line.split_once('=')) {
            let index = match key.trim() {
                "font-family" => 0,
                "font-family-bold" => 1,
                "font-family-italic" => 2,
                "font-family-bold-italic" => 3,
                _ => continue,
            };
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .unwrap_or(value);
            if value.is_empty() {
                font.families[index].clear();
            } else {
                font.families[index].push(value.to_owned());
            }
        }
        font
    }

    /// Returns configured families for the requested style, then regular alternatives.
    pub(crate) fn candidates(&self, bold: bool, italic: bool) -> impl Iterator<Item = &str> {
        let index = usize::from(bold) + 2 * usize::from(italic);
        let regular = if index == 0 {
            &[][..]
        } else {
            self.families[0].as_slice()
        };
        self.families[index]
            .iter()
            .chain(regular)
            .map(String::as_str)
    }
}

/// Verifies that discovery output preserves style overrides and regular fallbacks.
///
/// # Example Under Test
///
/// ```text
/// font-family = "Regular Face"
/// font-family = Backup Face
/// font-family-bold = Bold Face
/// ```
///
/// # Assertions
///
/// - Bold prefers its own family.
/// - Italic uses the ordered regular families.
/// - Empty configuration provides no candidates.
#[test]
fn ghostty_config_uses_style_specific_families() {
    let font = TerminalFont::parse(concat!(
        "font-family = \"Regular Face\"\nfont-family = Backup Face\n",
        "font-family-bold = Bold Face\n",
    ));
    assert_eq!(
        font.candidates(true, false).collect::<Vec<_>>(),
        ["Bold Face", "Regular Face", "Backup Face"]
    );
    assert_eq!(
        font.candidates(false, true).collect::<Vec<_>>(),
        ["Regular Face", "Backup Face"]
    );
    assert_eq!(
        TerminalFont::parse("").candidates(false, false).next(),
        None
    );
}
