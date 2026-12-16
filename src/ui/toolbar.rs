use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};

use super::{AppScreen, MellusApp};
use crate::kernel::KernelStatus;
use crate::theme::Palette;

impl MellusApp {
    pub(super) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette();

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
            .child(self.render_toolbar_brand(p, cx))
            .child(self.render_toolbar_right(p, cx))
    }

    fn render_toolbar_brand(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let filename = self.notebook.display_name();
        let dirty = self.is_dirty(cx);

        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .id("btn-go-home")
                    .px(px(7.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_sm()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(p.accent)
                    .hover(move |s| s.bg(p.surface_elevated))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.navigate_to(AppScreen::Home, cx);
                    }))
                    .child("MELLUS"),
            )
            .child(div().text_xs().text_color(p.text_dim).child("/"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(div().text_sm().text_color(p.text).child(filename))
                    .when(dirty, |el| {
                        el.child(div().text_sm().text_color(p.accent).child("•"))
                    }),
            )
            .when_some(self.status_message.clone(), |el, msg| {
                let is_err = msg.starts_with("No kernel")
                    || msg.starts_with("Save error")
                    || msg.starts_with("Open error");
                el.child(
                    div()
                        .text_xs()
                        .text_color(if is_err { p.error } else { p.text_muted })
                        .pl(px(8.))
                        .child(msg),
                )
            })
    }

    fn render_toolbar_right(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_busy = self.kernel_status == KernelStatus::Busy;

        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(is_busy, |el| {
                el.child(danger_btn(
                    "btn-interrupt",
                    "■ Stop",
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.interrupt_kernel(cx);
                    }),
                ))
            })
            .when(!is_busy, |el| {
                el.child(toolbar_btn(
                    "btn-run-all",
                    "▶ Run All",
                    true,
                    p,
                    cx.listener(|this, _, _, cx| {
                        this.run_all(cx);
                    }),
                ))
            })
            .child(toolbar_btn(
                "btn-restart",
                "↻",
                false,
                p,
                cx.listener(|this, _, _, cx| {
                    this.restart_kernel(cx);
                }),
            ))
            .child(toolbar_divider(p))
            .child(toolbar_btn(
                "btn-save",
                "Save",
                false,
                p,
                cx.listener(|this, _, _, cx| {
                    this.save_notebook(cx);
                }),
            ))
            .child(toolbar_btn(
                "btn-save-as",
                "Save As",
                false,
                p,
                cx.listener(|this, _, _, cx| {
                    this.save_notebook_as_dialog(cx);
                }),
            ))
            .child(toolbar_divider(p))
            .child(self.render_kernel_status_pill(p, cx))
    }

    fn render_kernel_status_pill(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (dot_color, kernel_label) = match &self.kernel_status {
            KernelStatus::Idle => (
                p.success,
                self.kernel_name
                    .clone()
                    .unwrap_or_else(|| "Python".to_string()),
            ),
            KernelStatus::Busy => (p.accent, "Running…".to_string()),
            KernelStatus::Starting => (p.warning, "Starting…".to_string()),
            KernelStatus::Disconnected => (p.text_dim, "No kernel".to_string()),
            KernelStatus::Error(_) => (p.error, "Select Env".to_string()),
        };

        div()
            .id("btn-kernel-pill")
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(10.))
            .py(px(5.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(p.cell_bg)
            .border_1()
            .border_color(p.border)
            .hover(move |s| s.bg(p.surface_elevated).border_color(p.border_active))
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_environments_screen(cx);
            }))
            .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(dot_color))
            .child(div().text_xs().text_color(p.text_muted).child(kernel_label))
    }
}

fn toolbar_divider(p: Palette) -> impl IntoElement {
    div().w(px(1.)).h(px(18.)).bg(p.border)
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

fn danger_btn(
    id: &'static str,
    label: impl Into<SharedString>,
    p: Palette,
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
        .bg(p.surface_elevated)
        .text_color(p.error)
        .border_1()
        .border_color(p.error)
        .hover(move |s| s.bg(p.error).text_color(p.bg))
        .on_click(on_click)
        .child(label.into())
}
