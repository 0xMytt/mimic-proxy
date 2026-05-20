//! 基础设施模块
//!
//! 包含主题、View trait 等跨功能共享的基础设施。
//! 日志、事件、配置、代理等基础功能仍在 src/infrastructure/。

pub mod theme;
pub mod view;
pub mod line_input;

pub use view::{View, PanelFocus};
