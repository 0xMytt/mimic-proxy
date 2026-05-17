//! 配置仓储接口和实现

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// 代理服务器地址
    pub proxy_addr: String,
    /// 代理服务器端口
    pub proxy_port: u16,
    /// 默认拦截状态
    pub intercept_enabled: bool,
    /// 历史记录最大数量
    pub max_history_entries: usize,
    /// 日志最大数量
    pub max_log_entries: usize,
    /// 自定义配置
    #[serde(flatten)]
    pub custom: HashMap<String, String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut custom = HashMap::new();
        custom.insert("theme".to_string(), "default".to_string());

        Self {
            proxy_addr: "127.0.0.1".to_string(),
            proxy_port: 18080,
            intercept_enabled: false,
            max_history_entries: 1000,
            max_log_entries: 500,
            custom,
        }
    }
}

/// 配置仓储接口
#[async_trait]
pub trait ConfigRepository: Send + Sync {
    /// 加载配置
    async fn load(&self) -> Result<AppConfig>;

    /// 保存配置
    async fn save(&self, config: &AppConfig) -> Result<()>;

    /// 获取配置值
    async fn get_value(&self, key: &str) -> Result<Option<String>>;

    /// 设置配置值
    async fn set_value(&self, key: &str, value: &str) -> Result<()>;

    /// 重置为默认配置
    async fn reset(&self) -> Result<()>;
}

/// 内存配置仓储实现
pub struct MemoryConfigRepository {
    config: Arc<Mutex<AppConfig>>,
}

impl MemoryConfigRepository {
    /// 创建新的内存配置仓储
    pub fn new() -> Self {
        Self {
            config: Arc::new(Mutex::new(AppConfig::default())),
        }
    }

    /// 使用初始配置创建
    pub fn with_config(config: AppConfig) -> Self {
        Self {
            config: Arc::new(Mutex::new(config)),
        }
    }
}

impl Default for MemoryConfigRepository {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ConfigRepository for MemoryConfigRepository {
    async fn load(&self) -> Result<AppConfig> {
        let config = self.config.lock().unwrap();
        Ok(config.clone())
    }

    async fn save(&self, config: &AppConfig) -> Result<()> {
        let mut stored_config = self.config.lock().unwrap();
        *stored_config = config.clone();
        Ok(())
    }

    async fn get_value(&self, key: &str) -> Result<Option<String>> {
        let config = self.config.lock().unwrap();
        Ok(config.custom.get(key).cloned())
    }

    async fn set_value(&self, key: &str, value: &str) -> Result<()> {
        let mut config = self.config.lock().unwrap();
        config.custom.insert(key.to_string(), value.to_string());
        Ok(())
    }

    async fn reset(&self) -> Result<()> {
        let mut config = self.config.lock().unwrap();
        *config = AppConfig::default();
        Ok(())
    }
}

impl Clone for MemoryConfigRepository {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_memory_config() {
        let repo = MemoryConfigRepository::new();

        // Test get/set
        repo.set_value("test_key", "test_value").await.unwrap();
        let value = repo.get_value("test_key").await.unwrap();

        assert_eq!(value, Some("test_value".to_string()));

        // Test reset
        repo.reset().await.unwrap();
        let value = repo.get_value("test_key").await.unwrap();

        assert_eq!(value, None);
    }

    #[tokio::test]
    async fn test_config_load_save() {
        let repo = MemoryConfigRepository::new();

        let mut config = AppConfig::default();
        config.proxy_port = 9999;

        repo.save(&config).await.unwrap();

        let loaded = repo.load().await.unwrap();
        assert_eq!(loaded.proxy_port, 9999);
    }
}
