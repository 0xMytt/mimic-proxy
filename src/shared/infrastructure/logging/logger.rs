//! 统一日志接口
//!
//! 所有模块应该通过此接口记录日志，而不是直接使用 tracing

use std::fmt;

/// 日志级别
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LogLevel::Trace => write!(f, "TRACE"),
            LogLevel::Debug => write!(f, "DEBUG"),
            LogLevel::Info => write!(f, "INFO"),
            LogLevel::Warn => write!(f, "WARN"),
            LogLevel::Error => write!(f, "ERROR"),
        }
    }
}

impl From<tracing::Level> for LogLevel {
    fn from(level: tracing::Level) -> Self {
        match level {
            tracing::Level::TRACE => LogLevel::Trace,
            tracing::Level::DEBUG => LogLevel::Debug,
            tracing::Level::INFO => LogLevel::Info,
            tracing::Level::WARN => LogLevel::Warn,
            tracing::Level::ERROR => LogLevel::Error,
        }
    }
}

/// 日志上下文信息
#[derive(Debug, Clone)]
pub struct LogContext {
    pub module: String,
}

impl LogContext {
    /// 从模块路径创建上下文
    pub fn from_module(module: &str) -> Self {
        Self {
            module: module.to_string(),
        }
    }

    /// 简化的创建方法
    pub fn new(module: &str) -> Self {
        Self {
            module: module.to_string(),
        }
    }

}

/// 统一日志接口
///
/// # 示例
///
/// ```rust
/// logger.trace(&ctx, "Connecting to {}", addr);
/// logger.info(&ctx, "Connection established");
/// logger.error(&ctx, "Connection failed: {}", err);
/// ```
pub trait Logger: Send + Sync {
    /// 记录 TRACE 级别日志
    fn trace(&self, ctx: &LogContext, message: fmt::Arguments<'_>);

    /// 记录 DEBUG 级别日志
    fn debug(&self, ctx: &LogContext, message: fmt::Arguments<'_>);

    /// 记录 INFO 级别日志
    fn info(&self, ctx: &LogContext, message: fmt::Arguments<'_>);

    /// 记录 WARN 级别日志
    fn warn(&self, ctx: &LogContext, message: fmt::Arguments<'_>);

    /// 记录 ERROR 级别日志
    fn error(&self, ctx: &LogContext, message: fmt::Arguments<'_>);

    /// 检查是否启用某个日志级别
    fn is_enabled(&self, level: LogLevel) -> bool;
}


