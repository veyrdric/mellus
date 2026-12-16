use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};

use crate::theme::Palette;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    Heading { level: u8, text: String },
    Paragraph(String),
    BulletItem(String),
    OrderedItem { number: String, text: String },
    Blockquote(String),
    CodeBlock { lang: String, code: String },
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum InlineSpan {
    Plain(String),
    Bold(String),
    Code(String),
}

pub fn all_headings(input: &str) -> Vec<(u8, String)> {
    let mut headings = Vec::new();
    let mut in_code_fence = false;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if !in_code_fence && let Some((level, text)) = parse_heading(trimmed) {
            headings.push((level, text.to_string()));
        }
    }
    headings
}

pub fn section_heading(input: &str) -> Option<(u8, String)> {
    all_headings(input)
        .into_iter()
        .min_by_key(|(level, _)| *level)
}

pub fn render_markdown_heading_only(source: &str, p: Palette) -> impl IntoElement {
    let block = section_heading(source)
        .map(|(level, text)| MdBlock::Heading { level, text })
        .unwrap_or_else(|| MdBlock::Paragraph("Collapsed section".to_string()));
    div().w_full().py(px(4.)).child(render_block(block, p))
}

/// Given `(heading_level, section_collapsed)` for each cell, returns:
/// - `hidden[i]`: whether cell `i` is hidden under a collapsed ancestor heading
/// - `hidden_counts[i]`: how many cells are currently hidden under cell `i`
pub fn compute_hidden_cells(cells: &[(Option<u8>, bool)]) -> (Vec<bool>, Vec<usize>) {
    let mut hidden = vec![false; cells.len()];
    let mut counts = vec![0usize; cells.len()];
    let mut active_collapse: Option<(usize, u8)> = None;

    for (idx, &(heading_level, collapsed)) in cells.iter().enumerate() {
        if let Some((owner_idx, owner_level)) = active_collapse {
            let ends_section = heading_level.is_some_and(|lvl| lvl <= owner_level);
            if ends_section {
                active_collapse = None;
            } else {
                hidden[idx] = true;
                counts[owner_idx] += 1;
                continue;
            }
        }

        if let Some(level) = heading_level
            && collapsed
        {
            active_collapse = Some((idx, level));
        }
    }

    (hidden, counts)
}

pub fn parse_markdown(input: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim().to_string();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(MdBlock::CodeBlock {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        if is_rule(trimmed) {
            blocks.push(MdBlock::Rule);
            i += 1;
            continue;
        }

        if let Some((level, text)) = parse_heading(trimmed) {
            blocks.push(MdBlock::Heading {
                level,
                text: text.to_string(),
            });
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("> ") {
            blocks.push(MdBlock::Blockquote(rest.trim().to_string()));
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            blocks.push(MdBlock::BulletItem(rest.trim().to_string()));
            i += 1;
            continue;
        }

        if let Some((number, rest)) = parse_ordered_item(trimmed) {
            blocks.push(MdBlock::OrderedItem {
                number: number.to_string(),
                text: rest.to_string(),
            });
            i += 1;
            continue;
        }

        let mut para = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let next = lines[i].trim();
            if next.is_empty()
                || next.starts_with('#')
                || next.starts_with("```")
                || next.starts_with("> ")
                || next.starts_with("- ")
                || next.starts_with("* ")
                || is_rule(next)
                || parse_ordered_item(next).is_some()
            {
                break;
            }
            para.push(next);
            i += 1;
        }
        blocks.push(MdBlock::Paragraph(para.join(" ")));
    }

    blocks
}

pub fn render_markdown(source: &str, p: Palette) -> impl IntoElement {
    let blocks = parse_markdown(source);
    if blocks.is_empty() {
        return div()
            .px(px(14.))
            .py(px(12.))
            .text_xs()
            .text_color(p.text_dim)
            .child("Empty Markdown cell — double-click to edit.");
    }

    let elements: Vec<AnyElement> = blocks
        .into_iter()
        .map(|block| render_block(block, p))
        .collect();

    div()
        .w_full()
        .py(px(6.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .children(elements)
}

fn render_block(block: MdBlock, p: Palette) -> AnyElement {
    match block {
        MdBlock::Heading { level, text } => {
            let el = div()
                .w_full()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(p.text);
            let styled = match level {
                1 => el.text_2xl().pb(px(6.)).border_b_1().border_color(p.border),
                2 => el.text_xl().pt(px(6.)),
                _ => el.text_lg().pt(px(4.)),
            };
            styled.child(text).into_any_element()
        }
        MdBlock::Paragraph(text) => render_inline_line(&text, p).into_any_element(),
        MdBlock::BulletItem(text) => div()
            .flex()
            .items_start()
            .gap(px(8.))
            .pl(px(8.))
            .child(div().text_sm().text_color(p.accent).child("•"))
            .child(div().flex_1().child(render_inline_line(&text, p)))
            .into_any_element(),
        MdBlock::OrderedItem { number, text } => div()
            .flex()
            .items_start()
            .gap(px(8.))
            .pl(px(8.))
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(p.accent)
                    .child(format!("{number}.")),
            )
            .child(div().flex_1().child(render_inline_line(&text, p)))
            .into_any_element(),
        MdBlock::Blockquote(text) => div()
            .w_full()
            .pl(px(12.))
            .py(px(4.))
            .border_l_2()
            .border_color(p.accent_secondary)
            .text_sm()
            .text_color(p.text_muted)
            .child(text)
            .into_any_element(),
        MdBlock::CodeBlock { lang, code } => div()
            .w_full()
            .p(px(10.))
            .rounded(px(8.))
            .bg(p.output_bg)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(
                (!lang.is_empty()).then(|| div().text_xs().text_color(p.text_dim).child(lang)),
            )
            .child(
                div()
                    .font_family(crate::theme::mono_font())
                    .text_xs()
                    .text_color(p.text)
                    .child(code),
            )
            .into_any_element(),
        MdBlock::Rule => div()
            .w_full()
            .h(px(1.))
            .my(px(4.))
            .bg(p.border)
            .into_any_element(),
    }
}

fn render_inline_line(text: &str, p: Palette) -> impl IntoElement {
    let spans = parse_inline(text);
    if spans.len() == 1
        && let InlineSpan::Plain(plain) = &spans[0]
    {
        return div().text_sm().text_color(p.text).child(plain.clone());
    }

    let nodes: Vec<AnyElement> = spans
        .into_iter()
        .map(|span| match span {
            InlineSpan::Plain(t) => div()
                .text_sm()
                .text_color(p.text)
                .child(t)
                .into_any_element(),
            InlineSpan::Bold(t) => div()
                .text_sm()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(p.text)
                .child(t)
                .into_any_element(),
            InlineSpan::Code(t) => div()
                .px(px(5.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(p.surface_elevated)
                .font_family(crate::theme::mono_font())
                .text_xs()
                .text_color(p.accent)
                .child(t)
                .into_any_element(),
        })
        .collect();

    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(2.))
        .children(nodes)
}

fn parse_inline(input: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '`'
            && let Some(end) = chars[i + 1..].iter().position(|&c| c == '`')
        {
            if !buf.is_empty() {
                spans.push(InlineSpan::Plain(std::mem::take(&mut buf)));
            }
            let code: String = chars[i + 1..i + 1 + end].iter().collect();
            spans.push(InlineSpan::Code(code));
            i += end + 2;
            continue;
        }

        if i + 1 < chars.len()
            && chars[i] == '*'
            && chars[i + 1] == '*'
            && let Some(end) = find_double_star(&chars[i + 2..])
        {
            if !buf.is_empty() {
                spans.push(InlineSpan::Plain(std::mem::take(&mut buf)));
            }
            let bold: String = chars[i + 2..i + 2 + end].iter().collect();
            spans.push(InlineSpan::Bold(bold));
            i += end + 4;
            continue;
        }

        buf.push(chars[i]);
        i += 1;
    }

    if !buf.is_empty() {
        spans.push(InlineSpan::Plain(buf));
    }
    spans
}

fn find_double_star(slice: &[char]) -> Option<usize> {
    (0..slice.len().saturating_sub(1)).find(|&i| slice[i] == '*' && slice[i + 1] == '*')
}

fn parse_heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = line[hashes..].strip_prefix(' ')?;
        Some((hashes as u8, rest.trim()))
    } else {
        None
    }
}

