//! TUI 表示模块（过渡层）
//!
//! 重新导出 app::app 中的类型，兼容现有导入路径
//! 后续所有代码应直接使用 crate::app::app::*

pub use crate::app::app::{TuiApp, ConfirmDialog, ViewType, run};
