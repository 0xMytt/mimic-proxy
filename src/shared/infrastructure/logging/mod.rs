//! 基础设施层 - 日志模块
//!
//! 提供统一的日志接口，所有模块通过此接口记录日志

pub mod logger;
pub mod layer;
pub mod config;
pub mod r#impl;

pub use logger::{Logger, LogLevel, LogContext};
