//! TUI 应用主模块
//!
//! 主循环 + 按键路由 + 渲染编排 + 后台事件监听

use anyhow::Result;
use crossterm::{
    event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    Terminal,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::RwLock;
use crate::shared::infrastructure::{Logger, LogContext, EventBus};
use crate::shared::infrastructure::logging::r#impl::LogStore;

use crate::features::terminal_view::TerminalService;
use crate::features::proxy::ProxyService;
use crate::features::history::HistoryService;
use crate::app::input_reader::{Events, TerminalEvent};
use crate::app::leader::LeaderEngine;
use crate::features::history::HistoryView;
use crate::features::details::DetailsView;
use crate::features::logs::LogsView;
use crate::features::intercept::InterceptView;
use crate::features::replay::ReplayView;
use crate::features::terminal_view::TerminalView;
use crate::features::help::HelpView;
use crate::features::clipboard::view as clipboard_view;
use crate::features::terminal_view::PendingTerminalAction;
use crate::features::help::HelpPopup;
use crate::shared::models::BypassHostEntry;


/// TUI 应用
pub struct TuiApp {
    pub(crate) logger: Arc<dyn Logger>,
    pub(crate) event_bus: EventBus,
    pub(crate) proxy_service: Arc<dyn ProxyService>,
    pub(crate) terminal_service: Arc<dyn TerminalService>,
    #[allow(dead_code)]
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
    // 帮助弹窗
    pub(crate) help_popup: Arc<RwLock<Option<HelpPopup>>>,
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
        auto_format: bool,
        bypass_list: Arc<std::sync::RwLock<Vec<BypassHostEntry>>>,
    ) -> Self {
        // 创建视图实例
        let history_view = Arc::new(RwLock::new(HistoryView::new(history_service.clone(), bypass_list.clone())));
        let details_view = Arc::new(RwLock::new(DetailsView::new(history_service.clone())));
        let logs_view = Arc::new(RwLock::new(LogsView::new(log_store)));
        let intercept_view = Arc::new(RwLock::new(InterceptView::new()));
        let replay_view = Arc::new(RwLock::new(ReplayView::new(auto_format)));
        let terminal_view = Arc::new(RwLock::new(TerminalView::new()));
        let help_view = Arc::new(RwLock::new(HelpView::new()));

        Self {
            logger,
            event_bus,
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
            help_popup: Arc::new(RwLock::new(None)),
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
                    crate::shared::infrastructure::AppEvent::History(history_event) => {
                        match history_event {
                            crate::shared::infrastructure::events::HistoryEvent::EntryAdded { id } => {
                                if let Ok(mut view) = self.history_view.try_write() {
                                    view.on_entry_added(&id).await;
                                }
                                event_processed = true;
                                needs_redraw = true;
                            }
                            crate::shared::infrastructure::events::HistoryEvent::EntryUpdated { id } => {
                                if let Ok(mut view) = self.history_view.try_write() {
                                    view.on_entry_updated(&id).await;
                                }
                                // 如果当前在 DetailsView 且显示的是同一条目，刷新数据
                                if *self.current_view.read().await == ViewType::Details {
                                    if let Ok(mut details_view) = self.details_view.try_write() {
                                        if details_view.is_displaying(&id) {
                                            if let Ok(Some(entry)) = self.history_service.get(&id).await {
                                                let _ = details_view.update_entry(entry).await;
                                            }
                                        }
                                    }
                                }
                                event_processed = true;
                                needs_redraw = true;
                            }
                            crate::shared::infrastructure::events::HistoryEvent::EntryRemoved { id } => {
                                if let Ok(mut view) = self.history_view.try_write() {
                                    view.on_entry_removed(&id);
                                }
                                event_processed = true;
                                needs_redraw = true;
                            }
                            crate::shared::infrastructure::events::HistoryEvent::Cleared => {
                                if let Ok(mut view) = self.history_view.try_write() {
                                    view.on_cleared();
                                }
                                event_processed = true;
                                needs_redraw = true;
                            }
                        }
                    }
                    crate::shared::infrastructure::AppEvent::Proxy(proxy_event) => {
                        match proxy_event {
                            crate::shared::infrastructure::events::ProxyEvent::InterceptStateChanged { enabled } => {
                                // 更新拦截状态缓存
                                *self.intercept_enabled_cache.write().await = enabled;
                                event_processed = true;
                                needs_redraw = true;
                            }
                            crate::shared::infrastructure::events::ProxyEvent::RequestIntercepted { id } => {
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
                                            *self.help_popup.write().await = None;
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
                    crate::shared::infrastructure::AppEvent::Help(help_event) => {
                        match help_event {
                            crate::shared::infrastructure::HelpEvent::DismissPopup => {
                                *self.help_popup.write().await = None;
                                event_processed = true;
                                needs_redraw = true;
                            }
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

}

/// 运行 TUI 应用（入口函数）
pub async fn run(
    event_bus: EventBus,
    log_store: Arc<LogStore>,
    logger: Arc<dyn Logger>,
    proxy_service: Arc<dyn ProxyService>,
    terminal_service: Arc<dyn TerminalService>,
    history_service: Arc<dyn HistoryService>,
    auto_format: bool,
    bypass_list: Arc<std::sync::RwLock<Vec<BypassHostEntry>>>,
) -> Result<()> {
    let app = Arc::new(TuiApp::new(
        logger,
        event_bus,
        log_store,
        proxy_service,
        terminal_service,
        history_service,
        auto_format,
        bypass_list,
    ));

    // 初始化后台事件处理器
    let handler_logger = app.logger.clone();
    let handler = crate::app::handlers::UiEventHandler::new(handler_logger, app.clone());
    handler.start_listening(&app.event_bus).await;

    app.run().await
}

