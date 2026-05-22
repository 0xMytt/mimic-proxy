//! 历史记录仓储接口和实现

use anyhow::Result;
use async_trait::async_trait;
use crate::shared::models::{HistoryEntry, HistoryFilter};
use std::sync::Arc;
use tokio::sync::Mutex;

/// 历史记录仓储接口
#[async_trait]
pub trait HistoryRepository: Send + Sync {
    /// 保存条目
    async fn save(&self, entry: &HistoryEntry) -> Result<()>;

    /// 根据 ID 获取条目
    async fn get(&self, id: &str) -> Result<Option<HistoryEntry>>;

    /// 根据索引获取条目
    async fn get_at(&self, index: usize) -> Result<Option<HistoryEntry>>;

    /// 获取所有条目
    async fn list(&self) -> Result<Vec<HistoryEntry>>;

    /// 根据过滤器获取条目
    async fn list_filtered(&self, filter: &HistoryFilter) -> Result<Vec<HistoryEntry>>;

    /// 更新条目
    async fn update(&self, entry: &HistoryEntry) -> Result<()>;

    /// 更新条目的状态码
    async fn update_status(&self, id: String, status: u16) -> Result<()>;

    /// 标记条目为被丢弃
    async fn mark_dropped(&self, id: String) -> Result<()>;

    /// 删除条目
    async fn remove(&self, id: &str) -> Result<bool>;

    /// 清空所有条目
    async fn clear(&self) -> Result<()>;

    /// 获取条目数量
    async fn len(&self) -> Result<usize>;

    /// 判断是否为空
    async fn is_empty(&self) -> Result<bool>;
}

/// 内存历史记录仓储实现
pub struct MemoryHistoryRepository {
    entries: Arc<Mutex<Vec<HistoryEntry>>>,
    max_entries: usize,
    next_seq_id: Arc<Mutex<usize>>,
}

impl MemoryHistoryRepository {
    /// 创建新的内存仓储
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Arc::new(Mutex::new(Vec::with_capacity(max_entries))),
            max_entries,
            next_seq_id: Arc::new(Mutex::new(1)),
        }
    }

    /// 添加条目（内部方法）
    async fn add_entry(&self, entry: HistoryEntry) {
        let mut entries = self.entries.lock().await;
        let mut next_seq_id = self.next_seq_id.lock().await;

        // 分配序列ID
        let mut entry = entry;
        entry.seq_id = *next_seq_id;
        *next_seq_id += 1;

        entries.push(entry);

        // 保持最大数量限制
        if entries.len() > self.max_entries {
            entries.remove(0);
        }
    }
}

#[async_trait]
impl HistoryRepository for MemoryHistoryRepository {
    async fn save(&self, entry: &HistoryEntry) -> Result<()> {
        self.add_entry(entry.clone()).await;
        Ok(())
    }

    async fn get(&self, id: &str) -> Result<Option<HistoryEntry>> {
        let entries = self.entries.lock().await;
        Ok(entries.iter().find(|e| e.id == id).cloned())
    }

    async fn get_at(&self, index: usize) -> Result<Option<HistoryEntry>> {
        let entries = self.entries.lock().await;
        Ok(entries.get(index).cloned())
    }

    async fn list(&self) -> Result<Vec<HistoryEntry>> {
        let entries = self.entries.lock().await;
        Ok(entries.clone())
    }

    async fn list_filtered(&self, filter: &HistoryFilter) -> Result<Vec<HistoryEntry>> {
        let entries = self.entries.lock().await;
        Ok(entries.iter()
            .filter(|e| filter.matches(e))
            .cloned()
            .collect())
    }

    async fn update(&self, entry: &HistoryEntry) -> Result<()> {
        let mut entries = self.entries.lock().await;
        if let Some(pos) = entries.iter().position(|e| e.id == entry.id) {
            entries[pos] = entry.clone();
            Ok(())
        } else {
            Err(anyhow::anyhow!("Entry not found: {}", entry.id))
        }
    }

