use std::time::Duration;

use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::input::Editor;

use super::markdown::{render_markdown, render_markdown_heading_only};
use super::output::render_output;
use super::{CellViewState, MellusApp};
use crate::notebook::CellKind;
use crate::theme::Palette;

#[derive(Debug, Clone, Copy)]
pub(super) struct CellRenderMeta {
    pub has_heading: bool,
    pub hidden_count: usize,
}

impl MellusApp {
    pub(super) fn render_cell(
        &self,
        idx: usize,
        cell: &CellViewState,
        meta: CellRenderMeta,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.palette();
        let is_selected = self.selected_cell == Some(idx);

        if cell.kind == CellKind::Markdown && !cell.editing {
            return self
                .render_markdown_document_cell(idx, cell, is_selected, meta, p, cx)
                .into_any_element();
        }

        let border_col = if cell.running {
            p.accent_secondary
        } else if is_selected {
            p.border_active
        } else {
            p.border
        };

        div()
            .id(SharedString::from(format!("cell-{}", cell.id)))
            .w_full()
            .rounded(px(12.))
            .bg(p.cell_bg)
            .border_1()
            .border_color(border_col)
            .overflow_hidden()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected_cell = Some(idx);
                cx.notify();
            }))
            .child(self.render_cell_header(idx, cell, p, cx))
            .child(self.render_editor_body(cell, cx))
            .when(!cell.outputs.is_empty(), |el| {
                el.child(self.render_cell_outputs(idx, cell, p, cx))
            })
            .into_any_element()
    }

    fn render_markdown_document_cell(
        &self,
        idx: usize,
        cell: &CellViewState,
        is_selected: bool,
        meta: CellRenderMeta,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let source = cell.editor.read(cx).value().to_string();
        let collapsed = cell.section_collapsed;
        let hidden_label = if meta.hidden_count == 1 {
            "▸ 1 cell hidden".to_string()
        } else {
            format!("▸ {} cells hidden", meta.hidden_count)
        };

        div()
            .id(SharedString::from(format!("cell-{}", cell.id)))
            .w_full()
            .pl(px(4.))
            .pr(px(4.))
            .py(px(4.))
            .border_l_2()
            .border_color(if is_selected { p.border_active } else { p.bg })
            .flex()
            .flex_row()
            .items_start()
            .gap(px(8.))
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.selected_cell = Some(idx);
                    if event.click_count() >= 2 {
                        this.set_markdown_editing(idx, true, window, cx);
                    } else {
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .w(px(24.))
                    .pt(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(meta.has_heading, |el| {
                        el.child(cell_action_btn(
                            format!("collapse-{}", cell.id),
                            if collapsed { "▸" } else { "▾" },
                            if collapsed { p.accent } else { p.text_muted },
                            p,
                            cx.listener(move |this, _, _, cx| {
                                this.toggle_section_collapse(idx, cx);
                            }),
                        ))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().cursor_pointer().child(if collapsed {
                        render_markdown_heading_only(&source, p).into_any_element()
                    } else {
                        render_markdown(&source, p).into_any_element()
                    }))
                    .when(collapsed && meta.hidden_count > 0, |el| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("expand-sec-{}", cell.id)))
                                .self_start()
                                .px(px(10.))
                                .py(px(3.))
                                .rounded(px(6.))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border)
                                .text_xs()
                                .cursor_pointer()
                                .text_color(p.accent)
                                .hover(move |s| s.border_color(p.border_active))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_section_collapse(idx, cx);
                                }))
                                .child(hidden_label),
                        )
                    }),
            )
            .child(self.render_markdown_side_actions(idx, cell, is_selected, p, cx))
    }

    fn render_markdown_side_actions(
        &self,
        idx: usize,
        cell: &CellViewState,
        is_selected: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .pt(px(6.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.))
            .opacity(if is_selected { 0.9 } else { 0.35 })
            .hover(|s| s.opacity(1.0))
            .child(cell_action_btn(
                format!("edit-{}", cell.id),
                "✎",
                p.accent_secondary,
                p,
                cx.listener(move |this, _, window, cx| {
                    this.set_markdown_editing(idx, true, window, cx);
                }),
            ))
            .child(cell_action_btn(
                format!("up-{}", cell.id),
                "↑",
                p.text_dim,
                p,
                cx.listener(move |this, _, _, cx| {
                    this.move_cell(idx, -1, cx);
                }),
            ))
            .child(cell_action_btn(
                format!("down-{}", cell.id),
                "↓",
                p.text_dim,
                p,
                cx.listener(move |this, _, _, cx| {
                    this.move_cell(idx, 1, cx);
                }),
            ))
            .child(cell_action_btn(
                format!("del-{}", cell.id),
                "×",
                p.text_dim,
                p,
                cx.listener(move |this, _, _, cx| {
                    this.delete_cell(idx, cx);
                }),
            ))
    }

    fn render_cell_header(
        &self,
        idx: usize,
        cell: &CellViewState,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let badge_text = match cell.kind {
            CellKind::Markdown => "MD".to_string(),
            CellKind::Code => {
                if cell.running {
                    "[•]".to_string()
                } else if let Some(n) = cell.execution_count {
                    format!("[{n}]")
                } else {
                    "[ ]".to_string()
                }
            }
        };
        let duration_label = cell.last_duration.map(format_duration);

        div()
            .w_full()
            .h(px(34.))
            .px(px(12.))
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
                    .gap(px(8.))
                    .child(
                        div()
                            .text_xs()
                            .font_family(crate::theme::mono_font())
                            .text_color(if cell.kind == CellKind::Code {
                                p.accent
                            } else {
                                p.accent_secondary
                            })
                            .child(badge_text),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_dim)
                            .child(match cell.kind {
                                CellKind::Code => "Python",
                                CellKind::Markdown => "Markdown",
                            }),
                    )
                    .when_some(duration_label, |el, label| {
                        el.child(div().text_xs().text_color(p.success).child(label))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .when(cell.kind == CellKind::Code, |el| {
                        el.child(cell_action_btn(
                            format!("run-{}", cell.id),
                            "▶ Run",
                            p.accent,
                            p,
                            cx.listener(move |this, _, _, cx| {
                                this.selected_cell = Some(idx);
                                this.run_cell(idx, cx);
                            }),
                        ))
                    })
                    .when(cell.kind == CellKind::Markdown, |el| {
                        el.child(cell_action_btn(
                            format!("done-{}", cell.id),
                            "✓ Done",
                            p.success,
                            p,
                            cx.listener(move |this, _, window, cx| {
                                this.set_markdown_editing(idx, false, window, cx);
                            }),
                        ))
                    })
                    .child(cell_action_btn(
                        format!("up-{}", cell.id),
                        "↑",
                        p.text_muted,
                        p,
                        cx.listener(move |this, _, _, cx| {
                            this.move_cell(idx, -1, cx);
                        }),
                    ))
                    .child(cell_action_btn(
                        format!("down-{}", cell.id),
                        "↓",
                        p.text_muted,
                        p,
                        cx.listener(move |this, _, _, cx| {
                            this.move_cell(idx, 1, cx);
                        }),
                    ))
                    .child(cell_action_btn(
                        format!("del-{}", cell.id),
                        "×",
                        p.error,
                        p,
                        cx.listener(move |this, _, _, cx| {
                            this.delete_cell(idx, cx);
                        }),
                    )),
            )
    }

    fn render_editor_body(
        &self,
        cell: &CellViewState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let line_count = cell.editor.read(cx).value().lines().count().max(1);
        let editor_height = px((line_count as f32 * 18.0 + 12.0).max(36.0));

        div().w_full().p(px(8.)).child(
            Editor::new(&cell.editor)
                .h(editor_height)
                .appearance(false)
                .bordered(false),
        )
    }

    fn render_cell_outputs(
        &self,
        idx: usize,
        cell: &CellViewState,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let collapsed = cell.outputs_collapsed;
        let toggle_label = if collapsed {
            format!("▸ Output ({} hidden)", cell.outputs.len())
        } else {
            "▾ Output".to_string()
        };

        div()
            .w_full()
            .bg(p.output_bg)
            .border_t_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .px(px(12.))
                    .py(px(5.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id(SharedString::from(format!("out-toggle-{}", cell.id)))
                            .text_xs()
                            .cursor_pointer()
                            .text_color(p.text_dim)
                            .hover(move |s| s.text_color(p.text))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_cell_outputs(idx, cx);
                            }))
                            .child(toggle_label),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("out-clear-{}", cell.id)))
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .text_xs()
                            .cursor_pointer()
                            .text_color(p.text_dim)
                            .hover(move |s| s.bg(p.surface_elevated).text_color(p.text))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.clear_cell_outputs(idx, cx);
                            }))
                            .child("Clear"),
                    ),
            )
            .when(!collapsed, |el| {
                el.child(
                    div()
                        .w_full()
                        .px(px(14.))
                        .pb(px(12.))
                        .pt(px(2.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(cell.outputs.iter().map(|out| render_output(out, p))),
                )
            })
    }
}

fn format_duration(d: Duration) -> String {
    if d.as_secs_f64() < 1.0 {
        format!("✓ {}ms", d.as_millis())
    } else {
        format!("✓ {:.2}s", d.as_secs_f64())
    }
}

fn cell_action_btn(
    id: String,
    label: &'static str,
    color: gpui::Rgba,
    p: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .px(px(7.))
        .py(px(3.))
        .rounded(px(6.))
        .text_xs()
        .cursor_pointer()
        .text_color(color)
        .hover(move |s| s.bg(p.surface_elevated))
        .on_click(on_click)
        .child(label)
}
