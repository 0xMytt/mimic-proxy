//! 视图 trait 定义
//!
//! 所有 TUI 视图必须实现此 trait

use crossterm::event::KeyEvent;
use ratatui::{Frame, layout::Rect};
use anyhow::Result as AnyhowResult;

/// 视图 trait
///
/// 所有视图必须实现此 trait
pub trait View {
    /// 渲染视图
    fn render(&self, f: &mut Frame, area: Rect);

    /// 处理输入
    fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()>;

    /// 可选：视图名称
    fn name(&self) -> &str {
        "unnamed"
    }

    /// 可选：是否需要焦点
    fn needs_focus(&self) -> bool {
        true
    }

    /// 获取帮助弹窗条目（返回 (按键, 说明) 对）
    fn help_entries(&self) -> Vec<(String, String)> {
        vec![]
    }
}

/// 面板焦点
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelFocus {
    None,
    Request,
    Response,
}
