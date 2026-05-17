//! 表示层 (Presentation Layer)
//!
//! 负责 UI 显示、用户输入处理、事件转发
//!
//! 职责：
//! - UI 渲染
//! - 用户输入处理
//! - 视图切换
//! - 事件分发到业务逻辑层
//!
//! 不包含：
//! - 业务逻辑
//! - 数据持久化

pub mod tui;
pub mod events;
pub mod leader;
pub mod views;
pub mod handlers;

pub use tui::*;
