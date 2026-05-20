// 测试 XML 解析问题
use mimic::features::vim_editor::syntax::syntax_http::BodyHighlighter;

fn main() {
    // 测试 XML 解析
    let xml_body = r#"<?xml version="1.0" encoding="UTF-8"?>
<root>
    <child id="1" name="test">Content</child>
    <self-closing attr="value"/>
</root>"#;

    let http_response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\n\r\n{}", xml_body);

    println!("=== XML 解析测试 ===");
    println!("Body:\n{}", xml_body);
    println!("\nHTTP Response:\n{}", http_response);

    // 创建 BodyHighlighter
    let mut highlighter = BodyHighlighter::new("application/xml", &xml_body);

    println!("\n--- 逐行高亮测试 ---");

    for (i, line) in xml_body.lines().enumerate() {
        if let Some(spans) = highlighter.next_line(i) {
            println!("行 {}: {} 个 spans", i, spans.len());

            // 打印前 5 个 span 的详细信息
            for (j, span) in spans.iter().take(5).enumerate() {
                println!("  Span {}: content='{}', style={:?}", j, span.content, span.style);
            }

            if spans.len() > 5 {
                println!("  ... 还有 {} 个 spans", spans.len() - 5);
            }
        } else {
            println!("行 {}: None", i);
        }
    }

    println!("\n=== 测试完成 ===");
}
