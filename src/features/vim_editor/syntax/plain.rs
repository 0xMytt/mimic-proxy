//! Plain text / application/octet-stream 语法高亮

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use crate::shared::infrastructure::theme::THEME;

pub fn highlight_line(line: &str) -> Vec<Span<'static>> {
    vec![
        Span::styled(line.to_string(), Style::default().fg(THEME.ansi_white))
    ]
}

pub fn highlight(content: &str) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for line in content.lines() {
        lines.push(Line::from(highlight_line(line)));
    }
    lines
}
