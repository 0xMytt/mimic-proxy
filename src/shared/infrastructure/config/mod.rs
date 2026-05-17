//! 配置管理模块
//!
//! 提供应用程序配置的加载和管理功能

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

/// 日志配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogConfig {
    /// 最大日志条目数
    pub max_entries: usize,
    /// 是否输出到 TUI
    pub tui_output: bool,
    /// 日志文件路径
    pub log_file: Option<String>,
    /// 最小日志级别
    pub min_level: String,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            max_entries: 500,
            tui_output: true,
            log_file: None,
            min_level: "info".to_string(),
        }
    }
}

/// 代理配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyConfig {
    /// 监听地址
    pub addr: String,
    /// 监听端口
    pub port: u16,
    /// 默认启用拦截
    pub intercept_enabled: bool,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            addr: "127.0.0.1".to_string(),
            port: 18080,
            intercept_enabled: false,
        }
    }
}

/// 终端配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalConfig {
    /// 默认 shell
    pub default_shell: Option<String>,
    /// 终端字体大小（用于 TUI 渲染）
    pub font_size: u8,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            default_shell: None,
            font_size: 14,
        }
    }
}

/// 应用程序完整配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// 日志配置
    pub log: LogConfig,
    /// 代理配置
    pub proxy: ProxyConfig,
    /// 终端配置
    pub terminal: TerminalConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            log: LogConfig::default(),
            proxy: ProxyConfig::default(),
            terminal: TerminalConfig::default(),
        }
    }
}

impl AppConfig {
    /// 从文件加载配置
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: Self = serde_json::from_str(&content)?;
        Ok(config)
    }

    /// 保存配置到文件
    pub fn to_file<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let content = serde_json::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

}

/// 配置管理器
pub struct ConfigManager {
    config: Arc<tokio::sync::RwLock<AppConfig>>,
}

impl ConfigManager {
    /// 创建新的配置管理器
    pub fn new(config: AppConfig) -> Self {
        Self {
            config: Arc::new(tokio::sync::RwLock::new(config)),
        }
    }

    /// 从默认配置创建
    pub fn default_config() -> Self {
        Self::new(AppConfig::default())
    }

}

impl Clone for ConfigManager {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_default() {
        let config = AppConfig::default();
        assert_eq!(config.proxy.port, 18080);
        assert_eq!(config.log.max_entries, 500);
    }

    #[test]
    fn test_config_serialize() {
        let config = AppConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("18080"));
    }

    #[test]
    fn test_config_deserialize() {
        let json = r#"{
            "log": {"max_entries": 100, "tui_output": true, "log_file": null, "min_level": "debug"},
            "proxy": {"addr": "0.0.0.0", "port": 9090, "intercept_enabled": true},
            "terminal": {"default_shell": "bash", "font_size": 16}
        }"#;

        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.proxy.port, 9090);
        assert_eq!(config.terminal.font_size, 16);
    }

    #[test]
    fn test_config_manager_creation() {
        let manager = ConfigManager::default_config();
        let manager2 = ConfigManager::new(AppConfig::default());
        // both creation paths should succeed
        assert!(true);
    }
}
