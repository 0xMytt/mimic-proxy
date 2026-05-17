//! 业务逻辑层（过渡层）
//!
//! 逐步废弃，优先使用 features/ 的直接路径

pub use crate::features::terminal_view::{TerminalService, TerminalServiceImpl};
pub use crate::features::vim_editor::{VimEditor, VimMode};
pub use crate::features::proxy::{ProxyService, ProxyServiceImpl};
pub use crate::features::proxy::{InterceptQueue, InterceptAction, InterceptedRequest};
pub use crate::features::history::{HistoryService, HistoryServiceImpl};
