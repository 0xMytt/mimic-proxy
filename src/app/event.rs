//! 按键事件分发
//!
//! 全局键鼠事件路由 + Leader 引擎 + 视图输入委托
//! 从 app.rs 提取，保持 TuiApp 方法不变

use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use crate::shared::infrastructure::LogContext;
use crate::features::terminal_view::PendingTerminalAction;
use crate::shared::http_utils;
use crate::app::leader::{LeaderCombo, LeaderResult};
use crate::shared::infrastructure::view::View;
use crate::features::vim_editor::VimMode;
use crate::features::clipboard::view as clipboard_view;

use super::app::{TuiApp, ViewType, ConfirmDialog};

impl TuiApp {
    pub async fn handle_key_event(&self, event: KeyEvent) -> Result<()> {
        tracing::debug!("handle_key_event enter: code={:?} mod={:?}", event.code, event.modifiers);
        let ctx = LogContext::new("app::event::input");

        if event.kind != crossterm::event::KeyEventKind::Press {
            return Ok(());
        }

        if self.clipboard_view.read().await.is_some() {
            let event_code = event.code;
            let result = {
                let mut cb = self.clipboard_view.write().await;
                let view = cb.as_mut().unwrap();
                view.handle_input(event)?;
                (view.need_paste, view.paste_before)
            };
            if result.0 {
                let text = {
                    let mgr = crate::features::clipboard::manager::global_clipboard_manager();
                    let mgr = mgr.lock().unwrap();
                    mgr.active.clone()
                };
                if !text.is_empty() {
                    self.handle_paste(text).await;
                }
                *self.clipboard_view.write().await = None;
                return Ok(());
            }
            if event_code == KeyCode::Esc {
                *self.clipboard_view.write().await = None;
                return Ok(());
            }
            return Ok(());
        }

        if event.code == KeyCode::Char('Y') && !event.modifiers.contains(KeyModifiers::CONTROL) {
            let history = crate::features::clipboard::system_history::read_system_clipboard_history();
            if !history.is_empty() {
                let mgr = crate::features::clipboard::manager::global_clipboard_manager();
                let mut mgr = mgr.lock().unwrap();
                mgr.system_history = history;
            }
            let mut cb = self.clipboard_view.write().await;
            *cb = Some(clipboard_view::ClipboardView::new());
            return Ok(());
        }

        let is_paste = (event.code == KeyCode::Char('v') && event.modifiers.contains(KeyModifiers::CONTROL))
            || (event.code == KeyCode::Insert && event.modifiers.contains(KeyModifiers::SHIFT));
        if is_paste {
            use clipboard::{ClipboardProvider, ClipboardContext};
            let ctx: std::result::Result<ClipboardContext, Box<dyn std::error::Error>> = ClipboardProvider::new();
            if let Ok(mut ctx) = ctx {
                let text: String = match ctx.get_contents() {
                    Ok(t) => t,
                    Err(_) => return Ok(()),
                };
                if !text.is_empty() {
                    self.handle_paste(text).await;
                }
            }
            return Ok(());
        }

        if let Ok(mut dialog_guard) = self.confirm_dialog.try_write() {
            if let Some(ref mut d) = *dialog_guard {
                match event.code {
                    KeyCode::Left | KeyCode::Char('h') => {
                        d.set_selected(true);
                    }
                    KeyCode::Right | KeyCode::Char('l') => {
                        d.set_selected(false);
                    }
                    KeyCode::Enter => {
                        if d.selected_yes {
                            self.logger.info(&ctx, format_args!("Quit confirmed"));
                            *dialog_guard = None;
                            drop(dialog_guard);
                            *self.running.write().await = false;
                            return Ok(());
                        } else {
                            *dialog_guard = None;
                        }
                    }
                    KeyCode::Esc => {
                        *dialog_guard = None;
                    }
                    _ => {}
                }
                return Ok(());
            }
        }

        // 帮助弹窗：Esc 关闭，所有键不穿透
        if self.help_popup.read().await.is_some() {
            if event.code == KeyCode::Esc {
                let _ = self.event_bus.publish(
                    crate::shared::infrastructure::AppEvent::Help(
                        crate::shared::infrastructure::HelpEvent::DismissPopup
                    )
                );
            }
            return Ok(());
        }

        let ctrl_pressed = event.modifiers.contains(KeyModifiers::CONTROL);
        let current = *self.current_view.read().await;

        if matches!(current, ViewType::Terminal) {
            let terminal = self.terminal_view.read().await;
            if terminal.is_input_active() {
                self.logger.debug(&ctx, format_args!("Terminal Input active, skipping Leader"));
            } else {
                let mut engine = self.leader_engine.lock().unwrap();
                let result = engine.handle_next_key(&event, current);
                if result != LeaderResult::NotActive {
                    drop(engine);
                    match result {
                        LeaderResult::Combo(combo) => {
                            self.execute_leader_combo(combo).await;
                        }
                        LeaderResult::Discarded => {
                            self.logger.debug(&ctx, format_args!("Leader combo discarded: {:?}", event.code));
                        }
                        _ => {}
                    }
                    return Ok(());
                }
            }
        } else {
            let mut engine = self.leader_engine.lock().unwrap();
            let result = engine.handle_next_key(&event, current);
            if result != LeaderResult::NotActive {
                drop(engine);
                match result {
                    LeaderResult::Combo(combo) => {
                        self.execute_leader_combo(combo).await;
                    }
                    LeaderResult::Discarded => {
                        self.logger.debug(&ctx, format_args!("Leader combo discarded: {:?}", event.code));
                    }
                    _ => {}
                }
                return Ok(());
            }
        }

        match (event.code, ctrl_pressed) {
            (KeyCode::Char('q'), true) => {
                self.logger.info(&ctx, format_args!("Quit requested, showing confirmation"));
                *self.confirm_dialog.write().await = Some(ConfirmDialog::new("Are you sure you want to quit?"));
            }

            (KeyCode::Tab, true) => {
                let current = *self.current_view.read().await;
                let next = current.next();
                *self.help_popup.write().await = None;
                *self.current_view.write().await = next;
                self.logger.debug(&ctx, format_args!("Switched to {} view", next.name()));
            }

            (KeyCode::Char(' '), false) => {
                let current = *self.current_view.read().await;
                let should_activate = match current {
                    ViewType::Intercept => {
                        if let Ok(view) = self.intercept_view.try_read() {
                            matches!(view.get_mode(), VimMode::Normal)
                        } else { false }
                    }
                    ViewType::Replay => {
                        if let Ok(view) = self.replay_view.try_read() {
                            matches!(view.get_mode(), VimMode::Normal)
                        } else { false }
                    }
                    ViewType::Details => {
                        if let Ok(view) = self.details_view.try_read() {
                            matches!(view.get_mode(), VimMode::Normal)
                        } else { false }
                    }
                    ViewType::History => {
                        if let Ok(view) = self.history_view.try_read() {
                            !view.is_modal_active()
                        } else { false }
                    }
                    ViewType::Terminal => {
                        if let Ok(view) = self.terminal_view.try_read() {
                            !view.is_input_active()
                        } else { false }
                    }
                    _ => true,
                };
                if should_activate {
                    self.leader_engine.lock().unwrap().activate();
                } else {
                    self.handle_view_input(current, event).await?;
                }
            }

            (KeyCode::Char(c), false) if c >= '1' && c <= '7' => {
                let current = *self.current_view.read().await;
                self.handle_view_input(current, event).await?;
            }

            _ => {
                let current = *self.current_view.read().await;
                if current == ViewType::History && event.code == KeyCode::Enter {
                    let modal_active = if let Ok(history_view) = self.history_view.try_read() {
                        history_view.is_modal_active()
                    } else { false };
                    if !modal_active {
                        if let Ok(history_view) = self.history_view.try_read() {
                            if let Some(entry) = history_view.selected_entry() {
                                if entry.intercepted {
                                        if let Ok(mut intercept_view) = self.intercept_view.try_write() {
                                            if intercept_view.current_request_info().is_none() {
                                                let _ = intercept_view.load_next_request().await;
                                            }
                                        }
                                        *self.help_popup.write().await = None;
                                        *self.current_view.write().await = ViewType::Intercept;
                                } else {
                                    if let Ok(mut details_view) = self.details_view.try_write() {
                                        let _ = details_view.set_entry(entry).await;
                                    }
                                    *self.help_popup.write().await = None;
                                    *self.current_view.write().await = ViewType::Details;
                                }
                            }
                        }
                    } else {
                        self.handle_view_input(current, event).await?;
                    }
                } else {
                    self.handle_view_input(current, event).await?;
                }
            }
        }

        tracing::debug!("handle_key_event exit: code={:?} mod={:?}", event.code, event.modifiers);
        Ok(())
    }

