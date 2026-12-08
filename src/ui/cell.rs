use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::input::Editor;

use super::output::render_output;
use super::{CellViewState, MellusApp};
use crate::notebook::CellKind;
use crate::theme::Palette;

impl MellusApp {
    pub(super) fn render_cell(
        &self,
        idx: usize,
        cell: &CellViewState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.palette();
        let is_selected = self.selected_cell == Some(idx);
        let border_col = if cell.running {
            p.accent_secondary
        } else if is_selected {
            p.border_active
        } else {
            p.border
        };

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

        let line_count = cell.editor.read(cx).value().lines().count().max(1);
        let editor_height = px(((line_count + 1) as f32 * 22.0).clamp(56.0, 420.0));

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
            .child(
                // Cell header bar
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
                                    .font_family("Geist Mono")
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
                            ),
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
                    ),
            )
            .child(
                // Code / Markdown editor body
                div().w_full().p(px(8.)).child(
                    Editor::new(&cell.editor)
                        .h(editor_height)
                        .appearance(false)
                        .bordered(false),
                ),
            )
            .when(!cell.outputs.is_empty(), |el| {
                el.child(
                    div()
                        .w_full()
                        .px(px(14.))
                        .py(px(10.))
                        .bg(p.output_bg)
                        .border_t_1()
                        .border_color(p.border)
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(cell.outputs.iter().map(|out| render_output(out, p))),
                )
            })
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
