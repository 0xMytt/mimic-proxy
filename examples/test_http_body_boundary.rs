use tree_sitter_http::LANGUAGE;

fn main() {
    // 测试完整的 HTTP 响应（包含 headers 和 body）
    let code = "HTTP/1.1 200 OK\r\nDate: Wed, 21 Oct 2015 07:28:00 GMT\r\nContent-Type: text/html\r\nContent-Length: 2654\r\n\r\n<!DOCTYPE html>\n<html><body>Test</body></html>";
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&LANGUAGE.into()).unwrap();

    let tree = parser.parse(code, None).unwrap();
    println!("=== HTTP Response with Body Syntax Tree ===");
    println!("Total bytes: {}", code.len());

    fn print_node(node: &tree_sitter::Node, code: &str, indent: usize) {
        let byte_range = node.byte_range();
        let text = &code[byte_range.start..byte_range.end.min(code.len())];
        println!("{:indent$}[{}] {:?}: {:?}", "", node.kind(), byte_range, text);
        for child in node.children(&mut node.walk()) {
            print_node(&child, code, indent + 2);
        }
    }

    print_node(&tree.root_node(), code, 0);

    // 查找空行位置（headers 结束）
    println!("\n=== Looking for CRLF CRLF (end of headers) ===");
    let mut crlf_pos = 0;
    for (i, byte) in code.as_bytes().iter().enumerate() {
        if *byte == b'\r' && i + 1 < code.len() && code.as_bytes()[i + 1] == b'\n' {
            if crlf_pos > 0 && i == crlf_pos + 2 {
                println!("Found double CRLF at position: {} (headers end at: {})", i, crlf_pos + 2);
                break;
            }
            crlf_pos = i;
        }
    }
}
