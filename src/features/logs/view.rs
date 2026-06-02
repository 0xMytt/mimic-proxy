//! 日志视图
//!
//! 显示应用日志

use ratatui::{
    layout::Rect,
    text::Line,
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};
use crossterm::event::{KeyEvent, KeyCode};
use std::sync::Arc;
use anyhow::Result as AnyhowResult;

use crate::{
    shared::infrastructure::logging::r#impl::LogStore,
    shared::infrastructure::theme::THEME,
    shared::infrastructure::view::View,
};
use tracing;

/// 日志视图
pub struct LogsView {
    log_store: Arc<LogStore>,
    scroll_offset: usize,
}

impl LogsView {
    /// 创建新的日志视图
    pub fn new(log_store: Arc<LogStore>) -> Self {
        Self {
            log_store,
            scroll_offset: 0,
        }
    }

    /// 向下滚动
    pub fn scroll_down(&mut self) {
        self.scroll_offset = self.scroll_offset.saturating_add(1);
    }

    /// 向上滚动
    pub fn scroll_up(&mut self) {
        self.scroll_offset = self.scroll_offset.saturating_sub(1);
    }

    /// 滚动到顶部
    pub fn scroll_to_top(&mut self) {
        self.scroll_offset = 0;
    }

    /// 滚动到底部
    pub fn scroll_to_bottom(&mut self) {
        let entries = self.log_store.entries();
        self.scroll_offset = entries.len().saturating_sub(1);
    }

}

impl View for LogsView {
    fn render(&self, f: &mut Frame, area: Rect) {
        let entries = self.log_store.entries();

        if entries.is_empty() {
            crate::shared::empty_state::render_empty_view(
                f, area, " Logs ", THEME.border,
                "No log entries",
                &[
                    ("Space+?", " to show help"),
                ],
            );
            return;
        }

        let log_text: Vec<Line> = entries.iter()
            .skip(self.scroll_offset)
            .map(|entry| {
                let level_style = crate::shared::infrastructure::theme::THEME.get_log_level_style(&entry.level);
                Line::from(vec![
                    ratatui::text::Span::styled(format!("{:?}", entry.level), level_style),
                    ratatui::text::Span::raw(" "),
                    ratatui::text::Span::raw(&entry.message),
                ])
            })
            .collect();

        let paragraph = Paragraph::new(log_text)
            .block(Block::default()
                .title(" Logs ")
                .title_style(THEME.title)
                .border_style(THEME.border)
                .borders(Borders::ALL))
            .wrap(Wrap { trim: true });

        f.render_widget(paragraph, area);
    }

    fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        tracing::debug!("LogsView::handle_input: code={:?} mod={:?}", event.code, event.modifiers);
        match event.code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.scroll_down();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.scroll_up();
            }
            KeyCode::Home => {
                self.scroll_to_top();
            }
            KeyCode::End => {
                self.scroll_to_bottom();
            }
            _ => {}
        }
        Ok(())
    }

    fn name(&self) -> &str {
        "Logs"
    }

    fn help_entries(&self) -> Vec<(String, String)> {
        vec![
            ("j/↓".into(),  "Scroll down".into()),
            ("k/↑".into(),  "Scroll up".into()),
            ("Home".into(), "Scroll to top".into()),
            ("End".into(),  "Scroll to bottom".into()),
        ]
    }
}