    async fn update_status(&self, id: String, status: u16) -> Result<()> {
        let mut entries = self.entries.lock().await;
        if let Some(entry) = entries.iter_mut().find(|e| e.id == id) {
            entry.status = Some(status);
            Ok(())
        } else {
            Err(anyhow::anyhow!("Entry not found: {}", id))
        }
    }

    async fn mark_dropped(&self, id: String) -> Result<()> {
        let mut entries = self.entries.lock().await;
        if let Some(entry) = entries.iter_mut().find(|e| e.id == id) {
            entry.dropped = true;
            Ok(())
        } else {
            Err(anyhow::anyhow!("Entry not found: {}", id))
        }
    }

    async fn remove(&self, id: &str) -> Result<bool> {
        let mut entries = self.entries.lock().await;
        if let Some(pos) = entries.iter().position(|e| e.id == id) {
            entries.remove(pos);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    async fn clear(&self) -> Result<()> {
        let mut entries = self.entries.lock().await;
        entries.clear();
        // 重置序列ID计数
        let mut next_seq_id = self.next_seq_id.lock().await;
        *next_seq_id = 1;
        Ok(())
    }

    async fn len(&self) -> Result<usize> {
        let entries = self.entries.lock().await;
        Ok(entries.len())
    }

    async fn is_empty(&self) -> Result<bool> {
        let entries = self.entries.lock().await;
        Ok(entries.is_empty())
    }
}

impl Clone for MemoryHistoryRepository {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            max_entries: self.max_entries,
            next_seq_id: self.next_seq_id.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_save_and_get() {
        let repo = MemoryHistoryRepository::new(100);
        let entry = HistoryEntry::new("1".to_string(), "GET".to_string(), "https://example.com".to_string());

        repo.save(&entry).await.unwrap();
        let retrieved = repo.get("1").await.unwrap();

        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().id, "1");
    }

    #[tokio::test]
    async fn test_list() {
        let repo = MemoryHistoryRepository::new(100);

        let entry1 = HistoryEntry::new("1".to_string(), "GET".to_string(), "https://example.com".to_string());
        let entry2 = HistoryEntry::new("2".to_string(), "POST".to_string(), "https://example.com/api".to_string());

        repo.save(&entry1).await.unwrap();
        repo.save(&entry2).await.unwrap();

        let entries = repo.list().await.unwrap();
        assert_eq!(entries.len(), 2);
    }

    #[tokio::test]
    async fn test_filter() {
        let repo = MemoryHistoryRepository::new(100);

        let entry1 = HistoryEntry::new("1".to_string(), "GET".to_string(), "https://example.com".to_string());
        let entry2 = HistoryEntry::new("2".to_string(), "POST".to_string(), "https://example.com/api".to_string());

        repo.save(&entry1).await.unwrap();
        repo.save(&entry2).await.unwrap();

        let mut filter = HistoryFilter::default();
        filter.method = Some("GET".to_string());
        let entries = repo.list_filtered(&filter).await.unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].method, "GET");
    }

    #[tokio::test]
    async fn test_max_entries() {
        let repo = MemoryHistoryRepository::new(2);

        let entry1 = HistoryEntry::new("1".to_string(), "GET".to_string(), "https://example.com/1".to_string());
        let entry2 = HistoryEntry::new("2".to_string(), "GET".to_string(), "https://example.com/2".to_string());
        let entry3 = HistoryEntry::new("3".to_string(), "GET".to_string(), "https://example.com/3".to_string());

        repo.save(&entry1).await.unwrap();
        repo.save(&entry2).await.unwrap();
        repo.save(&entry3).await.unwrap();

        assert_eq!(repo.len().await.unwrap(), 2);
        assert!(repo.get("1").await.unwrap().is_none()); // First entry should be removed
        assert!(repo.get("3").await.unwrap().is_some()); // Last entry should exist
    }
}
