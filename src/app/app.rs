//! TUI 应用主模块
//!
//! 主循环 + 按键路由 + 渲染编排 + 后台事件监听

use anyhow::Result;
use crossterm::{
    event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    event::{KeyCode, KeyEvent, KeyModifiers},
};
use ratatui::{
    backend::CrosstermBackend,
    Terminal,
    widgets::{Block, Borders, Paragraph, Wrap, Clear},
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::Style,
    text::{Line, Span},
    Frame,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::RwLock;
use crate::infrastructure::{Logger, LogContext, EventBus};
use crate::infrastructure::logging::r#impl::LogStore;
use tracing;

use crate::services::TerminalService;
use crate::features::proxy::ProxyService;
use crate::features::history::HistoryService;
use crate::shared::http_utils;
use crate::shared::infrastructure::theme::THEME;
use crate::presentation::events::{Events, TerminalEvent};
use crate::presentation::leader::{LeaderCombo, LeaderResult, LeaderEngine};
use crate::presentation::views::{
    HistoryView, DetailsView, LogsView, InterceptView, ReplayView, TerminalView, HelpView, View, VimMode,
};
use crate::features::terminal_view::PendingTerminalAction;
use crate::features::clipboard::view as clipboard_view;

/// TUI 应用
pub struct TuiApp {
    pub(crate) logger: Arc<dyn Logger>,
    pub(crate) event_bus: EventBus,
    pub(crate) log_store: Arc<LogStore>,
    pub(crate) proxy_service: Arc<dyn ProxyService>,
    pub(crate) terminal_service: Arc<dyn TerminalService>,
    pub(crate) history_service: Arc<dyn HistoryService>,
    pub(crate) running: Arc<RwLock<bool>>,
    pub(crate) shutdown_flag: Arc<AtomicBool>,
    pub(crate) current_view: Arc<RwLock<ViewType>>,
    // 视图实例
    pub(crate) history_view: Arc<RwLock<HistoryView>>,
    pub(crate) details_view: Arc<RwLock<DetailsView>>,
    pub(crate) logs_view: Arc<RwLock<LogsView>>,
    pub(crate) intercept_view: Arc<RwLock<InterceptView>>,
    pub(crate) replay_view: Arc<RwLock<ReplayView>>,
    pub(crate) terminal_view: Arc<RwLock<TerminalView>>,
    pub(crate) help_view: Arc<RwLock<HelpView>>,
    // 缓存的状态（用于同步显示）
    pub(crate) intercept_enabled_cache: Arc<RwLock<bool>>,
    // 确认对话框状态
    pub(crate) confirm_dialog: Arc<RwLock<Option<ConfirmDialog>>>,
    pub(crate) leader_engine: Arc<std::sync::Mutex<LeaderEngine>>,
    // 剪切板面板状态
    pub(crate) clipboard_view: Arc<RwLock<Option<clipboard_view::ClipboardView>>>,
}

/// 确认对话框
#[derive(Debug, Clone)]
pub struct ConfirmDialog {
    /// 提示文字
    pub message: String,
    /// 当前选中的选项（true=Yes, false=Cancel）
    pub selected_yes: bool,
}

impl ConfirmDialog {
    /// 创建新的确认对话框
    pub fn new(message: &str) -> Self {
        Self {
            message: message.to_string(),
            selected_yes: true, // 默认选中 Yes
        }
    }

    /// 设置选择
    pub fn set_selected(&mut self, yes: bool) {
        self.selected_yes = yes;
    }
}

/// 视图类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewType {
    /// 历史记录视图
    History,
    /// 详情视图
    Details,
    /// 拦截视图
    Intercept,
    /// 重放视图
    Replay,
    /// 终端视图
    Terminal,
    /// 日志视图
    Logs,
    /// 帮助视图
    Help,
}

impl ViewType {
    /// 获取所有视图
    pub fn all() -> Vec<Self> {
        vec![
            Self::History,
            Self::Details,
            Self::Intercept,
            Self::Replay,
            Self::Terminal,
            Self::Logs,
            Self::Help,
        ]
    }

    /// 获取视图名称
    pub fn name(&self) -> &str {
        match self {
            Self::History => "History",
            Self::Details => "Details",
            Self::Intercept => "Intercept",
            Self::Replay => "Replay",
            Self::Terminal => "Terminal",
            Self::Logs => "Logs",
            Self::Help => "Help",
        }
    }

