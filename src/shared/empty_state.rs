//! 统一空白提示状态渲染
//!
//! 所有视图的"无数据"状态使用此模块统一样式

use ratatui::{
    layout::{Alignment, Rect},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::shared::infrastructure::theme::THEME;

/// 生成空白状态的内容行（不含外层 Block）
///
/// `hints` 每一项为 (按键, 后缀描述)，渲染为 `Press <按键><后缀>`。
/// 例如 ("Space+?", " to show help") → "Press Space+? to show help"
pub fn empty_lines<'a>(message: &'a str, hints: &[(&'a str, &'a str)]) -> Vec<Line<'a>> {
    let mut lines = vec![
        Line::from(""),
        Line::from(""),
        Line::from(vec![Span::styled(message, THEME.secondary)]),
        Line::from(""),
    ];
    for (key, suffix) in hints {
        lines.push(Line::from(vec![
            Span::styled("Press ", THEME.highlight),
            Span::styled(*key, THEME.shortcut_key),
            Span::styled(*suffix, THEME.highlight),
        ]));
    }
    lines
}

/// 渲染完整的空白状态视图（含标题、边框、居中）
pub fn render_empty_view(
    f: &mut Frame,
    area: Rect,
    title: &str,
    border_style: ratatui::style::Style,
    message: &str,
    hints: &[(&str, &str)],
) {
    let lines = empty_lines(message, hints);
    let paragraph = Paragraph::new(lines)
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .title(title)
                .title_style(THEME.title)
                .borders(Borders::ALL)
                .border_style(border_style),
        );
    f.render_widget(paragraph, area);
}
