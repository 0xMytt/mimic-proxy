//! 日志配置

use serde::{Deserialize, Serialize};

/// 日志配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogConfig {
    /// 日志级别
    pub level: String,
    /// 最大日志条目数
    pub max_entries: usize,
    /// 是否输出到文件
    pub file_output: bool,
    /// 日志文件路径
    pub log_file_path: String,
    /// 是否输出到 TUI
    pub tui_output: bool,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: "INFO".to_string(),
            max_entries: 1000,
            file_output: false,
            log_file_path: "mimic.log".to_string(),
            tui_output: true,
        }
    }
}


