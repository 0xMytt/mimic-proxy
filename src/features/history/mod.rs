//! 历史记录模块
//!
//! 显示和管理 HTTP 请求历史记录

pub mod service;
pub mod view;
pub mod bypass_modal;

pub use service::{HistoryService, HistoryServiceImpl};
pub use view::HistoryView;
pub use bypass_modal::BypassModal;
