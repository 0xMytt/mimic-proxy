//! 终端视图
//!
//! 显示集成终端

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};
use crossterm::event::{KeyEvent, KeyCode, KeyModifiers};
use anyhow::Result as AnyhowResult;

use crate::{
    terminal::TerminalContent,
    shared::infrastructure::theme::THEME,
    shared::infrastructure::view::View,
    shared::infrastructure::line_input::{LineEditMode, LineInput},
};

/// 终端焦点模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalFocus {
    Display,
    Input,
}

/// 待处理的终端操作
#[derive(Debug, Clone)]
pub enum PendingTerminalAction {
    Start,
    Stop,
    SendToPty(Vec<u8>),
}

/// 终端视图
pub struct TerminalView {
    scroll_offset: usize,
    cached_content: Option<TerminalContent>,
    cached_active: bool,
    pub pending_action: Option<PendingTerminalAction>,
    last_content_hash: Option<u64>,
    content_changed: bool,
    needs_refresh: bool,
    last_size: Option<(u16, u16)>,
    needs_resize: bool,
    new_size: Option<(u16, u16)>,
    focus: TerminalFocus,
    line_input: LineInput,
    scroll_offset_initialized: bool,
}

impl TerminalView {
    pub fn new() -> Self {
        Self {
            scroll_offset: 0,
            cached_content: None,
            cached_active: false,
            pending_action: None,
            last_content_hash: None,
            content_changed: true,
            needs_refresh: false,
            last_size: None,
            needs_resize: false,
            new_size: None,
            focus: TerminalFocus::Input,
            line_input: LineInput::new(LineEditMode::Terminal),
            scroll_offset_initialized: false,
        }
    }

    pub fn mark_refresh_needed(&mut self) {
        self.needs_refresh = true;
    }

    /// 检查 Input 框是否被激活
    pub fn is_input_active(&self) -> bool {
        matches!(self.focus, TerminalFocus::Input)
    }

    pub fn take_resize_info(&mut self) -> Option<(u16, u16)> {
        if self.needs_resize {
            self.needs_resize = false;
            self.new_size.take()
        } else {
            None
        }
    }

    pub fn apply_update(
        &mut self,
        is_active: bool,
        content: Option<TerminalContent>,
        resize_done: bool,
    ) {
        let was_active = self.cached_active;
        self.cached_active = is_active;

        if was_active != self.cached_active {
            self.content_changed = true;
            self.needs_refresh = true;
        }

        if resize_done {
            self.needs_refresh = true;
        }

        if !self.needs_refresh {
            return;
        }

        if let Some(new_content) = content {
            let new_hash = self.calculate_content_hash(&new_content);
            if self.last_content_hash != Some(new_hash) {
                self.content_changed = true;
                self.last_content_hash = Some(new_hash);
            }

            let was_at_bottom = self.scroll_offset_initialized
                && self.scroll_offset >= self.get_max_scroll();

            self.cached_content = Some(new_content);

            if !self.scroll_offset_initialized || was_at_bottom {
                self.scroll_offset = self.get_max_scroll();
                self.scroll_offset_initialized = true;
            }
            self.clamp_scroll();
        } else {
            if self.cached_content.is_some() {
                self.content_changed = true;
            }
            self.cached_content = None;
            self.scroll_offset_initialized = false;
            self.scroll_offset = 0;
        }

        self.needs_refresh = false;
    }

    pub fn check_resize(&mut self, area: Rect) {
        let input_bar_height = 3u16;
        let actual_rows = area.height.saturating_sub(input_bar_height + 2);
        let actual_cols = area.width.saturating_sub(2);
        let current_size = (actual_rows, actual_cols);

        if self.last_size != Some(current_size) {
            self.last_size = Some(current_size);
            self.needs_resize = true;
            self.new_size = Some(current_size);
            self.content_changed = true;
        }
    }

    fn calculate_content_hash(&self, content: &TerminalContent) -> u64 {
        use std::hash::{Hash, Hasher};
        use std::collections::hash_map::DefaultHasher;

        let mut hasher = DefaultHasher::new();

        if let Some(cursor) = &content.cursor {
            cursor.point.line.hash(&mut hasher);
        }

        let visible_start = content.lines.len().saturating_sub(content.screen_lines);
        for line in content.lines.iter().skip(visible_start) {
            for cell in line.iter() {
                cell.c.hash(&mut hasher);
                if let Some(fg) = cell.style.fg {
                    fg.hash(&mut hasher);
                }
            }
        }

        hasher.finish()
    }

