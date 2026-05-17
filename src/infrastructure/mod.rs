//! 基础设施层
//!
//! 提供跨层的通用功能：日志、事件、配置、代理等

pub mod logging;
pub mod events;
pub mod config;
pub mod proxy;

pub use logging::{Logger, LogContext};
pub use events::{AppEvent, EventBus};
