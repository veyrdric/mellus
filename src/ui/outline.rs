use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::MellusApp;
use super::markdown::all_headings;
use crate::notebook::CellKind;

impl MellusApp {
    pub(super) fn render_outline_panel(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let p = self.palette();

        let entries: Vec<(usize, u8, String)> = self
            .cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.kind == CellKind::Markdown)
            .flat_map(|(idx, c)| {
                let src = c.editor.read(cx).value();
                all_headings(&src)
                    .into_iter()
                    .map(move |(level, title)| (idx, level, title))
            })
            .collect();

        if entries.is_empty() {
            return None;
        }

        let items: Vec<_> = entries
            .into_iter()
            .enumerate()
            .map(|(item_idx, (cell_idx, level, title))| {
                let is_selected = self.selected_cell == Some(cell_idx);
                let indent = px(((level.saturating_sub(1)).min(3) as f32) * 12.0);
                div()
                    .id(SharedString::from(format!("outline-{item_idx}")))
                    .w_full()
                    .pl(indent + px(12.))
                    .pr(px(8.))
                    .py(px(4.))
                    .border_l_2()
                    .border_color(if is_selected { p.accent } else { p.border })
                    .cursor_pointer()
                    .text_xs()
                    .font_weight(if level == 1 {
                        gpui::FontWeight::MEDIUM
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if is_selected { p.text } else { p.text_dim })
                    .hover(move |s| s.text_color(p.text).border_color(p.border_active))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.jump_to_cell(cell_idx, cx);
                    }))
                    .overflow_hidden()
                    .child(title)
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .id("outline-panel")
                .w(px(210.))
                .h_full()
                .overflow_y_scroll()
                .pl(px(20.))
                .pr(px(8.))
                .py(px(28.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .pl(px(12.))
                        .pb(px(8.))
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(p.text_dim)
                        .child("ON THIS PAGE"),
                )
                .children(items)
                .into_any_element(),
        )
    }
}
