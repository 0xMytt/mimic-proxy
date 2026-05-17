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
use std::sync::Arc;
use anyhow::Result as AnyhowResult;

use crate::{
    services::TerminalService,
    terminal::TerminalContent,
    shared::infrastructure::theme::THEME,
    shared::infrastructure::view::View,
    presentation::views::layout_utils,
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
    terminal_service: Arc<dyn TerminalService>,
    scroll_offset: usize,
    show_help: bool,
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
    input_buffer: String,
    command_history: Vec<String>,
    history_position: Option<usize>,
    scroll_offset_initialized: bool,
}

impl TerminalView {
    pub fn new(terminal_service: Arc<dyn TerminalService>) -> Self {
        Self {
            terminal_service,
            scroll_offset: 0,
            show_help: false,
            cached_content: None,
            cached_active: false,
            pending_action: None,
            last_content_hash: None,
            content_changed: true,
            needs_refresh: false,
            last_size: None,
            needs_resize: false,
            new_size: None,
            focus: TerminalFocus::Display,
            input_buffer: String::new(),
            command_history: Vec::new(),
            history_position: None,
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

    pub fn check_resize(&mut self, area: Rect, show_help: bool) {
        let terminal_area = layout_utils::help_content_area(area, show_help);

        let input_bar_height = 3u16;
        let actual_rows = terminal_area.height.saturating_sub(input_bar_height + 2);
        let actual_cols = terminal_area.width.saturating_sub(2);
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

    fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
        self.content_changed = true;
    }

    fn render_help(&self) -> Vec<Line> {
        vec![
            Line::from(vec![
                Span::styled("Terminal Shortcuts:", THEME.highlight.add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("[?]", THEME.shortcut_key),
                Span::raw(" Toggle help    "),
                Span::styled("[Esc]", THEME.shortcut_key),
                Span::raw(" Close view"),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Display Mode:", THEME.title),
            ]),
            Line::from(vec![
                Span::styled("[j/k]", THEME.shortcut_key),
                Span::raw(" Scroll line    "),
                Span::styled("[↑/↓]", THEME.shortcut_key),
                Span::raw(" Scroll line"),
            ]),
            Line::from(vec![
                Span::styled("[PgUp/PgDn]", THEME.shortcut_key),
                Span::raw(" Page scroll   "),
                Span::styled("[g/G]", THEME.shortcut_key),
                Span::raw(" Top/Bottom"),
            ]),
            Line::from(vec![
                Span::styled("[Enter]", THEME.shortcut_key),
                Span::raw(" Focus input  "),
                Span::styled("[Esc]", THEME.shortcut_key),
                Span::raw(" Focus display"),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Input Mode:", THEME.title),
            ]),
            Line::from(vec![
                Span::styled("[Enter]", THEME.shortcut_key),
                Span::raw(" Send command  "),
                Span::styled("[↑/↓]", THEME.shortcut_key),
                Span::raw(" History"),
            ]),
            Line::from(vec![
                Span::styled("[Ctrl+U]", THEME.shortcut_key),
                Span::raw(" Clear line    "),
                Span::styled("[Esc]", THEME.shortcut_key),
                Span::raw(" Back to display"),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Note: ", THEME.highlight),
                Span::styled("All traffic from this terminal is captured",
                    THEME.secondary),
            ]),
        ]
    }

    fn render_empty(&self) -> Vec<Line> {
        vec![
            Line::from(""),
            Line::from(""),
            Line::from(vec![
                Span::styled("Terminal is not running", THEME.highlight),
            ]),
            Line::from(""),
            Line::from(""),
            Line::from(vec![
                Span::styled("Press ", THEME.border),
                Span::styled("?", THEME.shortcut_key),
                Span::styled(" for help", THEME.border),
            ]),
        ]
    }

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
        match (code, ctrl) {
            (KeyCode::Enter, false) => {
                let trimmed = self.input_buffer.trim().to_string();
                if !trimmed.is_empty() {
                    self.command_history.push(trimmed.clone());
                    self.history_position = None;
                    let mut bytes = trimmed.into_bytes();
                    bytes.push(b'\r');
                    self.pending_action = Some(PendingTerminalAction::SendToPty(bytes));
                }
                self.input_buffer.clear();
                self.scroll_offset = self.get_max_scroll();
                self.content_changed = true;
            }
            (KeyCode::Backspace, false) => {
                self.input_buffer.pop();
                self.history_position = None;
                self.content_changed = true;
            }
            (KeyCode::Char('t'), true) | (KeyCode::Esc, false) => {
                self.switch_focus();
            }
            (KeyCode::Up, false) => {
                self.navigate_history(-1);
            }
            (KeyCode::Down, false) => {
                self.navigate_history(1);
            }
            (KeyCode::Tab, false) => {
                self.input_buffer.push('\t');
                self.content_changed = true;
            }
            (KeyCode::Char('u'), true) => {
                self.input_buffer.clear();
                self.content_changed = true;
            }
            (KeyCode::Char(c), false) => {
                self.input_buffer.push(c);
                self.content_changed = true;
            }
            _ => {}
        }
    }

    fn navigate_history(&mut self, direction: isize) {
        if self.command_history.is_empty() {
            return;
        }
        let pos = match self.history_position {
            Some(p) => {
                let new = p as isize + direction;
                if new < 0 {
                    self.history_position = None;
                    self.input_buffer.clear();
                    self.content_changed = true;
                    return;
                }
                let new = new as usize;
                if new >= self.command_history.len() {
                    return;
                }
                new
            }
            None => {
                if direction < 0 {
                    self.command_history.len() - 1
                } else {
                    return;
                }
            }
        };
        self.history_position = Some(pos);
        self.input_buffer = self.command_history[pos].clone();
        self.content_changed = true;
    }
}

impl View for TerminalView {
    fn render(&self, f: &mut Frame, area: Rect) {
        let (main_area, help_area) = layout_utils::split_help_area(area, self.show_help);

        let input_bar_height = 3u16;
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(1),
                Constraint::Length(input_bar_height),
            ].as_ref())
            .split(main_area);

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
            self.render_empty()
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
                        Span::raw(" "),
                        status_label,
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
                format!("{}{}", " Input", if self.focus == TerminalFocus::Input { " [FOCUSED]" } else { "" }),
                THEME.title,
            ))
            .borders(Borders::ALL)
            .border_style(if self.focus == TerminalFocus::Input {
                THEME.term_border_focus
            } else {
                THEME.term_border_blur
            });

        let display_text = if self.input_buffer.is_empty() && self.focus == TerminalFocus::Display {
            String::new()
        } else {
            self.input_buffer.clone()
        };

        let input_paragraph = Paragraph::new(Line::from(vec![
            Span::styled(focus_indicator, THEME.term_focus_indicator),
            Span::raw(&display_text),
            if self.focus == TerminalFocus::Input {
                Span::styled("█", THEME.term_cursor)
            } else {
                Span::raw("")
            },
        ]))
        .block(input_block);

        f.render_widget(input_paragraph, input_area);

        if let Some(help_area) = help_area {
            let help_lines = self.render_help();
            let help_paragraph = Paragraph::new(help_lines)
                .block(
                    Block::default()
                        .title(" Help ")
                        .title_style(THEME.title)
                        .borders(Borders::ALL)
                )
                .wrap(Wrap { trim: true });
            f.render_widget(help_paragraph, help_area);
        }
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
}
