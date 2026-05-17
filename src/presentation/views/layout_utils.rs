//! 布局工具函数
//!
//! 提供视图间共享的布局计算函数

use ratatui::layout::{Constraint, Direction, Layout, Rect};

/// 分割帮助区域（70/30 水平分割）
pub fn split_help_area(area: Rect, show_help: bool) -> (Rect, Option<Rect>) {
    if show_help {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(70), Constraint::Percentage(30)].as_ref())
            .split(area);
        (chunks[0], Some(chunks[1]))
    } else {
        (area, None)
    }
}

/// 分割状态栏区域（底部1行）
pub fn split_status_area(area: Rect) -> (Rect, Rect) {
    let status_area = Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(1),
        width: area.width,
        height: 1.min(area.height),
    };
    let editor_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: area.height.saturating_sub(1),
    };
    (editor_area, status_area)
}

/// 仅获取内容区域（不返回 help 区域）
pub fn help_content_area(area: Rect, show_help: bool) -> Rect {
    if show_help {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(70), Constraint::Percentage(30)].as_ref())
            .split(area);
        chunks[0]
    } else {
        area
    }
}
