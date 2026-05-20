use mimic::features::vim_editor::syntax::xml;

fn main() {
    // 测试 HTML
    let html_body = r#"<!DOCTYPE html><!--STATUS OK-->
<html>
<body>
    <div class="test">Content</div>
</body>
</html>"#;

    println!("=== HTML 解析测试 ===");
    let lines = xml::highlight(html_body);
    for (i, line) in lines.iter().enumerate() {
        println!("行 {}: {} 个 spans", i, line.spans.len());
        for (j, span) in line.spans.iter().take(3).enumerate() {
            println!("  Span {}: content='{}', style={:?}", j, span.content, span.style);
        }
    }

    // 测试 XML
    let xml_body = r#"<?xml version="1.0" encoding="UTF-8"?>
<root>
    <child id="1" name="test">Content</child>
</root>"#;

    println!("\n=== XML 解析测试 ===");
    let lines = xml::highlight(xml_body);
    for (i, line) in lines.iter().enumerate() {
        println!("行 {}: {} 个 spans", i, line.spans.len());
        for (j, span) in line.spans.iter().take(3).enumerate() {
            println!("  Span {}: content='{}', style={:?}", j, span.content, span.style);
        }
    }
}
