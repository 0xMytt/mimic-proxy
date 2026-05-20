use tree_sitter_http::LANGUAGE;
use tree_sitter::{QueryCursor, StreamingIterator};

fn main() {
    // 测试 HTTP 响应
    let code = "HTTP/1.1 200 OK\r\nDate: Wed, 21 Oct 2015 07:28:00 GMT\r\nContent-Type: text/html\r\nContent-Length: 2654\r\n\r\n<!DOCTYPE html>\n<html><body>Test</body></html>";

    // 新的 query 格式 - 包含 header value 捕获
    const HIGHLIGHTS_QUERY: &str = r#"
; Methods
(method) @function.method

; Headers - 完整捕获 name, :, 和 value
(header
  name: (_) @constant
  ":" @punctuation.delimiter
  value: (_) @string)

; Variables
(variable_declaration
  name: (identifier) @variable)

; Operators
(comment
  "=" @operator)
(variable_declaration
  "=" @operator)

; keywords
(comment
  "@" @keyword
  name: (_) @keyword)

; Literals
(request
  url: (_) @string.special.url)

(http_version) @constant

; Response
(status_code) @number
(status_text) @string

; Punctuation
[
  "{{"
  "}}"
] @punctuation.bracket

; external JSON body
(external_body
  path: (_) @string.special.path)

; Comments
[
  (comment)
  (request_separator)
] @comment
"#;

    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&LANGUAGE.into()).unwrap();

    let tree = parser.parse(code, None).unwrap();
    let root_node = tree.root_node();

    println!("=== HTTP Response Syntax Tree ===");
    println!("Total bytes: {}", code.len());
    println!();

    let query = tree_sitter::Query::new(&LANGUAGE.into(), HIGHLIGHTS_QUERY).unwrap();
    let mut cursor = QueryCursor::new();

    // 打印 capture names
    println!("=== Capture Names ===");
    for (i, name) in query.capture_names().iter().enumerate() {
        println!("Capture {}: @{}", i, name);
    }
    println!();

    println!("=== Query Matches ===");
    let mut matches = cursor.matches(&query, root_node, code.as_bytes());
    let mut capture_count = 0;
    while let Some(match_) = matches.next() {
        println!("Match at pattern index {}", match_.pattern_index);
        for capture in match_.captures {
            let node = capture.node;
            let start = node.start_byte();
            let end = node.end_byte();
            let capture_name = query.capture_names()[capture.index as usize];

            let text = if start < code.len() && end <= code.len() {
                &code[start..end]
            } else {
                "[OUT OF BOUNDS]"
            };

            println!("  [@{}]: {:?} @ {}..{} = {:?}",
                capture_name, node.kind(), start, end, text);
            capture_count += 1;
        }
    }
    println!();
    println!("Total captures: {}", capture_count);
}
