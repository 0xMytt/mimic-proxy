//! 视图模块
//!
//! 所有 TUI 视图的实现

// 重新导出共享的 View trait 和 PanelFocus
pub use crate::shared::infrastructure::view::{View, PanelFocus};

// 各视图实现已迁移到 features/ 目录，此处仅做重导出
pub mod http_renderer;
pub mod layout_utils;

pub use http_renderer::HttpRenderer;

pub use crate::features::history::HistoryView;
pub use crate::features::details::DetailsView;
pub use crate::features::intercept::InterceptView;
pub use crate::features::replay::ReplayView;
pub use crate::features::logs::LogsView;
pub use crate::features::help::HelpView;
pub use crate::features::vim_editor::VimMode;
pub use crate::features::terminal_view::TerminalView;
pub use crate::features::terminal_view::PendingTerminalAction;