fn parse_ordered_item(line: &str) -> Option<(&str, &str)> {
    let dot = line.find(". ")?;
    let num = &line[..dot];
    if !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) {
        Some((num, line[dot + 2..].trim()))
    } else {
        None
    }
}

fn is_rule(line: &str) -> bool {
    line.len() >= 3
        && (line.bytes().all(|b| b == b'-')
            || line.bytes().all(|b| b == b'*')
            || line.bytes().all(|b| b == b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_lists_and_code_blocks() {
        let md = "# Title\n\nHello **world** with `code`.\n\n- First\n- Second\n\n```python\nx = 1\n```\n---";
        let blocks = parse_markdown(md);
        assert_eq!(
            blocks,
            vec![
                MdBlock::Heading {
                    level: 1,
                    text: "Title".into()
                },
                MdBlock::Paragraph("Hello **world** with `code`.".into()),
                MdBlock::BulletItem("First".into()),
                MdBlock::BulletItem("Second".into()),
                MdBlock::CodeBlock {
                    lang: "python".into(),
                    code: "x = 1".into()
                },
                MdBlock::Rule,
            ]
        );
    }

    #[test]
    fn compute_hidden_cells_collapses_until_same_or_higher_heading() {
        let cells = vec![
            (Some(2), true),  // 0: ## Sec 1 (collapsed)
            (None, false),    // 1: code -> hidden
            (Some(3), false), // 2: ### Sub -> hidden
            (None, false),    // 3: code -> hidden
            (Some(2), false), // 4: ## Sec 2 -> visible
            (None, false),    // 5: code -> visible
        ];
        let (hidden, counts) = compute_hidden_cells(&cells);
        assert_eq!(hidden, vec![false, true, true, true, false, false]);
        assert_eq!(counts[0], 3);
        assert_eq!(counts[4], 0);
    }

    #[test]
    fn parses_inline_bold_and_code() {
        let spans = parse_inline("Use `numpy` for **fast** arrays");
        assert_eq!(
            spans,
            vec![
                InlineSpan::Plain("Use ".into()),
                InlineSpan::Code("numpy".into()),
                InlineSpan::Plain(" for ".into()),
                InlineSpan::Bold("fast".into()),
                InlineSpan::Plain(" arrays".into()),
            ]
        );
    }
}
