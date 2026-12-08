use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};

use super::MellusApp;
use crate::kernel::KernelStatus;
use crate::notebook::CellKind;
use crate::theme::Palette;

impl MellusApp {
    pub(super) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette();

        let (dot_color, kernel_label) = match &self.kernel_status {
            KernelStatus::Idle => (
                p.success,
                self.kernel_name
                    .clone()
                    .unwrap_or_else(|| "Python".to_string()),
            ),
            KernelStatus::Busy => (p.accent, "Running…".to_string()),
            KernelStatus::Starting => (p.warning, "Starting kernel…".to_string()),
            KernelStatus::Disconnected => (p.text_dim, "No kernel".to_string()),
            KernelStatus::Error(_) => (p.error, "No ipykernel".to_string()),
        };

        let filename = self.notebook.display_name();

        div()
            .w_full()
            .h(px(46.))
            .px(px(20.))
            .flex()
            .items_center()
            .justify_between()
            .bg(p.surface)
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(p.accent)
                            .child("MELLUS"),
                    )
                    .child(div().text_xs().text_color(p.text_dim).child("/"))
                    .child(div().text_sm().text_color(p.text).child(filename))
                    .when_some(self.status_message.clone(), |el, msg| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(p.text_muted)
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
                    .child(toolbar_btn(
                        "btn-add-code",
                        "+ Code",
                        false,
                        p,
                        cx.listener(|this, _, window, cx| {
                            this.add_cell(CellKind::Code, window, cx);
                        }),
                    ))
                    .child(toolbar_btn(
                        "btn-add-md",
                        "+ Text",
                        false,
                        p,
                        cx.listener(|this, _, window, cx| {
                            this.add_cell(CellKind::Markdown, window, cx);
                        }),
                    ))
                    .child(toolbar_btn(
                        "btn-run-all",
                        "▶ Run All",
                        true,
                        p,
                        cx.listener(|this, _, _, cx| {
                            this.run_all(cx);
                        }),
                    ))
                    .child(toolbar_btn(
                        "btn-save",
                        "Save",
                        false,
                        p,
                        cx.listener(|this, _, _, cx| {
                            this.save_notebook(cx);
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(px(8.))
                            .bg(p.cell_bg)
                            .border_1()
                            .border_color(p.border)
                            .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(dot_color))
                            .child(div().text_xs().text_color(p.text_muted).child(kernel_label)),
                    )
                    .child(
                        div()
                            .id("btn-settings")
                            .px(px(9.))
                            .py(px(5.))
                            .rounded(px(8.))
                            .text_xs()
                            .cursor_pointer()
                            .bg(if self.settings_open {
                                p.surface_elevated
                            } else {
                                p.cell_bg
                            })
                            .text_color(if self.settings_open {
                                p.accent
                            } else {
                                p.text_muted
                            })
                            .border_1()
                            .border_color(if self.settings_open {
                                p.border_active
                            } else {
                                p.border
                            })
                            .hover(move |s| s.bg(p.surface_elevated).text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings_open = !this.settings_open;
                                cx.notify();
                            }))
                            .child("⚙"),
                    ),
            )
    }
}

fn toolbar_btn(
    id: &'static str,
    label: impl Into<SharedString>,
    primary: bool,
    p: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let primary_fg = if p.is_dark { p.bg } else { p.cell_bg };
    div()
        .id(id)
        .px(px(11.))
        .py(px(5.))
        .rounded(px(8.))
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .cursor_pointer()
        .bg(if primary {
            p.accent
        } else {
            p.surface_elevated
        })
        .text_color(if primary { primary_fg } else { p.text })
        .border_1()
        .border_color(if primary { p.accent } else { p.border })
        .hover(move |s| {
            s.bg(if primary {
                p.accent_secondary
            } else {
                p.border
            })
        })
        .on_click(on_click)
        .child(label.into())
}
