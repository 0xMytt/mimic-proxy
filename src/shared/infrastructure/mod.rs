//! 基础设施模块
//!
//! 包含配置、日志、事件、主题等跨功能共享的基础设施

pub mod theme;
pub mod view;

pub mod config;
pub mod events;
pub mod logging;
pub mod proxy_engine;

pub use view::{View, PanelFocus};
