//! 剪切板弹出面板

use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph},
    Frame,
};
use crossterm::event::{KeyEvent, KeyCode};
use anyhow::Result as AnyhowResult;

use crate::shared::infrastructure::theme::THEME;

/// 剪切板面板 Tab
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardTab {
    History,
    System,
}

/// 剪切板弹出面板状态
pub struct ClipboardView {
    pub tab: ClipboardTab,
    pub selected: usize,
    pub need_paste: bool,
    pub paste_before: bool,
}

impl ClipboardView {
    pub fn new() -> Self {
        Self {
            tab: ClipboardTab::History,
            selected: 0,
            need_paste: false,
            paste_before: false,
        }
    }

    /// 获取当前 tab 的列表项数，用于 j/k 导航
    fn list_len(&self) -> usize {
        let mgr = crate::features::clipboard::manager::global_clipboard_manager();
        let mgr = mgr.lock().unwrap();
        match self.tab {
            ClipboardTab::History => mgr.history.len(),
            ClipboardTab::System => mgr.system_history.len(),
        }
    }

    /// 激活内容：写入 mgr.active + 公共剪贴板 + OS 剪贴板
    fn activate(&mut self, text: String) {
        // 1. 设置面板的激活内容
        {
            let mgr = crate::features::clipboard::manager::global_clipboard_manager();
            let mut mgr = mgr.lock().unwrap();
            mgr.set_active(text.clone());
        }
        // 2. 写入公共剪贴板（vim p 读取的来源）
        if let Ok(mut g) = crate::features::vim_editor::global_clipboard().lock() {
            *g = text.clone();
        }
        // 3. 写入 OS 剪贴板
        {
            use clipboard::{ClipboardProvider, ClipboardContext};
            let ctx: std::result::Result<ClipboardContext, Box<dyn std::error::Error>> = ClipboardProvider::new();
            if let Ok(mut ctx) = ctx {
                let _ = ctx.set_contents(text.clone());
            }
        }
    }

    pub fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        match event.code {
            KeyCode::Tab | KeyCode::BackTab => {
                self.tab = match self.tab {
                    ClipboardTab::History => ClipboardTab::System,
                    ClipboardTab::System => ClipboardTab::History,
                };
                self.selected = 0;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let max = self.list_len().max(1) - 1;
                self.selected = self.selected.saturating_add(1).min(max);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected = self.selected.saturating_sub(1);
            }
            KeyCode::Enter => {
                if self.tab == ClipboardTab::System {
                    // 从系统剪贴板列表中选取一项激活
                    let mgr = crate::features::clipboard::manager::global_clipboard_manager();
                    let mgr = mgr.lock().unwrap();
                    if let Some(item) = mgr.system_history.get(self.selected) {
                        let text = item.clone();
                        drop(mgr);
                        self.activate(text);
                    }
                } else if self.tab == ClipboardTab::History {
                    // 从 yank 历史中选取一项激活
                    let mgr = crate::features::clipboard::manager::global_clipboard_manager();
                    let mgr = mgr.lock().unwrap();
                    if let Some(item) = mgr.history.get(self.selected) {
                        let text = item.clone();
                        drop(mgr);
                        self.activate(text);
                    }
                }
            }
            KeyCode::Esc => {}
            KeyCode::Char('p') => {
                self.need_paste = true;
                self.paste_before = false;
            }
            KeyCode::Char('P') => {
                self.need_paste = true;
                self.paste_before = true;
            }
            _ => {}
        }
        Ok(())
    }
}

pub fn render_clipboard(f: &mut Frame, area: Rect, view: &ClipboardView) {
    let mgr = crate::features::clipboard::manager::global_clipboard_manager();
    let mgr = mgr.lock().unwrap();

    let width = area.width.min(60);
    let height = area.height.min(24);
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let popup = Rect::new(x, y, width, height);

    // 背景清除 + 填充
    f.render_widget(Clear, popup);
    let bg_block = Block::default().style(Style::default().bg(THEME.popup_bg));
    f.render_widget(bg_block, popup);

    // 整体外框（单一边框，避免四个子组件各自带边框导致双层边框线）
    let outer = Block::default()
        .borders(Borders::ALL)
        .border_style(THEME.popup_border);
    f.render_widget(&outer, popup);
    let inner = outer.inner(popup);
    let iw = inner.width as usize;

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // 激活内容 + 分割线
            Constraint::Min(1),    // 列表
            Constraint::Length(1), // 状态栏
        ])
        .split(inner);

    // 上栏：激活内容（红色 fg，仅一行），底部带分割线
    let active_body = if mgr.active.is_empty() {
        Span::styled("(empty)", THEME.hex_ascii_dot)
    } else {
        let s: String = mgr.active.chars().take(iw.saturating_sub(2)).collect();
        Span::styled(s, Style::default().fg(THEME.ansi_red).add_modifier(Modifier::BOLD))
    };
    let active_para = Paragraph::new(Line::from(active_body))
        .alignment(Alignment::Center)
        .block(Block::default().borders(Borders::BOTTOM).border_style(THEME.popup_border))
        .style(THEME.value);
    f.render_widget(active_para, chunks[0]);

    // 列表
    let items: Vec<ListItem> = match view.tab {
        ClipboardTab::History => {
            if mgr.history.is_empty() {
                vec![ListItem::new("(empty)")]
            } else {
                let max_w = iw.saturating_sub(1);
                mgr.history.iter().map(|s| {
                    let display: String = s.chars().take(max_w).collect();
                    ListItem::new(display)
                }).collect()
            }
        }
        ClipboardTab::System => {
            if mgr.system_history.is_empty() {
                vec![ListItem::new("(empty — copy something first)")]
            } else {
                let max_w = iw.saturating_sub(1);
                mgr.system_history.iter().map(|s| {
                    let display: String = s.chars().take(max_w).collect();
                    ListItem::new(display)
                }).collect()
            }
        }
    };

    let mut list_state = ratatui::widgets::ListState::default();
    list_state.select(if items.is_empty() { None } else { Some(view.selected.min(items.len() - 1)) });
    let list = List::new(items).highlight_style(THEME.highlight);
    f.render_stateful_widget(list, chunks[1], &mut list_state);

    // 状态栏：左侧帮助键，右侧当前栏位
    let tab_label = match view.tab {
        ClipboardTab::History => " History ",
        ClipboardTab::System => " System ",
    };
    let help_line = Line::from(vec![
        Span::styled(" j/k ", THEME.shortcut_key),
        Span::raw("nav  "),
        Span::styled("Tab ", THEME.shortcut_key),
        Span::raw("sw  "),
        Span::styled("Enter ", THEME.shortcut_key),
        Span::raw("activate  "),
        Span::styled("Esc ", THEME.shortcut_key),
        Span::raw("close"),
        Span::raw("  "),
        Span::styled(tab_label, THEME.title),
    ]);
    let status_para = Paragraph::new(help_line).style(THEME.secondary);
    f.render_widget(status_para, chunks[2]);
}
