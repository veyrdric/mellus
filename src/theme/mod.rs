mod amber;
mod custom;
mod paper;
mod slate;
mod washi;

pub use custom::{NamedTheme, load_custom_themes};

use gpui::{Hsla, Rgba};

pub const fn hex(r: u8, g: u8, b: u8) -> Rgba {
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

/// Color tokens used across Mellus surfaces, cells, outputs, and chrome.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct Palette {
    pub is_dark: bool,
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface_elevated: Rgba,
    pub cell_bg: Rgba,
    pub output_bg: Rgba,
    pub border: Rgba,
    pub border_active: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub text_dim: Rgba,
    pub accent: Rgba,
    pub accent_secondary: Rgba,
    pub accent_tertiary: Rgba,
    pub success: Rgba,
    pub error: Rgba,
    pub error_bg: Rgba,
    pub warning: Rgba,
}

pub fn default_palette() -> Palette {
    amber::MELLUS_AMBER
}

pub fn builtin_themes() -> Vec<NamedTheme> {
    vec![
        NamedTheme {
            name: "Amber".into(),
            palette: amber::MELLUS_AMBER,
        },
        NamedTheme {
            name: "Paper".into(),
            palette: paper::MELLUS_PAPER,
        },
        NamedTheme {
            name: "Washi".into(),
            palette: washi::MELLUS_WASHI,
        },
        NamedTheme {
            name: "Slate".into(),
            palette: slate::MELLUS_SLATE,
        },
    ]
}

pub fn all_themes() -> Vec<NamedTheme> {
    let mut themes = builtin_themes();
    themes.extend(load_custom_themes());
    themes
}

pub fn apply_palette(p: Palette, cx: &mut gpui::App) {
    let mode = if p.is_dark {
        gpui_component::ThemeMode::Dark
    } else {
        gpui_component::ThemeMode::Light
    };

    // Switch gpui-component mode first so syntax highlighting, scrollbars,
    // carets, and selection colors pick the right light/dark base.
    gpui_component::Theme::change(mode, None, cx);

    let theme = gpui_component::Theme::global_mut(cx);
    theme.mode = mode;
    theme.background = Hsla::from(p.bg);
    theme.foreground = Hsla::from(p.text);
    theme.secondary = Hsla::from(p.cell_bg);
    theme.secondary_foreground = Hsla::from(p.text);
    theme.muted = Hsla::from(p.surface_elevated);
    theme.muted_foreground = Hsla::from(p.text_muted);
    theme.border = Hsla::from(p.border);
    theme.input = Hsla::from(p.border);
    theme.ring = Hsla::from(p.accent);
    theme.primary = Hsla::from(p.accent);
    theme.primary_foreground = Hsla::from(if p.is_dark { p.bg } else { p.cell_bg });
    theme.accent = Hsla::from(p.surface_elevated);
    theme.accent_foreground = Hsla::from(p.accent_secondary);
    theme.danger = Hsla::from(p.error);
    theme.danger_foreground = Hsla::from(if p.is_dark { p.bg } else { p.cell_bg });
    theme.success = Hsla::from(p.success);
    theme.success_foreground = Hsla::from(if p.is_dark { p.bg } else { p.cell_bg });
    theme.font_family = "Geist".into();
    theme.mono_font_family = "Geist Mono".into();

    // Align code editor surface, gutter, line numbers, and active line with the active palette.
    let mut hl = (*theme.highlight_theme).clone();
    hl.style.editor_background = Some(Hsla::from(p.cell_bg));
    hl.style.editor_gutter_background = Some(Hsla::from(p.cell_bg));
    hl.style.editor_active_line = Some(Hsla::from(p.surface_elevated));
    hl.style.editor_foreground = Some(Hsla::from(p.text));
    hl.style.editor_line_number = Some(Hsla::from(p.text_dim));
    hl.style.editor_active_line_number = Some(Hsla::from(p.text));
    theme.highlight_theme = std::sync::Arc::new(hl);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_themes_include_light_and_dark() {
        let themes = builtin_themes();
        assert_eq!(themes.len(), 4);
        assert!(themes.iter().any(|t| t.palette.is_dark));
        assert!(themes.iter().any(|t| !t.palette.is_dark));
    }
}