    pub fn has_content_changed(&self) -> bool {
        self.content_changed
    }

    pub fn clear_content_changed(&mut self) {
        self.content_changed = false;
    }

    pub fn take_pending_action(&mut self) -> Option<PendingTerminalAction> {
        self.pending_action.take()
    }

    fn scroll_down(&mut self) {
        if self.scroll_offset > 0 {
            self.scroll_offset -= 1;
            self.content_changed = true;
        }
    }

    fn scroll_up(&mut self) {
        self.scroll_offset += 1;
        self.clamp_scroll();
        self.content_changed = true;
    }

    fn scroll_page_up(&mut self) {
        let page_size = self.get_max_scroll() / 2 + 1;
        self.scroll_offset = self.scroll_offset.saturating_sub(page_size);
        self.content_changed = true;
    }

    fn scroll_page_down(&mut self) {
        let page_size = self.get_max_scroll() / 2 + 1;
        self.scroll_offset += page_size;
        self.clamp_scroll();
        self.content_changed = true;
    }

    #[allow(dead_code)]
    fn get_max_scroll(&self) -> usize {
        if let Some(content) = &self.cached_content {
            content.lines.len().saturating_sub(content.screen_lines)
        } else {
            0
        }
    }

    fn clamp_scroll(&mut self) {
        let max_scroll = self.get_max_scroll();
        if self.scroll_offset > max_scroll {
            self.scroll_offset = max_scroll;
        }
    }

    fn switch_focus(&mut self) {
        self.focus = match self.focus {
            TerminalFocus::Display => TerminalFocus::Input,
            TerminalFocus::Input => TerminalFocus::Display,
        };
        self.content_changed = true;
    }

    fn handle_display_input(&mut self, code: KeyCode, ctrl: bool, _alt: bool) {
        match (code, ctrl) {
            (KeyCode::Enter, false) => {
                self.switch_focus();
            }
            (KeyCode::PageDown, false) => {
                self.scroll_page_down();
            }
            (KeyCode::PageUp, false) => {
                self.scroll_page_up();
            }
            (KeyCode::Char('j'), false) | (KeyCode::Down, false) => {
                self.scroll_up();
            }
            (KeyCode::Char('k'), false) | (KeyCode::Up, false) => {
                self.scroll_down();
            }
            (KeyCode::Char('g'), false) => {
                self.scroll_offset = 0;
                self.content_changed = true;
            }
            (KeyCode::Char('G'), false) => {
                self.scroll_offset = self.get_max_scroll();
                self.content_changed = true;
            }
            _ => {}
        }
    }

    fn handle_input_mode(&mut self, code: KeyCode, ctrl: bool, _alt: bool) {
        // 使用 line_input 处理大多数输入
        let handled = self.line_input.handle_key(code, ctrl, false);

        if handled {
            self.content_changed = true;

            match code {
                KeyCode::Enter => {
                    let input = self.line_input.input_text().trim().to_string();
                    if !input.is_empty() {
                        self.line_input.add_to_history();
                        let mut bytes = input.into_bytes();
                        bytes.push(b'\r');
                        self.pending_action = Some(PendingTerminalAction::SendToPty(bytes));
                    }
                    self.line_input.buffer.clear();
                    self.line_input.cursor = 0;
                    self.scroll_offset = self.get_max_scroll();
                }
                KeyCode::Char('t') if ctrl => {
                    self.switch_focus();
                }
                KeyCode::Esc => {
                    self.switch_focus();
                }
                _ => {}
            }
        } else {
            // 处理 line_input 不处理的按键
            match (code, ctrl) {
                (KeyCode::Tab, false) => {
                    self.line_input.buffer.push('\t');
                    self.line_input.cursor += 1;
                    self.content_changed = true;
                }
                _ => {}
            }
        }
    }
}

