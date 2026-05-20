use mimic::features::vim_editor::syntax::syntax_http::HttpSyntax;
use mimic::features::vim_editor::syntax;

fn main() {
    // 测试带有 JSON body 的 HTTP 响应
    let code = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 27\r\n\r\n{\"name\":\"John\",\"age\":30}";

    println!("=== Body 高亮测试 ===");
    println!("Source: {} bytes", code.len());
    println!();

    let syntax = match HttpSyntax::new(code) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to create HttpSyntax: {:?}", e);
            return;
        }
    };

    println!("HttpSyntax created successfully");
    println!("Headers end at: {}", syntax.headers_end());
    println!();

    // 提取 body 内容
    let body_source = &code[syntax.headers_end()..];
    println!("Body content: {:?}", body_source);
    println!();

    // 对 body 进行高亮
    let content_type = "application/json";
    println!("Content-Type: {}", content_type);
    println!();

    let body_highlights = syntax::highlight_body_cached(content_type, body_source);

    println!("Body highlights ({} lines):", body_highlights.len());
    for (line_idx, spans) in body_highlights.iter() {
        println!("Line {}: {} spans", line_idx, spans.len());
        for (col, span) in spans.iter().enumerate() {
            if col < 20 {  // 只显示前20个字符
                println!("  Col {}: {:?} style={:?}", col, span.content, span.style);
            }
        }
    }
}
