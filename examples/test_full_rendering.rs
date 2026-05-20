use mimic::features::vim_editor::syntax::syntax_http::HttpSyntax;

// 复制渲染器的字节位置计算函数
fn byte_to_line_crlf(source: &str, byte_pos: usize) -> usize {
    let mut line = 0;
    let mut current_pos = 0;

    for line_str in source.split("\r\n") {
        let line_bytes = line_str.len() + 2;

        if current_pos + line_bytes > byte_pos {
            return line;
        }

        current_pos += line_bytes;
        line += 1;
    }

    line
}

fn line_start_byte_crlf(source: &str, line: usize) -> usize {
    let mut current_pos = 0;

    for (i, line_str) in source.split("\r\n").enumerate() {
        if i >= line {
            break;
        }
        current_pos += line_str.len() + 2;
    }

    current_pos
}

fn byte_to_col_in_line_crlf(source: &str, byte_pos: usize, line: usize) -> usize {
    let line_str = source.split("\r\n").nth(line).unwrap_or("");
    let line_start = line_start_byte_crlf(source, line);
    let relative_pos = byte_pos.saturating_sub(line_start);

    let mut col = 0;
    for (byte_offset, _) in line_str.char_indices() {
        if byte_offset >= relative_pos {
            break;
        }
        col += 1;
    }
    col
}

fn main() {
    // 测试 HTTP 响应
    let code = "HTTP/1.1 200 OK\r\nDate: Wed, 21 Oct 2015 07:28:00 GMT\r\nContent-Type: text/html\r\nContent-Length: 2654\r\n\r\n<!DOCTYPE html>\n<html><body>Test</body></html>";

    println!("=== 完整渲染测试 ===");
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
    println!();

    let lines: Vec<&str> = code.split("\r\n").collect();
    println!("=== 文本行（按 \\r\\n 分割）===");
    for (i, line) in lines.iter().enumerate() {
        println!("Line {}: {:?} (len={})", i, line, line.len());
    }
    println!();

    println!("=== 高亮事件及渲染位置 ===");
    let events = syntax.highlight_iter(code);

    for (i, event) in events.iter().enumerate() {
        let start = event.start;
        let end = event.end;
        let highlight = event.highlight;

        let text = if start < code.len() && end <= code.len() {
            &code[start..end]
        } else {
            "[OUT OF BOUNDS]"
        };

        let line = byte_to_line_crlf(code, start);
        let start_col = byte_to_col_in_line_crlf(code, start, line);
        let end_col = byte_to_col_in_line_crlf(code, end, line);
        let line_content = lines.get(line).copied().unwrap_or("");

        println!("Event {}: highlight_idx={}, text={:?}", i, highlight, text);
        println!("  字节位置: {}..{}", start, end);
        println!("  渲染位置: Line {}, Col {}..{}", line, start_col, end_col);
        println!("  行内容: {:?}", line_content);
        println!();
    }
}
