use tree_sitter_http::LANGUAGE;

fn main() {
    // 测试 HTTP 响应
    let code = "HTTP/1.1 200 OK\r\nDate: Wed, 21 Oct 2015 07:28:00 GMT\r\nContent-Type: text/html\r\nContent-Length: 2654\r\n\r\n<!DOCTYPE html>\n<html><body>Test</body></html>";

    // 测试查找 headers 结束位置
    let bytes = code.as_bytes();
    let mut last_crlf = 0;
    let mut headers_end = code.len();

    for (i, &byte) in bytes.iter().enumerate() {
        if byte == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
            if last_crlf > 0 && i == last_crlf + 2 {
                headers_end = i + 2;
                println!("Found \\r\\n\\r\\n at position {}", i);
                println!("Headers end at: {}", headers_end);
                println!("Headers part: {:?}", &code[..headers_end]);
                println!("Body part: {:?}", &code[headers_end..]);
                break;
            }
            last_crlf = i;
        }
    }
}