    /// 切换到下一个视图
    pub fn next(&self) -> Self {
        let views = Self::all();
        let pos = views.iter().position(|&v| v == *self).unwrap_or(0);
        views[(pos + 1) % views.len()]
    }
}

impl TuiApp {
    /// 创建新的 TUI 应用
    pub fn new(
        logger: Arc<dyn Logger>,
        event_bus: EventBus,
        log_store: Arc<LogStore>,
        proxy_service: Arc<dyn ProxyService>,
        terminal_service: Arc<dyn TerminalService>,
        history_service: Arc<dyn HistoryService>,
    ) -> Self {
        // 创建视图实例
        let history_view = Arc::new(RwLock::new(HistoryView::new(history_service.clone())));
        let details_view = Arc::new(RwLock::new(DetailsView::new(history_service.clone())));
        let logs_view = Arc::new(RwLock::new(LogsView::new(log_store.clone())));
        let intercept_view = Arc::new(RwLock::new(InterceptView::new()));
        let replay_view = Arc::new(RwLock::new(ReplayView::new()));
        let terminal_view = Arc::new(RwLock::new(TerminalView::new(terminal_service.clone())));
        let help_view = Arc::new(RwLock::new(HelpView::new()));

        Self {
            logger,
            event_bus,
            log_store,
            proxy_service,
            terminal_service,
            history_service,
            running: Arc::new(RwLock::new(true)),
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            current_view: Arc::new(RwLock::new(ViewType::History)),
            history_view,
            details_view,
            logs_view,
            intercept_view,
            replay_view,
            terminal_view,
            help_view,
            intercept_enabled_cache: Arc::new(RwLock::new(false)),
            confirm_dialog: Arc::new(RwLock::new(None)),
            leader_engine: Arc::new(std::sync::Mutex::new(LeaderEngine::new())),
            clipboard_view: Arc::new(RwLock::new(None)),
        }
    }

