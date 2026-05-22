//! 事件处理器
//!
//! 处理来自事件总线的事件并更新 UI
//! 作为 TuiApp 主循环的补充，处理主循环未覆盖的事件

use anyhow::Result;
use std::sync::Arc;
use tokio::sync::broadcast;
use crate::shared::infrastructure::{Logger, LogContext, AppEvent, EventBus};

use super::app::TuiApp;


pub struct UiEventHandler {
    logger: Arc<dyn Logger>,
    app: Arc<TuiApp>,
}

impl UiEventHandler {
    pub fn new(logger: Arc<dyn Logger>, app: Arc<TuiApp>) -> Self {
        Self { logger, app }
    }

    pub async fn start_listening(&self, event_bus: &EventBus) {
        let ctx = LogContext::new("handlers::background");
        let mut receiver = event_bus.subscribe();
        let logger = self.logger.clone();
        let app = self.app.clone();

        tokio::spawn(async move {
            loop {
                match receiver.recv().await {
                    Ok(event) => {
                        if let Err(e) = app.handle_event_internal(&event).await {
                            logger.error(&ctx, format_args!("Handler error: {}", e));
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        logger.warn(&ctx, format_args!("Handler lagged by {} events", n));
                    }
                    Err(broadcast::error::RecvError::Closed) => {
                        logger.info(&ctx, format_args!("Event bus closed, handler stopping"));
                        break;
                    }
                }
            }
        });
    }
}

impl TuiApp {
    pub(super) async fn handle_event_internal(&self, event: &AppEvent) -> Result<()> {
        match event {
            AppEvent::Proxy(e) => self.handle_proxy_event(e).await,
            AppEvent::Terminal(e) => self.handle_terminal_event(e).await,
            AppEvent::History(e) => self.handle_history_event(e).await,
        }
    }

    async fn handle_proxy_event(&self, event: &crate::shared::infrastructure::events::ProxyEvent) -> Result<()> {
        let ctx = LogContext::new("handlers::proxy");

        match event {
            crate::shared::infrastructure::events::ProxyEvent::Started { addr } => {
                self.logger.info(&ctx, format_args!("Proxy started on {}", addr));
            }
            crate::shared::infrastructure::events::ProxyEvent::Stopped => {
                self.logger.info(&ctx, format_args!("Proxy stopped"));
            }
            crate::shared::infrastructure::events::ProxyEvent::RequestCaptured { id, method, url } => {
                self.logger.debug(&ctx, format_args!("Request captured: {} {} ({})", method, url, id));
                if let Ok(mut view) = self.history_view.try_write() {
                    view.refresh_cache().await;
                }
            }
            crate::shared::infrastructure::events::ProxyEvent::RequestIntercepted { id } => {
                self.logger.info(&ctx, format_args!("Request intercepted: {}", id));
            }
            crate::shared::infrastructure::events::ProxyEvent::InterceptStateChanged { enabled } => {
                self.logger.info(&ctx, format_args!("Intercept state: {}", if *enabled { "enabled" } else { "disabled" }));
                *self.intercept_enabled_cache.write().await = *enabled;
            }
        }

        Ok(())
    }

    async fn handle_terminal_event(&self, event: &crate::shared::infrastructure::events::TerminalEvent) -> Result<()> {
        let ctx = LogContext::new("handlers::terminal");

        match event {
            crate::shared::infrastructure::events::TerminalEvent::Started { shell } => {
                self.logger.info(&ctx, format_args!("Terminal started with {}", shell));
                if let Ok(mut view) = self.terminal_view.try_write() {
                    view.mark_refresh_needed();
                }
            }
            crate::shared::infrastructure::events::TerminalEvent::Stopped => {
                self.logger.info(&ctx, format_args!("Terminal stopped"));
                if let Ok(mut view) = self.terminal_view.try_write() {
                    view.mark_refresh_needed();
                }
            }
        }

        Ok(())
    }

    async fn handle_history_event(&self, event: &crate::shared::infrastructure::events::HistoryEvent) -> Result<()> {
        let ctx = LogContext::new("handlers::history");

        match event {
            crate::shared::infrastructure::events::HistoryEvent::EntryAdded { id } => {
                self.logger.debug(&ctx, format_args!("History entry added: {}", id));
                if let Ok(mut view) = self.history_view.try_write() {
                    view.refresh_cache().await;
                }
            }
            crate::shared::infrastructure::events::HistoryEvent::EntryUpdated { id } => {
                self.logger.debug(&ctx, format_args!("History entry updated: {}", id));
                if let Ok(mut view) = self.history_view.try_write() {
                    view.refresh_cache().await;
                }
            }
            crate::shared::infrastructure::events::HistoryEvent::EntryRemoved { id } => {
                self.logger.debug(&ctx, format_args!("History entry removed: {}", id));
                if let Ok(mut view) = self.history_view.try_write() {
                    view.refresh_cache().await;
                }
            }
            crate::shared::infrastructure::events::HistoryEvent::Cleared => {
                self.logger.info(&ctx, format_args!("History cleared"));
                if let Ok(mut view) = self.history_view.try_write() {
                    view.refresh_cache().await;
                }
            }
        }

        Ok(())
    }
}
