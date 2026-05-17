//! 事件总线
//!
//! 提供应用程序内各模块间的事件通信机制

use anyhow::Result;
use tokio::sync::broadcast;

/// 应用事件类型
#[derive(Debug, Clone)]
pub enum AppEvent {
    Proxy(ProxyEvent),
    Terminal(TerminalEvent),
    History(HistoryEvent),
}

/// 代理事件
#[derive(Debug, Clone)]
pub enum ProxyEvent {
    Started { addr: String },
    Stopped,
    RequestCaptured { id: String, method: String, url: String },
    RequestIntercepted { id: String },
    InterceptStateChanged { enabled: bool },
}

/// 终端事件
#[derive(Debug, Clone)]
pub enum TerminalEvent {
    Started { shell: String },
    Stopped,
}

/// 历史记录事件
#[derive(Debug, Clone)]
pub enum HistoryEvent {
    EntryAdded { id: String },
    EntryUpdated { id: String },
    EntryRemoved { id: String },
    Cleared,
}

/// 事件总线
pub struct EventBus {
    sender: broadcast::Sender<AppEvent>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self { sender }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.sender.subscribe()
    }

    pub fn publish(&self, event: AppEvent) -> Result<()> {
        self.sender.send(event)
            .map_err(|_| anyhow::anyhow!("Failed to publish event: no receivers"))?;
        Ok(())
    }
}

impl Clone for EventBus {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
        }
    }
}