    /// 运行 TUI 应用
    pub async fn run(&self) -> Result<()> {
        let ctx = LogContext::new("app::app");

        // 初始化终端
        enable_raw_mode()?;
        let mut stdout = std::io::stdout();
        execute!(stdout, EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste)?;
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;

        // 自动启动终端
        if let Err(e) = self.terminal_service.start().await {
            self.logger.error(&ctx, format_args!("Failed to auto-start terminal: {}", e));
        } else {
            // 标记需要刷新
            if let Ok(mut tv) = self.terminal_view.try_write() {
                tv.mark_refresh_needed();
            }
        }

        // 创建事件处理器
        let events = Events::new(self.logger.clone());

        // 订阅事件总线，用于监听历史记录更新
        let mut event_receiver = self.event_bus.subscribe();

        // 将拦截队列注入到 InterceptView（否则 Forward/Drop 无法触发）
        if let Some(queue) = self.proxy_service.get_intercept_queue().await {
            if let Ok(mut view) = self.intercept_view.try_write() {
                view.set_intercept_queue(queue);
                self.logger.info(&ctx, format_args!("InterceptQueue wired to InterceptView"));
            }
        } else {
            self.logger.warn(&ctx, format_args!("InterceptQueue not available - Forward/Drop will not work"));
        }

        // 启动历史记录刷新任务（作为事件驱动的备份）
        let history_view_for_task = self.history_view.clone();
        let shutdown_flag_for_history = self.shutdown_flag.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(500));
            loop {
                interval.tick().await;
                if shutdown_flag_for_history.load(Ordering::Relaxed) {
                    break;
                }
                let mut view = history_view_for_task.write().await;
                view.refresh_cache().await;
            }
        });

        // 启动终端视图刷新任务
        let terminal_view_for_task = self.terminal_view.clone();
        let terminal_service_for_task = self.terminal_service.clone();
        let shutdown_flag_for_terminal = self.shutdown_flag.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(100));
            loop {
                interval.tick().await;
                if shutdown_flag_for_terminal.load(Ordering::Relaxed) {
                    break;
                }

                // Phase 1: PTY 输出读取（无视图锁）
                let had_data = terminal_service_for_task.update().await.unwrap_or(false);

                // Phase 2: 检查是否需要 resize（短暂持锁）
                let resize_size = {
                    if let Ok(mut view) = terminal_view_for_task.try_write() {
                        view.take_resize_info()
                    } else {
                        None
                    }
                };

                // Phase 3: 执行 resize（无视图锁）
                let resize_done = if let Some((rows, cols)) = resize_size {
                    terminal_service_for_task.resize(rows, cols).await.is_ok()
                } else {
                    false
                };

                // Phase 4: 获取终端最新状态（无视图锁）
                let is_active = terminal_service_for_task.is_active().await;
                let content = if is_active {
                    Some(terminal_service_for_task.buffer().await)
                } else {
                    None
                };

                // Phase 5: 同步应用到视图（短暂持锁，无 async 操作）
                if let Ok(mut view) = terminal_view_for_task.try_write() {
                    if had_data {
                        view.mark_refresh_needed();
                    }
                    view.apply_update(is_active, content, resize_done);
                }
            }
        });

        // 主循环
        let mut needs_redraw = true;  // 初始需要绘制
        while *self.running.read().await {
            let mut event_processed = false;

            // 处理键盘事件
            if let Ok(msg) = events.try_recv() {
                match msg {
                    TerminalEvent::Input(key) => {
                        self.handle_key_event(key).await?;
                        event_processed = true;
                        needs_redraw = true;
                    }
                    TerminalEvent::Paste(text) => {
                        self.handle_paste(text).await;
                        needs_redraw = true;
                    }
                    TerminalEvent::Tick => {}
                }
            }

            // 处理事件总线事件
            if let Ok(event) = event_receiver.try_recv() {
                match event {
                    crate::infrastructure::AppEvent::History(history_event) => {
                        match history_event {
                            crate::infrastructure::events::HistoryEvent::EntryAdded { .. } |
                            crate::infrastructure::events::HistoryEvent::EntryUpdated { .. } |
                            crate::infrastructure::events::HistoryEvent::EntryRemoved { .. } |
                            crate::infrastructure::events::HistoryEvent::Cleared => {
                                // 刷新历史记录缓存
                                if let Ok(mut view) = self.history_view.try_write() {
                                    view.refresh_cache().await;
                                }
                                event_processed = true;
                                needs_redraw = true;
                            }
                        }
                    }
                    crate::infrastructure::AppEvent::Proxy(proxy_event) => {
                        match proxy_event {
                            crate::infrastructure::events::ProxyEvent::InterceptStateChanged { enabled } => {
                                // 更新拦截状态缓存
                                *self.intercept_enabled_cache.write().await = enabled;
                                event_processed = true;
                                needs_redraw = true;
                            }
                            crate::infrastructure::events::ProxyEvent::RequestIntercepted { id } => {
                                // 收到拦截事件，自动切换到 Intercept 视图
                                // 注意：请求已经由 proxy.rs 加入队列，这里不应该重复加入
                                if let Ok(history_view) = self.history_view.try_read() {
                                    if let Some(entry) = history_view.get_entry_by_id(&id).await {
                                        if entry.intercepted {
                                            // 如果 InterceptView 中没有正在处理的请求，自动加载队列中的下一个
                                            if let Ok(mut intercept_view) = self.intercept_view.try_write() {
                                                if intercept_view.current_request_info().is_none() {
                                                    let _ = intercept_view.load_next_request().await;
                                                }
                                            }

                                            // 自动切换到 Intercept 视图
                                            *self.current_view.write().await = ViewType::Intercept;
                                        }
                                    }
                                }
                                event_processed = true;
                                needs_redraw = true;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }

            // 处理终端视图的待处理操作（使用独立作用域避免长时间持锁）
            {
                let pending_action = {
                    if let Ok(mut terminal_view) = self.terminal_view.try_write() {
                        terminal_view.take_pending_action()
                    } else {
                        None
                    }
                };

                // 现在处理待处理的操作（不持有锁）
                if let Some(action) = pending_action {
                    event_processed = true;
                    needs_redraw = true;
                    match action {
                        PendingTerminalAction::Start => {
                            if let Err(e) = self.terminal_service.start().await {
                                self.logger.error(&ctx, format_args!("Failed to start terminal: {}", e));
                            } else {
                                // 标记需要刷新
                                if let Ok(mut tv) = self.terminal_view.try_write() {
                                    tv.mark_refresh_needed();
                                }
                            }
                        }
                        PendingTerminalAction::Stop => {
                            if let Err(e) = self.terminal_service.stop().await {
                                self.logger.error(&ctx, format_args!("Failed to stop terminal: {}", e));
                            }
                            // 标记需要刷新
                            if let Ok(mut tv) = self.terminal_view.try_write() {
                                tv.mark_refresh_needed();
                            }
                        }
                        PendingTerminalAction::SendToPty(data) => {
                            if let Err(e) = self.terminal_service.send_bytes(data).await {
                                self.logger.warn(&ctx, format_args!("Failed to send to PTY: {}", e));
                            } else {
                                if let Ok(mut tv) = self.terminal_view.try_write() {
                                    tv.mark_refresh_needed();
                                }
                            }
                        }
                    }
                }
            }

            // 检查终端内容是否变化
            if let Ok(terminal_view) = self.terminal_view.try_read() {
                if terminal_view.has_content_changed() {
                    needs_redraw = true;
                }
            }

            if self.leader_engine.lock().unwrap().tick() {
                self.logger.debug(&ctx, format_args!("Leader key timed out"));
            }

            // 只在需要时绘制界面
            if needs_redraw {
                terminal.draw(|f| self.draw(f))?;
                needs_redraw = false;

                // 清除终端视图的变化标记
                if let Ok(mut terminal_view) = self.terminal_view.try_write() {
                    terminal_view.clear_content_changed();
                }
            }

            // 短暂休眠（有事件时休眠更短，无事件时休眠更长）
            let sleep_duration = if event_processed || needs_redraw {
                Duration::from_millis(16)
            } else {
                Duration::from_millis(50)
            };
            tokio::time::sleep(sleep_duration).await;
        }

        // ===== 退出前清理 =====
        // 1. 设置关闭标志，通知所有后台任务退出
        self.shutdown_flag.store(true, Ordering::Relaxed);
        self.logger.info(&ctx, format_args!("Shutdown flag set, waiting for background tasks..."));

        // 2. 关闭事件处理系统
        events.shutdown();
        self.logger.info(&ctx, format_args!("Events shutdown complete"));

        // 3. 清理终端
        disable_raw_mode()?;
        execute!(
            terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            DisableBracketedPaste
        )?;
        terminal.show_cursor()?;

        self.logger.info(&ctx, format_args!("TUI application stopped"));

        Ok(())
    }

    /// 处理键盘事件
    pub async fn handle_key_event(&self, event: KeyEvent) -> Result<()> {
        tracing::debug!("handle_key_event enter: code={:?} mod={:?}", event.code, event.modifiers);
        let ctx = LogContext::new("presentation::tui::input");

        // 只处理按键按下事件
        if event.kind != crossterm::event::KeyEventKind::Press {
            return Ok(());
        }

        // 剪切板面板开启时，按键由其接管（必须放在其它按键判断之前）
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

        // Y (Shift+y) → 打开剪切板面板（放在面板拦截之后，避免面板开启时被 Y 覆盖）
        if event.code == KeyCode::Char('Y') && !event.modifiers.contains(KeyModifiers::CONTROL) {
            // 通过 WinRT API 读取系统剪贴板历史（同步阻塞，拷贝到 system_history）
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

        // Ctrl+V / Shift+Insert → 读系统剪贴板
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

        // 检查是否有确认对话框
        if let Ok(mut dialog_guard) = self.confirm_dialog.try_write() {
            if let Some(ref mut d) = *dialog_guard {
                // 处理确认对话框的按键
                match event.code {
                    KeyCode::Left | KeyCode::Char('h') => {
                        d.set_selected(true); // 选择 Yes
                    }
                    KeyCode::Right | KeyCode::Char('l') => {
                        d.set_selected(false); // 选择 No
                    }
                    KeyCode::Enter => {
                        if d.selected_yes {
                            // 确认退出
                            self.logger.info(&ctx, format_args!("Quit confirmed"));
                            *dialog_guard = None;
                            drop(dialog_guard);
                            *self.running.write().await = false;
                            return Ok(());
                        } else {
                            // 取消退出
                            *dialog_guard = None;
                        }
                    }
                    KeyCode::Esc => {
                        // ESC 取消
                        *dialog_guard = None;
                    }
                    _ => {}
                }
                return Ok(());
            }
        }

        // 检查 Ctrl 按键
        let ctrl_pressed = event.modifiers.contains(KeyModifiers::CONTROL);

        // === Leader 优先处理 ===
        let current = *self.current_view.read().await;

        // 特殊处理：Terminal Input 激活时，禁用 Leader 键
        if matches!(current, ViewType::Terminal) {
            let terminal = self.terminal_view.read().await;
            if terminal.is_input_active() {
                // Input 激活时，跳过 Leader 处理，让按键正常传递
                self.logger.debug(&ctx, format_args!("Terminal Input active, skipping Leader"));
                // 继续到正常按键处理
            } else {
                // Input 未激活，正常处理 Leader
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
            // 非 Terminal 视图，正常处理 Leader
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

        // === 正常按键处理 ===
        match (event.code, ctrl_pressed) {
            (KeyCode::Char('q'), true) => {
                self.logger.info(&ctx, format_args!("Quit requested, showing confirmation"));
                *self.confirm_dialog.write().await = Some(ConfirmDialog::new("Are you sure you want to quit?"));
            }

            (KeyCode::Tab, true) => {
                let current = *self.current_view.read().await;
                let next = current.next();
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
                    if let Ok(history_view) = self.history_view.try_read() {
                        if let Some(entry) = history_view.selected_entry() {
                            if entry.intercepted {
                                if let Ok(mut intercept_view) = self.intercept_view.try_write() {
                                    if intercept_view.current_request_info().is_none() {
                                        let _ = intercept_view.load_next_request().await;
                                    }
                                }
                                *self.current_view.write().await = ViewType::Intercept;
                            } else {
                                if let Ok(mut details_view) = self.details_view.try_write() {
                                    let _ = details_view.set_entry(entry).await;
                                }
                                *self.current_view.write().await = ViewType::Details;
                            }
                        }
                    }
                } else {
                    self.handle_view_input(current, event).await?;
                }
            }
        }

        tracing::debug!("handle_key_event exit: code={:?} mod={:?}", event.code, event.modifiers);
        Ok(())
    }

    /// 处理视图输入
    async fn handle_view_input(&self, view_type: ViewType, event: KeyEvent) -> Result<()> {
        tracing::debug!("handle_view_input: view={:?} code={:?} mod={:?}", view_type, event.code, event.modifiers);
        match view_type {
            ViewType::History => {
                tracing::debug!("handle_view_input: History acquiring lock");
                if let Ok(mut view) = self.history_view.try_write() {
                    tracing::debug!("handle_view_input: History calling handle_input");
                    let _ = view.handle_input(event);
                    tracing::debug!("handle_view_input: History handle_input returned");
                    // 检查是否需要清空历史记录
                    if view.pending_clear {
                        let _ = view.process_pending_clear().await;
                    }
                    // 检查是否需要切换 Intercept 状态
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
                    // 检查是否需要跳转到Replay视图
                    if view.pending_replay {
                        view.pending_replay = false;
                        if let Some(entry) = view.get_selected_entry() {
                            // 加载条目到Replay视图
                            if let Ok(mut replay_view) = self.replay_view.try_write() {
                                replay_view.set_entry(entry);
                            }
                            // 切换到Replay视图
                            *self.current_view.write().await = ViewType::Replay;
                        }
                    }
                }
            }
            ViewType::Details => {
                tracing::debug!("handle_view_input: Details acquiring lock");
                if let Ok(mut view) = self.details_view.try_write() {
                    tracing::debug!("handle_view_input: Details calling handle_input");
                    let _ = view.handle_input(event);
                    tracing::debug!("handle_view_input: Details handle_input returned");
                    // 处理数据包切换
                    if view.pending_prev_entry || view.pending_next_entry {
                        tracing::debug!("handle_view_input: Details processing pending switch");
                        let _ = view.process_pending_switch().await;
                        tracing::debug!("handle_view_input: Details pending switch done");
                    }
                    // 检查是否需要跳转到Replay视图
                    if view.pending_replay {
                        view.pending_replay = false;
                        if let Some(entry) = view.get_entry() {
                            // 克隆条目并加载到Replay视图
                            let entry_clone = entry.clone();
                            if let Ok(mut replay_view) = self.replay_view.try_write() {
                                replay_view.set_entry(entry_clone);
                            }
                            // 切换到Replay视图
                            *self.current_view.write().await = ViewType::Replay;
                        }
                    }
                }
            }
            ViewType::Logs => {
                tracing::debug!("handle_view_input: Logs acquiring lock");
                if let Ok(mut view) = self.logs_view.try_write() {
                    tracing::debug!("handle_view_input: Logs calling handle_input");
                    let _ = view.handle_input(event);
                    tracing::debug!("handle_view_input: Logs handle_input returned");
                }
            }
            ViewType::Intercept => {
                tracing::debug!("handle_view_input: Intercept acquiring lock");
                if let Ok(mut view) = self.intercept_view.try_write() {
                    tracing::debug!("handle_view_input: Intercept calling handle_input");
                    let _ = view.handle_input(event);
                    tracing::debug!("handle_view_input: Intercept handle_input returned");
                    if view.has_pending_action() {
                        tracing::debug!("handle_view_input: Intercept executing pending action");
                        view.execute_pending_action().await?;
                        tracing::debug!("handle_view_input: Intercept pending action done");
                    }
                }
            }
            ViewType::Replay => {
                tracing::debug!("handle_view_input: Replay acquiring lock");
                if let Ok(mut view) = self.replay_view.try_write() {
                    tracing::debug!("handle_view_input: Replay calling handle_input");
                    let _ = view.handle_input(event);
                    tracing::debug!("handle_view_input: Replay handle_input returned");
                    // 检查是否有待处理的发送请求
                    if view.has_pending_send() {
                        tracing::debug!("handle_view_input: Replay sending request");
                        view.clear_pending_send();
                        let proxy_service = self.proxy_service.clone();
                        view.send_request(proxy_service).await;
                        tracing::debug!("handle_view_input: Replay send done");
                    }
                }
            }
            ViewType::Terminal => {
                tracing::debug!("handle_view_input: Terminal acquiring lock");
                // Phase 1: 同步处理输入，释放锁（确保不会因锁竞争丢失按键）
                let action = {
                    let mut view = self.terminal_view.write().await;
                    tracing::debug!("handle_view_input: Terminal calling handle_input");
                    let _ = view.handle_input(event);
                    tracing::debug!("handle_view_input: Terminal handle_input returned");
                    view.take_pending_action()
                };
                // Phase 2: 处理操作（无视图锁，避免阻塞渲染和后台刷新）
                if let Some(term_action) = action {
                    tracing::debug!("handle_view_input: Terminal executing pending action");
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
                    tracing::debug!("handle_view_input: Terminal action done");
                }
            }
            ViewType::Help => {
                tracing::debug!("handle_view_input: Help acquiring lock");
                if let Ok(mut view) = self.help_view.try_write() {
                    tracing::debug!("handle_view_input: Help calling handle_input");
                    let _ = view.handle_input(event);
                    tracing::debug!("handle_view_input: Help handle_input returned");
                }
            }
        }
        tracing::debug!("handle_view_input exit: view={:?}", view_type);
        Ok(())
    }

    /// 处理终端粘贴事件
    async fn handle_paste(&self, text: String) {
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

    /// 执行已匹配的 Leader 组合
    async fn execute_leader_combo(&self, combo: LeaderCombo) {
        let ctx = LogContext::new("presentation::tui::leader");
        match combo {
            LeaderCombo::SwitchView(view) => {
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
                                *self.current_view.write().await = ViewType::Replay;
                            }
                        }
                    }
                    ViewType::Intercept => {
                        if let Ok(view) = self.intercept_view.try_read() {
                            if view.current_request_info().is_some() {
                                let content = view.get_editor_content();
                                if let Ok(parsed) = http_utils::parse_http_content(&content) {
                                    let entry = crate::models::history::HistoryEntry::new(
                                        parsed.id.clone(),
                                        parsed.method,
                                        parsed.url,
                                    ).with_request(parsed.headers, parsed.body);
                                    if let Ok(mut replay_view) = self.replay_view.try_write() {
                                        replay_view.set_entry(entry);
                                    }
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
        }
    }

    /// 切换当前视图的全屏模式（Details/Replay）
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

    /// 切换当前视图的帮助面板
    async fn toggle_view_help(&self, view_type: ViewType) {
        match view_type {
            ViewType::Intercept => {
                if let Ok(mut view) = self.intercept_view.try_write() {
                    view.toggle_help();
                }
            }
            ViewType::Replay => {
                if let Ok(mut view) = self.replay_view.try_write() {
                    view.toggle_help();
                }
            }
            ViewType::Terminal => {
                if let Ok(mut view) = self.terminal_view.try_write() {
                    view.toggle_help();
                }
            }
            _ => {}
        }
    }

    /// 绘制 UI
    pub fn draw(&self, f: &mut Frame) {
        tracing::debug!("draw enter");
        let size = f.size();

        // 全局背景填充
        f.render_widget(
            ratatui::widgets::Block::default().style(Style::default().bg(THEME.bg)),
            size,
        );

        // 主布局：顶部 Tabs（包含状态），中间内容
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),  // Tabs
                Constraint::Min(0),      // 内容区
            ].as_ref())
            .split(size);

        // 绘制 Tabs（包含状态）
        self.draw_tabs(f, chunks[0]);

        // 绘制内容区
        self.draw_content(f, chunks[1]);

        // 绘制确认对话框（如果有）
        if let Ok(dialog_guard) = self.confirm_dialog.try_read() {
            if let Some(ref dialog) = *dialog_guard {
                self.draw_confirm_dialog(f, size, dialog);
            }
        }

        // 绘制剪切板面板（如果有）
        if let Ok(cb_guard) = self.clipboard_view.try_read() {
            if let Some(ref view) = *cb_guard {
                clipboard_view::render_clipboard(f, size, view);
            }
        }
        tracing::debug!("draw exit");
    }

    /// 绘制 Tabs
    fn draw_tabs(&self, f: &mut Frame, area: Rect) {
        // 分割为左右两部分：左侧 Tab 标签，右侧状态
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(0),    // Tab 标签区域（自适应）
                Constraint::Length(35), // 状态区域固定宽度
            ].as_ref())
            .split(area);

        let views = ViewType::all();
        let current = {
            // 使用 try_read 避免阻塞
            let guard = self.current_view.try_read();
            if let Ok(view) = guard {
                *view
            } else {
                ViewType::History // 默认值
            }
        };

        // 找到当前活动视图的索引
        let active_index = views
            .iter()
            .position(|&v| v == current)
            .unwrap_or(0);

        // 创建 tab 标签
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

        // 绘制左侧 Tab 标签
        let tabs_paragraph = Paragraph::new(Line::from(spans))
            .block(
                Block::default()
                    .title(" mimic ")
                    .borders(Borders::ALL)
                    .border_style(THEME.tab_border)
            );

        f.render_widget(tabs_paragraph, chunks[0]);

        // 绘制右侧状态
        // 使用 try_read 避免阻塞，如果失败则使用默认值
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

    /// 绘制内容区
    fn draw_content(&self, f: &mut Frame, area: Rect) {
        let current = {
            // 使用 try_read 避免阻塞
            let guard = self.current_view.try_read();
            if let Ok(view) = guard {
                *view
            } else {
                ViewType::History // 默认值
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
                // 在渲染前检查尺寸
                if let Ok(mut view) = self.terminal_view.try_write() {
                    tracing::debug!("draw_content: TerminalView::render enter");
                    view.check_resize(area, false);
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

    /// 绘制确认对话框
    fn draw_confirm_dialog(&self, f: &mut Frame, area: Rect, dialog: &ConfirmDialog) {
        // 计算对话框大小
        let dialog_width = 50;
        let dialog_height = 7;

        // 计算居中位置
        let x = (area.width.saturating_sub(dialog_width)) / 2;
        let y = (area.height.saturating_sub(dialog_height)) / 2;

        let popup_area = Rect::new(x, y, dialog_width, dialog_height);

        // 清除背景区域
        f.render_widget(Clear, popup_area);

        // 创建对话框内容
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

        // 按钮样式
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

        // 两个按钮宽度一致，都使用 7 个字符
        let quit_button = Span::styled("  Quit  ", quit_style);
        let cancel_button = Span::styled(" Cancel ", cancel_style);

        // 不手动添加左边距，让 Alignment::Center 自动居中
        lines.push(Line::from(vec![
            quit_button,
            Span::raw("    "),           // 中间 4 个空格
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

        // 绘制对话框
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

/// 运行 TUI 应用（入口函数）
pub async fn run(
    event_bus: EventBus,
    log_store: Arc<LogStore>,
    logger: Arc<dyn Logger>,
    proxy_service: Arc<dyn ProxyService>,
    terminal_service: Arc<dyn TerminalService>,
    history_service: Arc<dyn HistoryService>,
) -> Result<()> {
    let app = Arc::new(TuiApp::new(
        logger,
        event_bus,
        log_store,
        proxy_service,
        terminal_service,
        history_service,
    ));

    // 初始化后台事件处理器
    let handler_logger = app.logger.clone();
    let handler = crate::presentation::handlers::UiEventHandler::new(handler_logger, app.clone());
    handler.start_listening(&app.event_bus).await;

    app.run().await
}

