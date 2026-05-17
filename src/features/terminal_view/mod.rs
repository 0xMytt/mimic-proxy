//! 终端模块
//!
//! 包含终端视图和终端服务

pub mod view;
pub mod service;

pub use view::{TerminalView, TerminalFocus, PendingTerminalAction};
pub use service::{TerminalService, TerminalServiceImpl};
