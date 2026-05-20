//! 测试增量式 body 高亮
//!
//! 验证 BodyHighlighter 的按需计算功能

use mimic::features::vim_editor::syntax::syntax_http::HttpSyntax;

fn main() {
    // 测试带有 JSON body 的 HTTP 响应
    let http_response = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 27\r\n\r\n{\"name\":\"John\",\"age\":30}";

    println!("=== 增量式 Body 高亮测试 ===");
    println!("HTTP Response: {} bytes", http_response.len());
    println!();

    let syntax = match HttpSyntax::new(http_response) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to create HttpSyntax: {:?}", e);
            return;
        }
    };

    println!("HttpSyntax created successfully");
    println!("Headers end at: {}", syntax.headers_end());
    println!("Content-Type: {:?}", syntax.content_type(http_response));
    println!();

    // 创建 body 高亮迭代器
    let mut body_highlighter = match syntax.body_highlighter(http_response) {
        Some(h) => h,
        None => {
            eprintln!("Failed to create body highlighter");
            return;
        }
    };

    println!("BodyHighlighter created");
    println!("Body line count: {}", body_highlighter.line_count());
    println!();

    // 测试：只请求第 0 行的高亮
    println!("--- 只请求第 0 行 ---");
    if let Some(spans) = body_highlighter.next_line(0) {
        println!("Line 0: {} spans", spans.len());
        for (col, span) in spans.iter().enumerate() {
            if col < 15 {  // 只显示前 15 个字符
                println!("  Col {}: '{}' style={:?}", col, span.content, span.style);
            }
        }
    }
    println!();

    // 测试：再次请求第 0 行（应该从缓存返回）
    println!("--- 再次请求第 0 行（缓存测试） ---");
    if let Some(spans) = body_highlighter.next_line(0) {
        println!("Line 0 (cached): {} spans", spans.len());
    }
    println!();

    // 测试：请求不存在的行
    println!("--- 请求不存在的行 ---");
    match body_highlighter.next_line(999) {
        Some(_) => println!("ERROR: Should return None for non-existent line"),
        None => println!("Correctly returned None for line 999"),
    }
    println!();

    // 测试：多行 JSON body
    println!("=== 多行 JSON 测试 ===");
    let multi_line_json = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"users\":[\n  {\"name\":\"Alice\",\"age\":25},\n  {\"name\":\"Bob\",\"age\":30}\n]}";

    let syntax2 = HttpSyntax::new(multi_line_json).unwrap();
    let mut body_highlighter2 = syntax2.body_highlighter(multi_line_json).unwrap();

    println!("Body has {} lines", body_highlighter2.line_count());
    for i in 0..body_highlighter2.line_count() {
        if let Some(spans) = body_highlighter2.next_line(i) {
            let line_text: String = spans.iter().map(|s| s.content.clone().into_owned()).collect();
            println!("Line {}: '{}' ({} spans)", i, line_text, spans.len());
        }
    }

    println!();
    println!("=== 测试完成 ===");
}
