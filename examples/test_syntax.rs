// 测试 HTTP 语法高亮是否工作
use mimic::features::vim_editor::syntax::syntax_http::HttpSyntax;
use mimic::features::vim_editor::VimEditor;

fn main() {
    // 测试数据：一个简单的 HTTP GET 请求
    let http_request = "GET /api/test HTTP/1.1\r\nHost: example.com\r\nUser-Agent: test\r\n\r\n";

    println!("Testing HTTP syntax highlighting...");
    println!("Input: {:?}", http_request);

    // 测试 HttpSyntax
    let syntax = match HttpSyntax::new(http_request) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to create HttpSyntax: {:?}", e);
            return;
        }
    };

    println!("HttpSyntax created successfully!");
    println!("  is_valid: {}", syntax.is_valid());
    println!("  headers_end: {}", syntax.headers_end());
    println!("  parse_timeout: {}", syntax.is_timeout());

    // 测试 highlight_iter
    let events = syntax.highlight_iter(http_request);
    println!("Highlight events count: {}", events.len());

    for (i, event) in events.iter().enumerate() {
        let text = &http_request[event.start..event.end];
        println!("  Event {}: highlight_idx={}, text={:?}", i, event.highlight, text);
    }

    // 测试 VimEditor 集成
    println!("\nTesting VimEditor integration...");
    let mut editor = VimEditor::new();
    let normalized = http_request.replace("\r\n", "\n");
    editor.load_content(&normalized);

    println!("VimEditor loaded content");
    println!("  http_syntax: {:?}", editor.http_syntax().is_some());

    if let Some(syntax) = editor.http_syntax() {
        println!("  is_valid: {}", syntax.is_valid());
    }

    println!("\nTest completed!");
}
