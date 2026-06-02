//! 绕过主机列表弹窗

use ratatui::{
    layout::{Alignment, Rect},
    style::{Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};
use crossterm::event::{KeyCode, KeyEvent};
use std::sync::{Arc, RwLock};

use crate::shared::infrastructure::{theme::THEME, line_input::LineInput};
use crate::shared::models::BypassHostEntry;

pub struct BypassModal {
    pub bypass_list: Arc<RwLock<Vec<BypassHostEntry>>>,
    pub cursor: usize,
    pub input: LineInput,
    pub input_active: bool,
}

impl BypassModal {
    pub fn new(bypass_list: Arc<RwLock<Vec<BypassHostEntry>>>) -> Self {
        let mut input = LineInput::filter();
        input.activate();
        Self {
            bypass_list,
            cursor: 0,
            input,
            input_active: true,
        }
    }

    /// 获取总行数（列表项 + 1 输入行）
    fn total_rows(&self) -> usize {
        let list = self.bypass_list.read().unwrap();
        list.len() + 1
    }

    /// 当前光标是否在输入行
    fn is_on_input_row(&self) -> bool {
        let list = self.bypass_list.read().unwrap();
        self.cursor >= list.len()
    }

    pub fn handle_input(&mut self, event: &KeyEvent) {
        match event.code {
            KeyCode::Char('k') if event.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                }
                if !self.is_on_input_row() {
                    self.input.deactivate();
                    self.input_active = false;
                } else {
                    self.input.activate();
                    self.input_active = true;
                }
            }
            KeyCode::Char('j') if event.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => {
                let max = self.total_rows().saturating_sub(1);
                if self.cursor < max {
                    self.cursor += 1;
                }
                if self.is_on_input_row() {
                    self.input.activate();
                    self.input_active = true;
                } else {
                    self.input.deactivate();
                    self.input_active = false;
                }
            }
            KeyCode::Enter => {
                if self.is_on_input_row() {
                    let text = self.input.input_text().to_string();
                    if !text.is_empty() {
                        let mut list = self.bypass_list.write().unwrap();
                        list.push(BypassHostEntry {
                            host: text,
                            active: true,
                        });
                        self.input = LineInput::filter();
                        self.input.activate();
                        self.cursor = list.len();
                    }
                } else {
                    let mut list = self.bypass_list.write().unwrap();
                    if let Some(entry) = list.get_mut(self.cursor) {
                        entry.active = !entry.active;
                    }
                }
            }
            KeyCode::Backspace => {
                if self.is_on_input_row() {
                    self.input.handle_key(event.code, false, false);
                } else {
                    let mut list = self.bypass_list.write().unwrap();
                    if self.cursor < list.len() {
                        list.remove(self.cursor);
                        if self.cursor > 0 && self.cursor >= list.len() {
                            self.cursor = list.len().saturating_sub(1);
                        }
                    }
                }
            }
            KeyCode::Esc => {}
            _ => {
                if self.is_on_input_row() {
                    self.input.handle_key(event.code, event.modifiers.contains(crossterm::event::KeyModifiers::CONTROL), event.modifiers.contains(crossterm::event::KeyModifiers::SHIFT));
                }
            }
        }
    }

    pub fn render(&self, f: &mut Frame, area: Rect) {
        let popup_width = 66;
        let list = self.bypass_list.read().unwrap();
        let row_count = list.len() + 1;
        let popup_height = ((row_count + 4).max(6) as u16).min(area.height.saturating_sub(4));

        let x = area.x + (area.width.saturating_sub(popup_width)) / 2;
        let y = area.y + (area.height.saturating_sub(popup_height)) / 2;
        let popup = Rect::new(x, y, popup_width, popup_height);

        f.render_widget(Clear, popup);

        let mut lines: Vec<Line> = Vec::new();
        lines.push(Line::from(""));

        for (i, entry) in list.iter().enumerate() {
            let prefix = if entry.active { "[x]" } else { "[ ]" };
            let style = if i == self.cursor {
                THEME.highlight
            } else {
                THEME.value
            };
            lines.push(Line::from(vec![
                Span::styled(format!("{} ", prefix), if entry.active { THEME.status_running.not_bold() } else { THEME.secondary }),
                Span::styled(&entry.host, style),
            ]));
        }

        // 输入行（反色光标）
        let input_style = if self.is_on_input_row() { THEME.highlight } else { THEME.value };
        let prompt_style = if self.input_active { THEME.shortcut_key.not_bold() } else { THEME.secondary };
        let (before, cursor_char, after) = self.input.split_at_cursor();
        lines.push(Line::from(vec![
            Span::styled(">>> ", prompt_style),
            Span::raw(before),
            Span::styled(
                cursor_char.map(|c| c.to_string()).unwrap_or_else(|| " ".to_string()),
                input_style.reversed(),
            ),
            Span::raw(after),
        ]));

        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled(" Ctrl+j/k ", THEME.shortcut_key),
            Span::raw("nav  "),
            Span::styled("Enter ", THEME.shortcut_key),
            Span::raw("toggle/add  "),
            Span::styled("Bksp ", THEME.shortcut_key),
            Span::raw("delete  "),
            Span::styled("Esc ", THEME.shortcut_key),
            Span::raw("close"),
        ]));

        let paragraph = Paragraph::new(lines)
            .block(
                Block::default()
                    .title(" Bypass Hosts ")
                    .title_style(THEME.title)
                    .borders(Borders::ALL)
                    .border_style(THEME.popup_border)
                    .style(Style::default().bg(THEME.popup_bg)),
            )
            .alignment(Alignment::Left);
        f.render_widget(paragraph, popup);
    }
}
