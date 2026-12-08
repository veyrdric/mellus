mod amber;

pub use amber::MELLUS_AMBER as THEME;

use gpui::{Hsla, Rgba, rgb};

/// Color tokens used across Mellus surfaces, cells, outputs, and chrome.
#[allow(dead_code)]
pub struct Palette {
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

pub fn apply_default_theme(cx: &mut gpui::App) {
    // Switch gpui-component to Dark mode first so syntax highlighting, scrollbars,
    // carets, and selection colors initialize with dark defaults instead of light.
    gpui_component::Theme::change(gpui_component::ThemeMode::Dark, None, cx);

    let theme = gpui_component::Theme::global_mut(cx);
    theme.mode = gpui_component::ThemeMode::Dark;
    theme.background = Hsla::from(rgb(0x0E1014));
    theme.foreground = Hsla::from(rgb(0xECEFF4));
    theme.secondary = Hsla::from(rgb(0x151820));
    theme.secondary_foreground = Hsla::from(rgb(0xECEFF4));
    theme.muted = Hsla::from(rgb(0x1C2029));
    theme.muted_foreground = Hsla::from(rgb(0x949EAE));
    theme.border = Hsla::from(rgb(0x252B36));
    theme.input = Hsla::from(rgb(0x252B36));
    theme.ring = Hsla::from(rgb(0xE8A855));
    theme.primary = Hsla::from(rgb(0xE8A855));
    theme.primary_foreground = Hsla::from(rgb(0x0E1014));
    theme.accent = Hsla::from(rgb(0x1C2029));
    theme.accent_foreground = Hsla::from(rgb(0x5EC2A6));
    theme.danger = Hsla::from(rgb(0xF06A7E));
    theme.danger_foreground = Hsla::from(rgb(0x0E1014));
    theme.success = Hsla::from(rgb(0x5EC2A6));
    theme.success_foreground = Hsla::from(rgb(0x0E1014));
    theme.font_family = "Geist".into();
    theme.mono_font_family = "Geist Mono".into();

    // Align code editor surface, gutter, line numbers, and active line with Mellus Amber.
    let mut hl = (*theme.highlight_theme).clone();
    hl.style.editor_background = Some(Hsla::from(rgb(0x151820)));
    hl.style.editor_gutter_background = Some(Hsla::from(rgb(0x151820)));
    hl.style.editor_active_line = Some(Hsla::from(rgb(0x1C2029)));
    hl.style.editor_foreground = Some(Hsla::from(rgb(0xECEFF4)));
    hl.style.editor_line_number = Some(Hsla::from(rgb(0x5E6776)));
    hl.style.editor_active_line_number = Some(Hsla::from(rgb(0xECEFF4)));
    theme.highlight_theme = std::sync::Arc::new(hl);
}
