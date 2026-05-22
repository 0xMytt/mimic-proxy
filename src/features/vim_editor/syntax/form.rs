//! application/x-www-form-urlencoded 语法高亮

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use crate::shared::infrastructure::theme::THEME;

fn style_key() -> Style {
    Style::default().fg(THEME.ansi_cyan)
}

fn style_value() -> Style {
    Style::default().fg(THEME.ansi_green)
}

fn style_sep() -> Style {
    Style::default().fg(THEME.ansi_bright_black)
}

#[allow(dead_code)]
fn style_encoded() -> Style {
    Style::default().fg(THEME.ansi_yellow)
}

pub fn highlight(content: &str) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            lines.push(Line::from(""));
            continue;
        }
        lines.push(_highlight_line(line));
    }
    lines
}

pub fn highlight_line(line: &str) -> Vec<Span<'static>> {
    let line = _highlight_line(line);
    line.into_iter().map(|s| s).collect()
}

fn _highlight_line(line: &str) -> Line<'static> {
    let mut spans = Vec::new();
    let mut in_key = true;
    let mut buf = String::new();

    for c in line.chars() {
        match c {
            '=' if in_key => {
                spans.push(Span::styled(std::mem::take(&mut buf), style_key()));
                spans.push(Span::styled("=".to_string(), style_sep()));
                in_key = false;
            }
            '&' => {
                if !buf.is_empty() {
                    if in_key {
                        spans.push(Span::styled(std::mem::take(&mut buf), style_key()));
                    } else {
                        spans.push(Span::styled(std::mem::take(&mut buf), style_value()));
                    }
                }
                spans.push(Span::styled("&".to_string(), style_sep()));
                in_key = true;
            }
            '%' => {
                buf.push(c);
            }
            _ => {
                buf.push(c);
            }
        }
    }

    if !buf.is_empty() {
        if in_key {
            spans.push(Span::styled(buf, style_key()));
        } else {
            spans.push(Span::styled(buf, style_value()));
        }
    }

    Line::from(spans)
}