impl View for TerminalView {
    fn render(&self, f: &mut Frame, area: Rect) {
        let input_bar_height = 3u16;
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(1),
                Constraint::Length(input_bar_height),
            ].as_ref())
            .split(area);

        let display_area = chunks[0];
        let input_area = chunks[1];

        let lines = if let Some(content) = &self.cached_content {
            if content.lines.is_empty() {
                vec![
                    Line::from(vec![
                        Span::styled("Terminal running...", THEME.status_running),
                    ]),
                ]
            } else {
                let start = self.scroll_offset;
                let lines_to_show: Vec<_> = content.lines.iter()
                    .skip(start)
                    .take(display_area.height.saturating_sub(2) as usize)
                    .map(|row_cells| {
                        let mut spans = Vec::new();
                        for cell in row_cells {
                            let is_cursor = content.cursor.as_ref()
                                .map(|c| c.point == cell.point)
                                .unwrap_or(false);
                            let fg = cell.style.fg.map(|(r, g, b)| Color::Rgb(r, g, b));
                            let bg = cell.style.bg.map(|(r, g, b)| Color::Rgb(r, g, b));
                            let mut style = Style::default();
                            if let Some(fg_color) = fg {
                                style = style.fg(fg_color);
                            }
                            if let Some(bg_color) = bg {
                                style = style.bg(bg_color);
                            }
                            if cell.style.bold && bg.is_none() {
                                style = style.add_modifier(Modifier::BOLD);
                            }
                            if cell.style.italic {
                                style = style.add_modifier(Modifier::ITALIC);
                            }
                            if cell.style.underline {
                                style = style.add_modifier(Modifier::UNDERLINED);
                            }
                            let style = if is_cursor { style.reversed() } else { style };
                            spans.push(Span::styled(cell.c.to_string(), style));
                        }
                        Line::from(spans)
                    })
                    .collect();
                if lines_to_show.is_empty() {
                    vec![Line::from("No output")]
                } else {
                    lines_to_show
                }
            }
        } else {
            crate::shared::empty_state::empty_lines(
                "Terminal is not running",
                &[("Space+5", " to start terminal"), ("Space+?", " to show help")],
            )
        };

        let status_label = if self.cached_active {
            Span::styled("[Running]", THEME.status_running)
        } else {
            Span::styled("[Stopped]", THEME.status_stopped)
        };

        let display_border_style = match self.focus {
            TerminalFocus::Display => THEME.term_border_focus,
            TerminalFocus::Input => THEME.term_border_blur,
        };

        let paragraph = Paragraph::new(lines)
            .block(
                Block::default()
                    .title(vec![
                        Span::styled(" Terminal ", THEME.title),
                        status_label,
                        Span::raw(" "),
                    ])
                    .title_style(Style::default())
                    .borders(Borders::ALL)
                    .border_style(display_border_style)
            )
            .wrap(Wrap { trim: false });

        f.render_widget(paragraph, display_area);

        let focus_indicator = match self.focus {
            TerminalFocus::Input => " >>> ",
            TerminalFocus::Display => " > ",
        };
        let input_block = Block::default()
            .title(Span::styled(
                format!(" Input{}", if self.focus == TerminalFocus::Input { " [FOCUSED] " } else { " " }),
                THEME.title,
            ))
            .borders(Borders::ALL)
            .border_style(if self.focus == TerminalFocus::Input {
                THEME.term_border_focus
            } else {
                THEME.term_border_blur
            });

        let (before, cursor_char, after) = self.line_input.split_at_cursor();
        let input_paragraph = Paragraph::new(Line::from(vec![
            Span::styled(focus_indicator, THEME.term_focus_indicator),
            Span::raw(before),
            if self.focus == TerminalFocus::Input {
                Span::styled(
                    cursor_char.map(|c| c.to_string()).unwrap_or_else(|| " ".to_string()),
                    Style::default().reversed(),
                )
            } else {
                Span::raw(cursor_char.map(|c| c.to_string()).unwrap_or_default())
            },
            Span::raw(after),
        ]))
        .block(input_block);

        f.render_widget(input_paragraph, input_area);
    }

    fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        let alt = event.modifiers.contains(KeyModifiers::ALT);

        match self.focus {
            TerminalFocus::Display => self.handle_display_input(event.code, ctrl, alt),
            TerminalFocus::Input => self.handle_input_mode(event.code, ctrl, alt),
        }
        Ok(())
    }

    fn name(&self) -> &str {
        "Terminal"
    }

    fn help_entries(&self) -> Vec<(String, String)> {
        match self.focus {
            TerminalFocus::Display => vec![
                ("j/k".into(),     "Scroll line".into()),
                ("↑/↓".into(),    "Scroll line".into()),
                ("PgUp/PgDn".into(), "Page scroll".into()),
                ("g/G".into(),    "Top/Bottom".into()),
                ("Enter".into(),  "Focus input".into()),
            ],
            TerminalFocus::Input => vec![
                ("Enter".into(),  "Send command".into()),
                ("↑/↓".into(),    "History".into()),
                ("^U".into(),     "Clear line".into()),
                ("Esc".into(),    "Back to display".into()),
            ],
        }
    }
}
