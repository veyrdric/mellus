use std::path::Path;

use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};

use super::{AppScreen, MellusApp};
use crate::theme::Palette;

const MELLUS_BITMAP: &[&str] = &[
    "....................##....##....................",
    "....................##....##....................",
    ".###.###...#####....##....##...##...##...#####..",
    "##.###.##.##...##...##....##...##...##..##......",
    "##..#..##.#######...##....##...##...##...#####..",
    "##..#..##.##........##....##...##...##.......##.",
    "##..#..##..#####...####..####...#####....#####..",
];

impl MellusApp {
    pub(super) fn render_home_screen(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette();

        div()
            .id("home-screen")
            .size_full()
            .overflow_y_scroll()
            .bg(p.bg)
            .px(px(24.))
            .py(px(48.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(520.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(28.))
                    .child(render_wordmark(p))
                    .child(self.render_home_actions(p, cx))
                    .child(self.render_recent_section(p, cx)),
            )
    }

    fn render_home_actions(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let env_hint = self
            .kernel_name
            .clone()
            .unwrap_or_else(|| "No kernel".to_string());
        let theme_hint = self
            .themes
            .get(self.active_theme)
            .map(|t| t.name.clone())
            .unwrap_or_default();
        let current_name = self.notebook.display_name();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .when(self.has_opened_notebook, |el| {
                el.child(home_action_row(
                    "home-resume",
                    "→",
                    format!("Resume {current_name}"),
                    "active",
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.navigate_to(AppScreen::Notebook, cx);
                    }),
                ))
            })
            .child(home_action_row(
                "home-new",
                "+",
                "New Notebook",
                "blank .ipynb",
                !self.has_opened_notebook,
                p,
                cx.listener(|this, _, window, cx| {
                    this.new_notebook(window, cx);
                }),
            ))
            .child(home_action_row(
                "home-open",
                "↗",
                "Open Notebook…",
                "browse files",
                false,
                p,
                cx.listener(|this, _, window, cx| {
                    this.open_notebook_dialog(window, cx);
                }),
            ))
            .child(home_action_row(
                "home-envs",
                "◆",
                "Environments & Packages",
                env_hint,
                false,
                p,
                cx.listener(|this, _, _, cx| {
                    this.open_environments_screen(cx);
                }),
            ))
            .child(home_action_row(
                "home-settings",
                "⚙",
                "Themes & Settings",
                theme_hint,
                false,
                p,
                cx.listener(|this, _, _, cx| {
                    this.open_settings_screen(cx);
                }),
            ))
    }

    fn render_recent_section(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let rows: Vec<_> = self
            .recent_notebooks
            .iter()
            .enumerate()
            .map(|(idx, path)| render_recent_row(idx, path, p, cx).into_any_element())
            .collect();

        div()
            .w_full()
            .pt(px(8.))
            .border_t_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(p.text_dim)
                    .pb(px(4.))
                    .child("RECENT NOTEBOOKS"),
            )
            .when(rows.is_empty(), |el| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(p.text_dim)
                        .child("Notebooks you open or save will appear here."),
                )
            })
            .children(rows)
    }
}

fn render_wordmark(p: Palette) -> impl IntoElement {
    let rows: Vec<_> = MELLUS_BITMAP
        .iter()
        .map(|row| {
            let cells: Vec<_> = row
                .bytes()
                .map(|b| {
                    let cell = div().w(px(7.)).h(px(7.));
                    if b == b'#' {
                        cell.rounded(px(1.5)).bg(p.accent)
                    } else {
                        cell
                    }
                })
                .collect();
            div().flex().flex_row().gap(px(1.5)).children(cells)
        })
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(14.))
        .child(div().flex().flex_col().gap(px(1.5)).children(rows))
        .child(div().w_full().h(px(1.)).bg(p.border))
        .child(
            div()
                .text_xs()
                .text_color(p.text_dim)
                .child("Native Jupyter notebook client"),
        )
}

fn home_action_row(
    id: &'static str,
    icon: &'static str,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    highlight: bool,
    p: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .px(px(14.))
        .py(px(10.))
        .rounded(px(8.))
        .cursor_pointer()
        .bg(if highlight { p.surface } else { p.cell_bg })
        .border_1()
        .border_color(if highlight { p.border_active } else { p.border })
        .hover(move |s| s.bg(p.surface_elevated).border_color(p.border_active))
        .on_click(on_click)
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().w(px(16.)).text_sm().text_color(p.accent).child(icon))
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(p.text)
                        .child(title.into()),
                ),
        )
        .child(div().text_xs().text_color(p.text_dim).child(hint.into()))
}

fn render_recent_row(
    idx: usize,
    path: &Path,
    p: Palette,
    cx: &mut Context<MellusApp>,
) -> impl IntoElement + use<> {
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("notebook.ipynb")
        .to_string();
    let parent = path
        .parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    let path_for_open = path.to_path_buf();

    div()
        .id(SharedString::from(format!("recent-{idx}")))
        .w_full()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |s| s.bg(p.surface))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_notebook_path(path_for_open.clone(), window, cx);
        }))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(div().text_xs().text_color(p.text).child(filename))
        .child(
            div()
                .text_xs()
                .text_color(p.text_dim)
                .overflow_hidden()
                .child(parent),
        )
}
