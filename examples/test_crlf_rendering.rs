fn main() {
    // HTTP 响应使用 \r\n 换行
    let source = "HTTP/1.1 200 OK\r\nDate: Wed, 21 Oct 2015 07:28:00 GMT\r\nContent-Type: text/html\r\n";

    println!("=== 测试 \\r\\n 分割的字节位置计算 ===");
    println!("Source length: {} bytes", source.len());
    println!();

    // 测试 byte_to_line_crlf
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

    // 测试关键字节位置
    let test_positions = vec![
        (0, "HTTP/1.1 的开始"),
        (8, "HTTP/1.1 的结束"),
        (9, "200 的开始"),
        (12, "200 的结束"),
        (13, "OK 的开始"),
        (15, "OK 的结束，\\r 的位置"),
        (17, "Date 的开始"),
        (21, "Date 的结束"),
        (22, ": 的位置"),
        (23, "值的开始"),
        (54, "第二行 \\r 的位置"),
        (56, "Content-Type 的开始"),
        (66, "Content-Type 的结束"),
    ];

    for (byte_pos, desc) in test_positions {
        let line = byte_to_line_crlf(source, byte_pos);
        let col = byte_to_col_in_line_crlf(source, byte_pos, line);
        let line_content = source.split("\r\n").nth(line).unwrap_or("");

        println!("Byte {} ({}): Line {}, Col {}, Line content: {:?}",
            byte_pos, desc, line, col, line_content);
    }

    println!();
    println!("=== 验证 ===");
    println!("第一行 (Line 0): {:?}", source.split("\r\n").nth(0));
    println!("第二行 (Line 1): {:?}", source.split("\r\n").nth(1));
    println!("第三行 (Line 2): {:?}", source.split("\r\n").nth(2));
}
