//! 事件总线
//!
//! 提供应用程序内各模块间的事件通信机制

use anyhow::Result;
use tokio::sync::broadcast;

pub mod types;

pub use types::{AppEvent, ProxyEvent, TerminalEvent, HistoryEvent, HelpEvent};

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