    async fn handle_view_input(&self, view_type: ViewType, event: KeyEvent) -> Result<()> {
        tracing::debug!("handle_view_input: view={:?} code={:?} mod={:?}", view_type, event.code, event.modifiers);
        match view_type {
            ViewType::History => {
                if let Ok(mut view) = self.history_view.try_write() {
                    let _ = view.handle_input(event);
                    if view.pending_clear {
                        let _ = view.process_pending_clear().await;
                    }
                    if view.pending_toggle_intercept {
                        view.pending_toggle_intercept = false;
                        let current_intercept = self.proxy_service.is_intercept_enabled().await;
                        let new_intercept = !current_intercept;
                        if let Err(e) = self.proxy_service.set_intercept(new_intercept).await {
                            self.logger.error(&LogContext::new("tui"), format_args!("Failed to toggle intercept: {}", e));
                        } else {
                            *self.intercept_enabled_cache.write().await = new_intercept;
                        }
                    }
                    if view.pending_replay {
                        view.pending_replay = false;
                        if let Some(entry) = view.get_selected_entry() {
                            if let Ok(mut replay_view) = self.replay_view.try_write() {
                                replay_view.set_entry(entry);
                            }
                            *self.help_popup.write().await = None;
                            *self.current_view.write().await = ViewType::Replay;
                        }
                    }
                }
            }
            ViewType::Details => {
                if let Ok(mut view) = self.details_view.try_write() {
                    let _ = view.handle_input(event);
                    if view.pending_prev_entry || view.pending_next_entry {
                        let _ = view.process_pending_switch().await;
                    }
                    if view.pending_replay {
                        view.pending_replay = false;
                        if let Some(entry) = view.get_entry() {
                            let entry_clone = entry.clone();
                            if let Ok(mut replay_view) = self.replay_view.try_write() {
                                replay_view.set_entry(entry_clone);
                            }
                            *self.help_popup.write().await = None;
                            *self.current_view.write().await = ViewType::Replay;
                        }
                    }
                }
            }
            ViewType::Logs => {
                if let Ok(mut view) = self.logs_view.try_write() {
                    let _ = view.handle_input(event);
                }
            }
            ViewType::Intercept => {
                if let Ok(mut view) = self.intercept_view.try_write() {
                    let _ = view.handle_input(event);
                    if view.has_pending_action() {
                        view.execute_pending_action().await?;
                    }
                }
            }
            ViewType::Replay => {
                if let Ok(mut view) = self.replay_view.try_write() {
                    let _ = view.handle_input(event);
                    if view.has_pending_send() {
                        view.clear_pending_send();
                        let proxy_service = self.proxy_service.clone();
                        view.send_request(proxy_service).await;
                    }
                }
            }
            ViewType::Terminal => {
                let action = {
                    let mut view = self.terminal_view.write().await;
                    let _ = view.handle_input(event);
                    view.take_pending_action()
                };
                if let Some(term_action) = action {
                    match term_action {
                        PendingTerminalAction::Start => {
                            if let Err(e) = self.terminal_service.start().await {
                                self.logger.warn(&LogContext::new("tui"), format_args!("Failed to start terminal: {}", e));
                            }
                        }
                        PendingTerminalAction::Stop => {
                            if let Err(e) = self.terminal_service.stop().await {
                                self.logger.warn(&LogContext::new("tui"), format_args!("Failed to stop terminal: {}", e));
                            }
                        }
                        PendingTerminalAction::SendToPty(data) => {
                            if let Err(e) = self.terminal_service.send_bytes(data).await {
                                self.logger.warn(&LogContext::new("tui"), format_args!("Failed to send to PTY: {:?}", e));
                            } else {
                                if let Ok(mut tv) = self.terminal_view.try_write() {
                                    tv.mark_refresh_needed();
                                }
                            }
                        }
                    }
                }
            }
            ViewType::Help => {
                if let Ok(mut view) = self.help_view.try_write() {
                    let _ = view.handle_input(event);
                }
            }
        }
        tracing::debug!("handle_view_input exit: view={:?}", view_type);
        Ok(())
    }

