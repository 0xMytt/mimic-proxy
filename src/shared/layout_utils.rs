//! 布局工具函数
//!
//! 提供视图间共享的布局计算函数

use ratatui::layout::Rect;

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
