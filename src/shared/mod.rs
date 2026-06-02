//! 共享模块
//!
//! 包含跨功能共享的模型、基础设施、仓储等

pub mod empty_state;
pub mod infrastructure;
pub mod models;
pub mod repository;
pub mod http_utils;
pub mod layout_utils;

pub use infrastructure::{View, PanelFocus};
pub use http_utils::renderer::HttpRenderer;

/// Hex/HTTP 显示模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    Http,
    Hex,
}
