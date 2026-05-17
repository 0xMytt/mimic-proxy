//! Hex 视图渲染
//!
//! 支持光标高亮、header 区域黄色标注、自动滚动

use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::shared::infrastructure::theme::THEME;

/// 计算 hex 光标所在行号
pub fn hex_cursor_row(cursor: usize) -> usize {
    cursor / 16
}

/// 格式化十六进制转储
pub fn format_hex_dump(data: &[u8], cursor: Option<usize>, header_end: usize) -> Vec<Line<'static>> {
    let mut lines = vec![];
    if data.is_empty() {
        return lines;
    }

    let row_count = (data.len() + 15) / 16;

    let clamped = cursor.map(|c| std::cmp::min(c, data.len().saturating_sub(1)));

    for row in 0..row_count {
        let start = row * 16;
        let end = std::cmp::min(start + 16, data.len());
        let row_data = &data[start..end];

        let mut spans = vec![
            Span::styled(
                format!("{:08x}  ", start),
                THEME.hex_offset,
            ),
        ];

        for (col, &byte) in row_data.iter().enumerate() {
            let byte_idx = start + col;
            if col > 0 && col % 8 == 0 {
                spans.push(Span::raw(" "));
            }

            let is_cursor = clamped.map_or(false, |c| c == byte_idx);
            let is_header = byte_idx < header_end;
            let style = if is_cursor {
                if is_header { THEME.hex_cursor_header } else { THEME.hex_cursor_body }
            } else if is_header {
                THEME.hex_header
            } else {
                THEME.hex_byte
            };
            spans.push(Span::styled(
                format!("{:02x}", byte),
                style,
            ));
            spans.push(Span::raw(" "));
        }

        let remaining = 16 - row_data.len();
        for i in 0..remaining {
            if i > 0 && (row_data.len() + i) % 8 == 0 {
                spans.push(Span::raw(" "));
            }
            spans.push(Span::raw("   "));
        }

        spans.push(Span::raw(" "));
        for (col, &byte) in row_data.iter().enumerate() {
            let byte_idx = start + col;
            let is_cursor = clamped.map_or(false, |c| c == byte_idx);

            let printable = byte.is_ascii_graphic();
            let ch = if printable {
                (byte as char).to_string()
            } else {
                "·".to_string()
            };
            let style = if is_cursor {
                THEME.hex_ascii_cursor
            } else if printable {
                THEME.hex_ascii
            } else {
                THEME.hex_ascii_dot
            };
            spans.push(Span::styled(ch, style));
        }

        lines.push(Line::from(spans));
    }

    lines
}

/// 渲染 hex 面板（含光标 + 自动滚动）
pub fn render_hex_panel(
    f: &mut Frame,
    area: Rect,
    data: &[u8],
    cursor: usize,
    header_end: usize,
    block: Block<'static>,
) {
    let visible_height = area.height.saturating_sub(2) as usize;
    let lines = format_hex_dump(data, Some(cursor), header_end);

    let cursor_row = if data.is_empty() {
        0
    } else {
        std::cmp::min(hex_cursor_row(cursor), (data.len() + 15) / 16)
    };

    let scroll_row = if visible_height > 0 && cursor_row >= visible_height / 2 {
        cursor_row - visible_height / 2
    } else {
        0
    };

    let paragraph = Paragraph::new(lines)
        .block(block)
        .scroll((scroll_row as u16, 0));
    f.render_widget(paragraph, area);
}
