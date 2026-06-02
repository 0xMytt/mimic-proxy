use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
    Frame,
};

use crate::shared::infrastructure::theme::THEME;

/// 居中弹窗帮助视图（仿 Helix Info 风格）
pub struct HelpPopup {
    pub title: String,
    pub entries: Vec<(String, String)>,
}

impl HelpPopup {
    pub fn new(title: String, entries: Vec<(String, String)>) -> Self {
        Self { title, entries }
    }

    pub fn render(&self, f: &mut Frame, area: Rect) {
        if self.entries.is_empty() {
            return;
        }

        let key_width = self
            .entries
            .iter()
            .map(|(k, _)| k.len())
            .max()
            .unwrap_or(0);

        let max_entry_width = self
            .entries
            .iter()
            .map(|(_, v)| key_width + 2 + v.len())
            .max()
            .unwrap_or(0);

        let width = (max_entry_width as u16 + 4).min(area.width.saturating_sub(4));
        let height = (self.entries.len() as u16 + 2).min(area.height.saturating_sub(4));

        let x = (area.width.saturating_sub(width)) / 2;
        let y = (area.height.saturating_sub(height)) / 2;
        let popup_area = Rect::new(x, y, width, height);

        f.render_widget(Clear, popup_area);

        let lines: Vec<Line> = self
            .entries
            .iter()
            .map(|(key, desc)| {
                Line::from(vec![
                    Span::styled(
                        format!("{:width$}", key, width = key_width),
                        Style::default().fg(THEME.value.fg.unwrap_or(THEME.ansi_white)),
                    ),
                    Span::raw("  "),
                    Span::styled(desc.as_str(), THEME.secondary),
                ])
            })
            .collect();

        let block = Block::default()
            .title(format!(" {} ", self.title))
            .title_style(THEME.popup_title)
            .borders(Borders::ALL)
            .border_style(THEME.popup_border)
            .style(Style::default().bg(THEME.popup_bg));

        let inner = block.inner(popup_area);
        f.render_widget(block, popup_area);

        let paragraph = Paragraph::new(lines)
            .wrap(Wrap { trim: false });
        f.render_widget(paragraph, inner);
    }
}
