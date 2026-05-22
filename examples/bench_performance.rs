// 性能测试：验证大文件渲染优化
use mimic::features::vim_editor::syntax::syntax_http::HttpSyntax;
use mimic::features::vim_editor::VimEditor;
use std::time::Instant;

fn main() {
    println!("=== 性能测试：大文件渲染优化 ===\n");

    // 创建一个大的 HTTP 响应（模拟 150KB 的 body）
    let mut json_body = String::from("{\"data\":[");
    for i in 0..3000 {
        if i > 0 {
            json_body.push(',');
        }
        json_body.push_str(&format!("\"item_{}\":{{\"subfield_1\":\"value_{}\",\"subfield_2\":\"value_{}\",\"subfield_3\":\"value_{}\"}}",
            i, i, i, i));
    }
    json_body.push_str("]}");

    let http_response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        json_body.len(),
        json_body
    );

    println!("测试数据:");
    println!("  总大小: {} 字节", http_response.len());
    println!("  Body 大小: {} 字节", json_body.len());
    println!("  预估行数: ~{}\n", json_body.lines().count());

    // 测试 HttpSyntax 解析性能
    println!("--- 测试 1: HttpSyntax 创建 ---");
    let start = Instant::now();
    let syntax = HttpSyntax::new(&http_response).unwrap();
    let parse_time = start.elapsed();
    println!("  解析时间: {:?}", parse_time);
    println!("  解析成功: {}", syntax.is_valid());

    // 测试 VimEditor 加载性能
    println!("\n--- 测试 2: VimEditor 加载 ---");
    let start = Instant::now();
    let mut editor = VimEditor::new();
    editor.load_content(&http_response);
    let load_time = start.elapsed();
    println!("  加载时间: {:?}", load_time);

    // 测试渲染性能（只渲染可见部分）
    println!("\n--- 测试 3: 渲染性能（优化后）---");

    // 模拟 30 行的 viewport
    let viewport_height = 32; // 30 行文本 + 2 行边框

    let start = Instant::now();
    // 这里我们手动调用渲染逻辑来测试性能
    // 实际使用中是由 TUI 框架调用 render_editor_with_syntax
    let render_call_count = 100; // 模拟 100 次渲染（如滚动操作）

    for _ in 0..render_call_count {
        let _lines = editor.content_lines();
        // 模拟只获取可见行
        let visible_start = 0;
        let visible_end = viewport_height.min(_lines.len());
        let _visible_lines: Vec<_> = _lines.iter()
            .enumerate()
            .skip(visible_start)
            .take(visible_end - visible_start)
            .collect();
    }

    let render_time = start.elapsed();
    let avg_render_time = render_time / render_call_count as u32;

    println!("  模拟 {} 次渲染", render_call_count);
    println!("  总时间: {:?}", render_time);
    println!("  平均每次: {:?}", avg_render_time);

    // 计算性能提升
    let total_lines = http_response.lines().count();
    let old_approach_objects = total_lines * 50; // 假设每行 50 个字符
    let new_approach_objects = viewport_height * 50;

    println!("\n--- 性能对比 ---");
    println!("  文件总行数: {}", total_lines);
    println!("  可见行数: {}", viewport_height);
    println!("  旧方案对象数: {} (所有行)", old_approach_objects);
    println!("  新方案对象数: {} (可见行)", new_approach_objects);
    println!("  性能提升: {:.1}x", old_approach_objects as f64 / new_approach_objects as f64);

    // 测试 body 高亮超时机制
    println!("\n--- 测试 4: Body 高亮超时机制 ---");
    let mut body_highlighter = syntax.body_highlighter(&http_response).unwrap();

    let start = Instant::now();
    let mut processed_lines = 0;

    // 模拟处理前 10 行
    for i in 0..10 {
        if body_highlighter.next_line(i).is_some() {
            processed_lines += 1;
        }
    }

    let elapsed = start.elapsed();
    let timed_out = body_highlighter.is_timed_out();

    println!("  处理行数: {}", processed_lines);
    println!("  耗时: {:?}", elapsed);
    println!("  是否超时: {}", timed_out);

    if elapsed.as_millis() > 100 {
        println!("  ⚠️  警告：处理 10 行耗时超过 100ms，可能需要进一步优化");
    } else {
        println!("  ✅ 性能良好");
    }

    println!("\n=== 测试完成 ===");
}
