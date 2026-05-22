//! 配置仓储接口和实现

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

}

impl Default for MemoryConfigRepository {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ConfigRepository for MemoryConfigRepository {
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
    async fn test_memory_config_creation() {
        let repo = MemoryConfigRepository::new();
        assert!(!repo.config.lock().unwrap().custom.is_empty());
    }
}
