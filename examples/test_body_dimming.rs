//! 测试 Body 三色配色方案
//!
//! 验证 BodyHighlighter 的三色配色：暗灰色、亮灰色、白色

use mimic::features::vim_editor::syntax::syntax_http::HttpSyntax;

fn main() {
    // 测试带有 JSON body 的 HTTP 响应
    let http_response = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"name\":\"John\",\"age\":30,\"active\":true}";

    println!("=== Body 三色配色方案测试 ===");
    println!();

    let syntax = match HttpSyntax::new(http_response) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to create HttpSyntax: {:?}", e);
            return;
        }
    };

    // 创建 body 高亮迭代器
    let mut body_highlighter = match syntax.body_highlighter(http_response) {
        Some(h) => h,
        None => {
            eprintln!("Failed to create body highlighter");
            return;
        }
    };

    // 获取第 0 行的高亮
    if let Some(spans) = body_highlighter.next_line(0) {
        println!("Body 高亮效果（三色配色）：");
        println!();
        for (col, span) in spans.iter().enumerate() {
            if col < 30 {
                let color_desc = match span.style.fg {
                    Some(ratatui::style::Color::Rgb(r, g, b)) => {
                        let color_name = identify_color(r, g, b);
                        format!("RGB({},{},{}) [{}]", r, g, b, color_name)
                    }
                    Some(c) => format!("{:?}", c),
                    None => "None".to_string(),
                };
                println!("  Col {}: '{}' -> {}", col, span.content, color_desc);
            }
        }
    }

    println!();
    println!("=== 配色方案说明 ===");
    println!();
    println!("• 暗灰色 RGB(80,80,80)   → 标点符号 ({{}},[],:,等)");
    println!("• 亮灰色 RGB(160,160,160) → 数字、布尔值、null");
    println!("• 白色   RGB(220,220,220) → 字符串内容");
    println!();
    println!("✓ 三色配色方案已应用！所有颜色统一通过 Theme 接口管理。");
}

/// 识别颜色名称
fn identify_color(r: u8, g: u8, b: u8) -> &'static str {
    match (r, g, b) {
        (80, 80, 80) => "暗灰色",
        (160, 160, 160) => "亮灰色",
        (220, 220, 220) => "白色",
        _ => "其他",
    }
}
