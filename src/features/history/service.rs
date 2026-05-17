//! 历史记录服务
//!
//! 负责历史记录管理的业务逻辑

use anyhow::Result;
use async_trait::async_trait;
use std::sync::Arc;
use crate::infrastructure::{Logger, LogContext, EventBus, AppEvent};
use crate::models::{HistoryEntry, HistoryFilter};
use crate::repository::HistoryRepository;

/// 历史记录服务接口
#[async_trait]
pub trait HistoryService: Send + Sync {
    /// 添加条目
    async fn add(&self, entry: HistoryEntry) -> Result<()>;

    /// 根据 ID 获取条目
    async fn get(&self, id: &str) -> Result<Option<HistoryEntry>>;

    /// 获取所有条目
    async fn list(&self) -> Result<Vec<HistoryEntry>>;

    /// 根据过滤器获取条目
    async fn list_filtered(&self, filter: &HistoryFilter) -> Result<Vec<HistoryEntry>>;

    /// 更新条目
    async fn update(&self, entry: &HistoryEntry) -> Result<()>;

    /// 删除条目
    async fn remove(&self, id: &str) -> Result<bool>;

    /// 清空历史
    async fn clear(&self) -> Result<()>;

    /// 获取条目数量
    async fn len(&self) -> Result<usize>;

    /// 判断是否为空
    async fn is_empty(&self) -> Result<bool>;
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
    async fn add(&self, entry: HistoryEntry) -> Result<()> {
        let ctx = LogContext::new("services::history");
        let id = entry.id.clone();

        self.logger.debug(&ctx, format_args!("Adding history entry: {}", id));

        self.repository.save(&entry).await?;

        // 发布添加事件
        let _ = self.event_bus.publish(AppEvent::History(
            crate::infrastructure::events::HistoryEvent::EntryAdded { id }
        ));

        Ok(())
    }

    async fn get(&self, id: &str) -> Result<Option<HistoryEntry>> {
        let ctx = LogContext::new("services::history");

        self.logger.trace(&ctx, format_args!("Getting history entry: {}", id));

        self.repository.get(id).await
    }

    async fn list(&self) -> Result<Vec<HistoryEntry>> {
        let ctx = LogContext::new("services::history");

        self.logger.trace(&ctx, format_args!("Listing all history entries"));

        self.repository.list().await
    }

    async fn list_filtered(&self, filter: &HistoryFilter) -> Result<Vec<HistoryEntry>> {
        let ctx = LogContext::new("services::history");

        self.logger.debug(&ctx, format_args!("Listing filtered history entries"));

        self.repository.list_filtered(filter).await
    }

    async fn update(&self, entry: &HistoryEntry) -> Result<()> {
        let ctx = LogContext::new("services::history");
        let id = entry.id.clone();

        self.logger.debug(&ctx, format_args!("Updating history entry: {}", id));

        self.repository.update(entry).await?;

        // 发布更新事件
        let _ = self.event_bus.publish(AppEvent::History(
            crate::infrastructure::events::HistoryEvent::EntryUpdated { id }
        ));

        Ok(())
    }

    async fn remove(&self, id: &str) -> Result<bool> {
        let ctx = LogContext::new("services::history");

        self.logger.info(&ctx, format_args!("Removing history entry: {}", id));

        let removed = self.repository.remove(id).await?;

        if removed {
            // 发布删除事件
            let _ = self.event_bus.publish(AppEvent::History(
                crate::infrastructure::events::HistoryEvent::EntryRemoved { id: id.to_string() }
            ));
        }

        Ok(removed)
    }

    async fn clear(&self) -> Result<()> {
        let ctx = LogContext::new("services::history");

        self.logger.info(&ctx, format_args!("Clearing all history entries"));

        self.repository.clear().await?;

        // 发布清空事件
        let _ = self.event_bus.publish(AppEvent::History(
            crate::infrastructure::events::HistoryEvent::Cleared
        ));

        Ok(())
    }

    async fn len(&self) -> Result<usize> {
        self.repository.len().await
    }

    async fn is_empty(&self) -> Result<bool> {
        self.repository.is_empty().await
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
