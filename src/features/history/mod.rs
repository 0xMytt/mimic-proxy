//! 历史记录模块
//!
//! 显示和管理 HTTP 请求历史记录

pub mod service;
pub mod view;

pub use service::{HistoryService, HistoryServiceImpl};
pub use view::HistoryView;
