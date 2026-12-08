use std::path::PathBuf;

use gpui::Rgba;
use serde::Deserialize;

use super::Palette;

#[derive(Debug, Clone)]
pub struct NamedTheme {
    pub name: String,
    pub palette: Palette,
}

#[derive(Debug, Deserialize)]
struct ThemeFile {
    name: String,
    is_dark: bool,
    bg: String,
    surface: String,
    surface_elevated: String,
    cell_bg: String,
    output_bg: String,
    border: String,
    border_active: String,
    text: String,
    text_muted: String,
    text_dim: String,
    accent: String,
    accent_secondary: String,
    accent_tertiary: String,
    success: String,
    error: String,
    error_bg: String,
    warning: String,
}

pub fn themes_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config/mellus/themes"))
}

/// Load any valid `*.json` themes from `~/.config/mellus/themes/`.
pub fn load_custom_themes() -> Vec<NamedTheme> {
    let Some(dir) = themes_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut loaded = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(content) = std::fs::read_to_string(&path)
            && let Ok(parsed) = serde_json::from_str::<ThemeFile>(&content)
            && let Some(palette) = parsed.to_palette()
        {
            loaded.push(NamedTheme {
                name: parsed.name,
                palette,
            });
        }
    }
    loaded.sort_by_key(|a| a.name.to_lowercase());
    loaded
}

impl ThemeFile {
    fn to_palette(&self) -> Option<Palette> {
        Some(Palette {
            is_dark: self.is_dark,
            bg: parse_hex(&self.bg)?,
            surface: parse_hex(&self.surface)?,
            surface_elevated: parse_hex(&self.surface_elevated)?,
            cell_bg: parse_hex(&self.cell_bg)?,
            output_bg: parse_hex(&self.output_bg)?,
            border: parse_hex(&self.border)?,
            border_active: parse_hex(&self.border_active)?,
            text: parse_hex(&self.text)?,
            text_muted: parse_hex(&self.text_muted)?,
            text_dim: parse_hex(&self.text_dim)?,
            accent: parse_hex(&self.accent)?,
            accent_secondary: parse_hex(&self.accent_secondary)?,
            accent_tertiary: parse_hex(&self.accent_tertiary)?,
            success: parse_hex(&self.success)?,
            error: parse_hex(&self.error)?,
            error_bg: parse_hex(&self.error_bg)?,
            warning: parse_hex(&self.warning)?,
        })
    }
}

pub fn parse_hex(s: &str) -> Option<Rgba> {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_six_digit_hex_colors() {
        let c = parse_hex("#E8A855").expect("valid hex");
        assert!((c.r - (0xE8 as f32 / 255.0)).abs() < 1e-5);
        assert!((c.g - (0xA8 as f32 / 255.0)).abs() < 1e-5);
        assert!((c.b - (0x55 as f32 / 255.0)).abs() < 1e-5);
        assert!(parse_hex("#123").is_none());
    }
}
