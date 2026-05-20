fn main() {
    // HTTP 响应使用 \r\n 换行
    let source = "HTTP/1.1 200 OK\r\nDate: Wed, 21 Oct 2015 07:28:00 GMT\r\nContent-Type: text/html\r\n";

    println!("=== 分析 lines() 方法的问题 ===");
    println!("Source length: {} bytes", source.len());
    println!();

    // 使用 lines() 方法
    println!("使用 lines() 方法:");
    for (i, line) in source.lines().enumerate() {
        println!("Line {}: {:?} (len={})", i, line, line.len());
    }
    println!();

    // 手动按 \r\n 分割
    println!("手动按 \\r\\n 分割:");
    let lines: Vec<&str> = source.split("\r\n").collect();
    for (i, line) in lines.iter().enumerate() {
        println!("Line {}: {:?} (len={})", i, line, line.len());
    }
    println!();

    // 字节位置分析
    println!("字节位置分析:");
    for (i, byte) in source.bytes().enumerate() {
        if byte == b'\r' {
            println!("Byte {}: \\r (CR)", i);
        } else if byte == b'\n' {
            println!("Byte {}: \\n (LF)", i);
        } else if byte == b' ' {
            println!("Byte {}: ' '", i);
        }
    }

    println!();
    println!("=== 问题分析 ===");
    println!("HTTP 规范使用 \\r\\n 作为换行符");
    println!("Rust 的 lines() 方法:");
    println!("  - 会按 \\n 分割行");
    println!("  - 会去除行尾的 \\r");
    println!("  - 导致字节位置计算错误！");
    println!();
    println!("例如:");
    println!("  'HTTP/1.1 200 OK' 在原始字符串中的字节位置是 0-15");
    println!("  但 \\r 在位置 15，\\n 在位置 16");
    println!("  如果使用 lines()，会丢失 \\r，导致位置计算错位");
}
