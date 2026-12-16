use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::MellusApp;
use crate::theme::NamedTheme;

impl MellusApp {
    pub(super) fn render_settings_screen(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.palette();
        let active_idx = self.active_theme;

        let theme_cards: Vec<_> = self
            .themes
            .iter()
            .enumerate()
            .map(|(idx, theme)| {
                render_theme_card(idx, theme, idx == active_idx, p, cx).into_any_element()
            })
            .collect();

        div()
            .id("settings-screen")
            .size_full()
            .bg(p.bg)
            .flex()
            .flex_col()
            .child(self.render_subview_header("Themes & Settings", false, p, cx))
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .w_full()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .px(px(28.))
                    .py(px(28.))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(540.))
                            .mx_auto()
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(p.text_muted)
                                            .child("COLOR THEME"),
                                    )
                                    .child(
                                        div()
                                            .id("btn-reload-themes")
                                            .px(px(8.))
                                            .py(px(3.))
                                            .rounded(px(6.))
                                            .text_xs()
                                            .cursor_pointer()
                                            .text_color(p.accent)
                                            .hover(move |s| s.bg(p.surface_elevated))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.reload_themes(cx);
                                            }))
                                            .child("↻ Reload custom themes"),
                                    ),
                            )
                            .child(div().flex().flex_col().gap(px(8.)).children(theme_cards))
                            .child(
                                div()
                                    .pt(px(12.))
                                    .border_t_1()
                                    .border_color(p.border)
                                    .text_xs()
                                    .text_color(p.text_dim)
                                    .child("Custom JSON themes: ~/.config/mellus/themes/*.json"),
                            ),
                    ),
            )
    }
}

fn render_theme_card(
    idx: usize,
    theme: &NamedTheme,
    selected: bool,
    p: crate::theme::Palette,
    cx: &mut Context<MellusApp>,
) -> impl IntoElement + use<> {
    let tp = theme.palette;
    let mode_tag = if tp.is_dark { "Dark" } else { "Light" };

    div()
        .id(SharedString::from(format!("theme-card-{idx}")))
        .w_full()
        .px(px(14.))
        .py(px(11.))
        .rounded(px(8.))
        .cursor_pointer()
        .bg(if selected {
            p.surface_elevated
        } else {
            p.cell_bg
        })
        .border_1()
        .border_color(if selected { p.border_active } else { p.border })
        .hover(move |s| s.bg(p.surface_elevated))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.select_theme(idx, cx);
        }))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(p.text)
                        .child(theme.name.clone()),
                )
                .child(div().text_xs().text_color(p.text_dim).child(mode_tag)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(swatch(tp.bg, p.border))
                .child(swatch(tp.cell_bg, p.border))
                .child(swatch(tp.accent, p.border))
                .child(swatch(tp.accent_secondary, p.border)),
        )
}

fn swatch(color: gpui::Rgba, border: gpui::Rgba) -> impl IntoElement {
    div()
        .w(px(12.))
        .h(px(12.))
        .rounded_full()
        .bg(color)
        .border_1()
        .border_color(border)
}
