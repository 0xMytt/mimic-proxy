//! TUI 绘制逻辑
//!
//! 从 app.rs 提取，保持 TuiApp 方法不变

use ratatui::{
    widgets::{Block, Borders, Paragraph, Wrap, Clear},
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::Style,
    text::{Line, Span},
    Frame,
};
use crate::shared::infrastructure::theme::THEME;
use crate::features::clipboard::view as clipboard_view;

use super::app::{TuiApp, ViewType, ConfirmDialog};
use crate::shared::infrastructure::view::View;

impl TuiApp {
    /// 绘制 UI
    pub fn draw(&self, f: &mut Frame) {
        tracing::debug!("draw enter");
        let size = f.size();

        f.render_widget(
            ratatui::widgets::Block::default().style(Style::default().bg(THEME.bg)),
            size,
        );

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
            ].as_ref())
            .split(size);

        self.draw_tabs(f, chunks[0]);
        self.draw_content(f, chunks[1]);

        if let Ok(dialog_guard) = self.confirm_dialog.try_read() {
            if let Some(ref dialog) = *dialog_guard {
                self.draw_confirm_dialog(f, size, dialog);
            }
        }

        if let Ok(cb_guard) = self.clipboard_view.try_read() {
            if let Some(ref view) = *cb_guard {
                clipboard_view::render_clipboard(f, size, view);
            }
        }

        if let Ok(popup_guard) = self.help_popup.try_read() {
            if let Some(ref popup) = *popup_guard {
                popup.render(f, size);
            }
        }
        tracing::debug!("draw exit");
    }

    fn draw_tabs(&self, f: &mut Frame, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(0),
                Constraint::Length(35),
            ].as_ref())
            .split(area);

        let views = ViewType::all();
        let current = {
            let guard = self.current_view.try_read();
            if let Ok(view) = guard {
                *view
            } else {
                ViewType::History
            }
        };

        let active_index = views
            .iter()
            .position(|&v| v == current)
            .unwrap_or(0);

        let spans: Vec<Span> = views
            .iter()
            .enumerate()
            .flat_map(|(i, view)| {
                let is_active = i == active_index;
                let style = if is_active {
                    THEME.tab_active
                } else {
                    THEME.tab_inactive
                };
                vec![
                    Span::styled(format!("{}", i + 1), style),
                    Span::styled(" ", style),
                    Span::styled(view.name(), style),
                    Span::raw("  "),
                ]
            })
            .collect();

        let tabs_paragraph = Paragraph::new(Line::from(spans))
            .block(
                Block::default()
                    .title(" Mimic ")
                    .title_style(THEME.title)
                    .borders(Borders::ALL)
                    .border_style(THEME.tab_border)
            );

        f.render_widget(tabs_paragraph, chunks[0]);

        let intercept_enabled = self.intercept_enabled_cache
            .try_read()
            .map(|guard| *guard)
            .unwrap_or(false);

        let intercept_text = if intercept_enabled { "ON " } else { "OFF" };
        let proxy_text = "Running";

        let status_spans = vec![
            Span::raw(" "),
            Span::styled(
                format!("Proxy: {}", proxy_text),
                THEME.statusbar_proxy,
            ),
            Span::raw("  "),
            Span::styled(
                format!("Intercept: {}", intercept_text),
                THEME.statusbar_intercept,
            ),
            Span::raw(" "),
        ];

        let status_paragraph = Paragraph::new(Line::from(status_spans))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(THEME.tab_border)
            );

        f.render_widget(status_paragraph, chunks[1]);
    }

    fn draw_content(&self, f: &mut Frame, area: Rect) {
        let current = {
            let guard = self.current_view.try_read();
            if let Ok(view) = guard {
                *view
            } else {
                ViewType::History
            }
        };

        tracing::debug!("draw_content: view={:?}", current);
        match current {
            ViewType::Logs => {
                if let Ok(view) = self.logs_view.try_read() {
                    view.render(f, area);
                }
            }
            ViewType::History => {
                if let Ok(view) = self.history_view.try_read() {
                    view.render(f, area);
                }
            }
            ViewType::Details => {
                if let Ok(view) = self.details_view.try_read() {
                    tracing::debug!("draw_content: DetailsView::render enter");
                    view.render(f, area);
                    tracing::debug!("draw_content: DetailsView::render exit");
                }
            }
            ViewType::Replay => {
                if let Ok(view) = self.replay_view.try_read() {
                    tracing::debug!("draw_content: ReplayView::render enter");
                    view.render(f, area);
                    tracing::debug!("draw_content: ReplayView::render exit");
                }
            }
            ViewType::Intercept => {
                if let Ok(view) = self.intercept_view.try_read() {
                    tracing::debug!("draw_content: InterceptView::render enter");
                    view.render(f, area);
                    tracing::debug!("draw_content: InterceptView::render exit");
                }
            }
            ViewType::Terminal => {
                if let Ok(mut view) = self.terminal_view.try_write() {
                    tracing::debug!("draw_content: TerminalView::render enter");
                    view.check_resize(area);
                    view.render(f, area);
                    tracing::debug!("draw_content: TerminalView::render exit");
                } else if let Ok(view) = self.terminal_view.try_read() {
                    tracing::debug!("draw_content: TerminalView::render enter");
                    view.render(f, area);
                    tracing::debug!("draw_content: TerminalView::render exit");
                }
            }
            ViewType::Help => {
                if let Ok(view) = self.help_view.try_read() {
                    view.render(f, area);
                }
            }
        }
        tracing::debug!("draw_content exit");
    }

    fn draw_confirm_dialog(&self, f: &mut Frame, area: Rect, dialog: &ConfirmDialog) {
        let dialog_width = 50;
        let dialog_height = 7;

        let x = (area.width.saturating_sub(dialog_width)) / 2;
        let y = (area.height.saturating_sub(dialog_height)) / 2;

        let popup_area = Rect::new(x, y, dialog_width, dialog_height);

        f.render_widget(Clear, popup_area);

        let mut lines = vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(
                    &dialog.message,
                    THEME.dialog_text,
                ),
            ]),
            Line::from(""),
            Line::from(""),
        ];

        let quit_style = if dialog.selected_yes {
            THEME.dialog_confirm
        } else {
            THEME.dialog_confirm_inactive
        };

        let cancel_style = if !dialog.selected_yes {
            THEME.dialog_cancel
        } else {
            THEME.dialog_cancel_inactive
        };

        let quit_button = Span::styled("  Quit  ", quit_style);
        let cancel_button = Span::styled(" Cancel ", cancel_style);

        lines.push(Line::from(vec![
            quit_button,
            Span::raw("    "),
            cancel_button,
        ]));

        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("←/h", THEME.dialog_hint),
            Span::raw(" select    "),
            Span::styled("Enter", THEME.dialog_hint),
            Span::raw(" confirm    "),
            Span::styled("→/l", THEME.dialog_hint),
            Span::raw(" select    "),
            Span::styled("Esc", THEME.dialog_hint),
            Span::raw(" cancel"),
        ]));

        let paragraph = Paragraph::new(lines)
            .block(
                Block::default()
                    .style(Style::default().bg(THEME.popup_bg))
                    .borders(Borders::ALL)
                    .border_style(THEME.popup_border)
            )
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false });

        f.render_widget(paragraph, popup_area);
    }
}
