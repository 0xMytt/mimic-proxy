//! 历史记录服务
//!
//! 负责历史记录管理的业务逻辑

use anyhow::Result;
use async_trait::async_trait;
use std::sync::Arc;
use crate::shared::infrastructure::{Logger, LogContext, EventBus, AppEvent};
use crate::shared::models::HistoryEntry;
use crate::shared::repository::HistoryRepository;

/// 历史记录服务接口
#[async_trait]
pub trait HistoryService: Send + Sync {
    /// 获取所有条目
    async fn list(&self) -> Result<Vec<HistoryEntry>>;

    /// 根据 ID 获取条目
    async fn get(&self, id: &str) -> Result<Option<HistoryEntry>>;

    /// 清空历史
    async fn clear(&self) -> Result<()>;

    /// 获取条目数量
    async fn len(&self) -> Result<usize>;
}

/// 历史记录服务实现
pub struct HistoryServiceImpl {
    logger: Arc<dyn Logger>,
    event_bus: EventBus,
    repository: Arc<dyn HistoryRepository>,
}

impl HistoryServiceImpl {
    /// 创建新的历史记录服务
    pub fn new(
        logger: Arc<dyn Logger>,
        event_bus: EventBus,
        repository: Arc<dyn HistoryRepository>,
    ) -> Self {
        Self {
            logger,
            event_bus,
            repository,
        }
    }
}

#[async_trait]
impl HistoryService for HistoryServiceImpl {
    async fn list(&self) -> Result<Vec<HistoryEntry>> {
        let ctx = LogContext::new("services::history");

        self.logger.trace(&ctx, format_args!("Listing all history entries"));

        self.repository.list().await
    }

    async fn get(&self, id: &str) -> Result<Option<HistoryEntry>> {
        let ctx = LogContext::new("services::history");

        self.logger.trace(&ctx, format_args!("Getting history entry: {}", id));

        self.repository.get(id).await
    }

    async fn clear(&self) -> Result<()> {
        let ctx = LogContext::new("services::history");

        self.logger.info(&ctx, format_args!("Clearing all history entries"));

        self.repository.clear().await?;

        // 发布清空事件
        let _ = self.event_bus.publish(AppEvent::History(
            crate::shared::infrastructure::events::HistoryEvent::Cleared
        ));

        Ok(())
    }

    async fn len(&self) -> Result<usize> {
        self.repository.len().await
    }
}

impl Clone for HistoryServiceImpl {
    fn clone(&self) -> Self {
        Self {
            logger: self.logger.clone(),
            event_bus: self.event_bus.clone(),
            repository: self.repository.clone(),
        }
    }
}
