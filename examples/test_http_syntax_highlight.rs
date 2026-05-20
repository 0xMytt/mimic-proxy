use mimic::features::vim_editor::syntax::syntax_http::HttpSyntax;

fn main() {
    // 测试 HTTP 响应
    let code = "HTTP/1.1 200 OK\r\nDate: Wed, 21 Oct 2015 07:28:00 GMT\r\nContent-Type: text/html\r\nContent-Length: 2654\r\n\r\n<!DOCTYPE html>\n<html><body>Test</body></html>";

    println!("=== Testing HttpSyntax ===");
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
    println!("is_valid: {}", syntax.is_valid());
    println!();

    println!("=== Highlight Events ===");
    let events = syntax.highlight_iter(code);
    println!("Total events: {}", events.len());
    println!();

    for (i, event) in events.iter().enumerate() {
        let start = event.start;
        let end = event.end;
        let highlight = event.highlight;

        let text = if start < code.len() && end <= code.len() {
            &code[start..end]
        } else {
            "[OUT OF BOUNDS]"
        };

        println!("Event {}: highlight_idx={}, byte_range={:?}, text={:?}",
            i, highlight, (start, end), text);
    }
}