    pub(crate) async fn handle_paste(&self, text: String) {
        let current = *self.current_view.read().await;
        match current {
            ViewType::Intercept => {
                if let Ok(mut view) = self.intercept_view.try_write() {
                    view.paste_text(&text);
                }
            }
            ViewType::Replay => {
                if let Ok(mut view) = self.replay_view.try_write() {
                    view.paste_text(&text);
                }
            }
            ViewType::Terminal => {
                let data = text.into_bytes();
                if let Err(e) = self.terminal_service.send_bytes(data).await {
                    self.logger.warn(&LogContext::new("tui"), format_args!("Paste to terminal failed: {:?}", e));
                }
            }
            _ => {}
        }
    }

    async fn execute_leader_combo(&self, combo: LeaderCombo) {
        let ctx = LogContext::new("app::event::leader");
        match combo {
            LeaderCombo::SwitchView(view) => {
                *self.help_popup.write().await = None;
                *self.current_view.write().await = view;
                self.logger.debug(&ctx, format_args!("Switched to {} view", view.name()));
                if view == ViewType::Terminal && !self.terminal_service.is_active().await {
                    if let Err(e) = self.terminal_service.start().await {
                        self.logger.error(&ctx, format_args!("Failed to start terminal: {}", e));
                    }
                }
            }
            LeaderCombo::ToggleIntercept => {
                let current_enabled = self.proxy_service.is_intercept_enabled().await;
                let new_enabled = !current_enabled;
                if let Err(e) = self.proxy_service.set_intercept(new_enabled).await {
                    self.logger.error(&ctx, format_args!("Failed to toggle intercept: {}", e));
                } else {
                    *self.intercept_enabled_cache.write().await = new_enabled;
                    self.logger.debug(&ctx, format_args!("Intercept toggled to {}", new_enabled));
                }
            }
            LeaderCombo::ToggleHelp => {
                let current = *self.current_view.read().await;
                self.toggle_view_help(current).await;
            }
            LeaderCombo::ToggleFullscreen => {
                let current = *self.current_view.read().await;
                self.toggle_view_fullscreen(current).await;
            }
            LeaderCombo::Replay => {
                let current = *self.current_view.read().await;
                match current {
                    ViewType::History => {
                        if let Ok(view) = self.history_view.try_read() {
                            if let Some(entry) = view.selected_entry() {
                                if let Ok(mut replay_view) = self.replay_view.try_write() {
                                    replay_view.set_entry(entry);
                                }
                                *self.help_popup.write().await = None;
                                *self.current_view.write().await = ViewType::Replay;
                            }
                        }
                    }
                    ViewType::Details => {
                        if let Ok(view) = self.details_view.try_read() {
                            if let Some(entry) = view.get_entry() {
                                let entry_clone = entry.clone();
                                if let Ok(mut replay_view) = self.replay_view.try_write() {
                                    replay_view.set_entry(entry_clone);
                                }
                                *self.help_popup.write().await = None;
                                *self.current_view.write().await = ViewType::Replay;
                            }
                        }
                    }
                    ViewType::Intercept => {
                        if let Ok(view) = self.intercept_view.try_read() {
                            if view.current_request_info().is_some() {
                                let content = view.get_editor_content();
                                if let Ok(parsed) = http_utils::parse_http_content(&content) {
                                    let entry = crate::shared::models::history::HistoryEntry::new(
                                        parsed.id.clone(),
                                        parsed.method,
                                        parsed.url,
                                    ).with_request(parsed.headers, parsed.body);
                                    if let Ok(mut replay_view) = self.replay_view.try_write() {
                                        replay_view.set_entry(entry);
                                    }
                                    *self.help_popup.write().await = None;
                                    *self.current_view.write().await = ViewType::Replay;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            LeaderCombo::Filter => {
                if let Ok(mut view) = self.history_view.try_write() {
                    view.open_filter();
                }
            }
            LeaderCombo::ToggleDisplayMode => {
                let current = *self.current_view.read().await;
                match current {
                    ViewType::Details => {
                        if let Ok(mut view) = self.details_view.try_write() {
                            view.toggle_display_mode();
                        }
                    }
                    ViewType::Intercept => {
                        if let Ok(mut view) = self.intercept_view.try_write() {
                            view.toggle_display_mode();
                        }
                    }
                    ViewType::Replay => {
                        if let Ok(mut view) = self.replay_view.try_write() {
                            view.toggle_display_mode();
                        }
                    }
                    _ => {}
                }
            }
            LeaderCombo::Bypass => {
                if let Ok(mut view) = self.history_view.try_write() {
                    view.open_bypass();
                }
            }
        }
    }

    async fn toggle_view_fullscreen(&self, view_type: ViewType) {
        match view_type {
            ViewType::Details => {
                if let Ok(mut view) = self.details_view.try_write() {
                    view.toggle_fullscreen();
                }
            }
            ViewType::Replay => {
                if let Ok(mut view) = self.replay_view.try_write() {
                    view.toggle_fullscreen();
                }
            }
            _ => {}
        }
    }

    async fn toggle_view_help(&self, view_type: ViewType) {
        use crate::features::help::HelpPopup;

        let entries = match view_type {
            ViewType::Intercept => self.intercept_view.read().await.help_entries(),
            ViewType::Replay => self.replay_view.read().await.help_entries(),
            ViewType::Terminal => self.terminal_view.read().await.help_entries(),
            ViewType::History => self.history_view.read().await.help_entries(),
            ViewType::Details => self.details_view.read().await.help_entries(),
            _ => vec![],
        };

        if entries.is_empty() {
            return;
        }

        *self.help_popup.write().await = Some(HelpPopup::new(
            "Help".to_string(),
            entries,
        ));
    }
}
