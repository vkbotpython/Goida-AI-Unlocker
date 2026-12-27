use std::ops::Range;

use gpui::{FontStyle, FontWeight, HighlightStyle, Hsla, StyledText};

use super::theme::hex_color;

#[derive(Clone, Default)]
struct ActiveStyle {
    color: Option<Hsla>,
    bold: bool,
    italic: bool,
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn parse_tag_style(tag: &str) -> (Option<Hsla>, bool) {
    let mut color = None;
    let mut bold = false;
    if let Some(style_pos) = tag.find("style=") {
        let rest = &tag[style_pos + 6..];
        let quote = rest.chars().next();
        let style = match quote {
            Some(q @ ('\'' | '"')) => rest[1..].split(q).next().unwrap_or(""),
            _ => rest.split('>').next().unwrap_or(""),
        };
        for part in style.split(';') {
            let part = part.trim();
            if let Some(value) = part.strip_prefix("color:") {
                color = Some(hex_color(value.trim()));
            } else if part.replace(' ', "") == "font-weight:bold" {
                bold = true;
            }
        }
    }
    (color, bold)
}

fn current_style(stack: &[ActiveStyle]) -> ActiveStyle {
    let mut style = ActiveStyle::default();
    for entry in stack {
        if entry.color.is_some() {
            style.color = entry.color;
        }
        style.bold |= entry.bold;
        style.italic |= entry.italic;
    }
    style
}

fn append_text(
    chunk: &str,
    stack: &[ActiveStyle],
    plain: &mut String,
    ranges: &mut Vec<(Range<usize>, HighlightStyle)>,
) {
    if chunk.is_empty() {
        return;
    }
    let decoded = decode_entities(chunk);
    let start = plain.len();
    plain.push_str(&decoded);
    let end = plain.len();
    let style = current_style(stack);
    if style.color.is_some() || style.bold || style.italic {
        let highlight = HighlightStyle {
            color: style.color,
            font_weight: if style.bold {
                Some(FontWeight::BOLD)
            } else {
                None
            },
            font_style: if style.italic {
                Some(FontStyle::Italic)
            } else {
                None
            },
            ..Default::default()
        };
        if let Some((last_range, last_style)) = ranges.last_mut()
            && last_range.end == start
            && *last_style == highlight
        {
            last_range.end = end;
            return;
        }
        ranges.push((start..end, highlight));
    }
}

pub fn parse_rich(input: &str) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let mut plain = String::new();
    let mut ranges: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut stack: Vec<ActiveStyle> = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let rest = &input[i..];
        if let Some(tag_start_rel) = rest.find('<') {
            let tag_start = i + tag_start_rel;
            append_text(&input[i..tag_start], &stack, &mut plain, &mut ranges);
            if let Some(tag_end_rel) = input[tag_start..].find('>') {
                let tag_end = tag_start + tag_end_rel + 1;
                let tag = &input[tag_start + 1..tag_end - 1];
                let trimmed = tag.trim();
                if trimmed.starts_with('/') {
                    stack.pop();
                } else if trimmed == "br" || trimmed == "br/" || trimmed == "br /" {
                    plain.push('\n');
                } else {
                    let (color, bold) = parse_tag_style(trimmed);
                    let is_b = trimmed == "b" || trimmed.starts_with("b ");
                    stack.push(ActiveStyle {
                        color,
                        bold: bold || is_b,
                        italic: trimmed == "i" || trimmed.starts_with("i "),
                    });
                }
                i = tag_end;
            } else {
                append_text(&input[tag_start..], &stack, &mut plain, &mut ranges);
                break;
            }
        } else {
            append_text(&input[i..], &stack, &mut plain, &mut ranges);
            break;
        }
    }

    (plain, ranges)
}

pub fn rich_text(input: &str) -> StyledText {
    let (plain, highlights) = parse_rich(input);
    let styled = StyledText::new(plain);
    if highlights.is_empty() {
        styled
    } else {
        styled.with_highlights(highlights)
    }
}
