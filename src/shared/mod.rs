//! 共享模块
//!
//! 包含跨功能共享的模型、基础设施、仓储等

pub mod infrastructure;
pub mod models;
pub mod repository;
pub mod http_utils;
pub mod layout_utils;

pub use infrastructure::{View, PanelFocus};
pub use http_utils::renderer::HttpRenderer;
