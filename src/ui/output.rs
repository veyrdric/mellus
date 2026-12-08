use std::sync::Arc;

use gpui::{
    AnyElement, Image, ImageFormat, IntoElement, ParentElement, Styled, div, img,
    prelude::FluentBuilder as _, px,
};

use crate::notebook::{CellOutput, strip_ansi};
use crate::theme::THEME;

pub(super) fn render_output(output: &CellOutput) -> AnyElement {
    match output {
        CellOutput::Stream { is_stderr, text } => div()
            .w_full()
            .font_family("Geist Mono")
            .text_xs()
            .text_color(if *is_stderr {
                THEME.warning
            } else {
                THEME.text
            })
            .child(text.clone())
            .into_any_element(),
        CellOutput::PlainText(text) => div()
            .w_full()
            .font_family("Geist Mono")
            .text_xs()
            .text_color(THEME.accent_tertiary)
            .child(text.clone())
            .into_any_element(),
        CellOutput::PngImage { bytes, .. } => {
            let image = Arc::new(Image::from_bytes(ImageFormat::Png, bytes.clone()));
            div()
                .w_full()
                .py(px(4.))
                .child(img(image).max_w(px(760.)).rounded(px(6.)))
                .into_any_element()
        }
        CellOutput::Error {
            ename,
            evalue,
            traceback,
        } => {
            let clean_tb = traceback
                .iter()
                .map(|line| strip_ansi(line))
                .collect::<Vec<_>>()
                .join("\n");
            div()
                .w_full()
                .p(px(10.))
                .rounded(px(8.))
                .bg(THEME.error_bg)
                .border_1()
                .border_color(THEME.error)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .font_family("Geist Mono")
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(THEME.error)
                        .child(format!("{ename}: {evalue}")),
                )
                .when(!clean_tb.is_empty(), |el| {
                    el.child(
                        div()
                            .font_family("Geist Mono")
                            .text_xs()
                            .text_color(THEME.text_muted)
                            .child(clean_tb),
                    )
                })
                .into_any_element()
        }
    }
}
