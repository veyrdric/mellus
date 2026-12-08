use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder as _, px,
};

use super::MellusApp;
use crate::kernel::KernelStatus;
use crate::notebook::CellKind;
use crate::theme::THEME;

impl MellusApp {
    pub(super) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (dot_color, kernel_label) = match &self.kernel_status {
            KernelStatus::Idle => (
                THEME.success,
                self.kernel_name
                    .clone()
                    .unwrap_or_else(|| "Python".to_string()),
            ),
            KernelStatus::Busy => (THEME.accent, "Running…".to_string()),
            KernelStatus::Starting => (THEME.warning, "Starting kernel…".to_string()),
            KernelStatus::Disconnected => (THEME.text_dim, "No kernel".to_string()),
            KernelStatus::Error(_) => (THEME.error, "No ipykernel".to_string()),
        };

        let filename = self.notebook.display_name();

        div()
            .w_full()
            .h(px(46.))
            .px(px(20.))
            .flex()
            .items_center()
            .justify_between()
            .bg(THEME.surface)
            .border_b_1()
            .border_color(THEME.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(THEME.accent_secondary)
                            .child("MELLUS"),
                    )
                    .child(div().text_xs().text_color(THEME.text_dim).child("/"))
                    .child(div().text_sm().text_color(THEME.text).child(filename))
                    .when_some(self.status_message.clone(), |el, msg| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(THEME.text_muted)
                                .pl(px(8.))
                                .child(msg),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(px(8.))
                            .bg(THEME.cell_bg)
                            .border_1()
                            .border_color(THEME.border)
                            .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(dot_color))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(THEME.text_muted)
                                    .child(kernel_label),
                            ),
                    )
                    .child(toolbar_btn(
                        "btn-add-code",
                        "+ Code",
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.add_cell(CellKind::Code, window, cx);
                        }),
                    ))
                    .child(toolbar_btn(
                        "btn-add-md",
                        "+ Markdown",
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.add_cell(CellKind::Markdown, window, cx);
                        }),
                    ))
                    .child(toolbar_btn(
                        "btn-run-all",
                        "▶ Run All",
                        true,
                        cx.listener(|this, _, _, cx| {
                            this.run_all(cx);
                        }),
                    ))
                    .child(toolbar_btn(
                        "btn-save",
                        "Save",
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.save_notebook(cx);
                        }),
                    )),
            )
    }
}

fn toolbar_btn(
    id: &'static str,
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(11.))
        .py(px(5.))
        .rounded(px(8.))
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .cursor_pointer()
        .bg(if primary {
            THEME.accent
        } else {
            THEME.surface_elevated
        })
        .text_color(if primary { THEME.bg } else { THEME.text })
        .border_1()
        .border_color(if primary { THEME.accent } else { THEME.border })
        .hover(|s| {
            s.bg(if primary {
                THEME.accent_secondary
            } else {
                THEME.border
            })
        })
        .on_click(on_click)
        .child(label)
}
