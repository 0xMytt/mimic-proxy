use mimic::features::vim_editor::VimEditor;

#[test]
fn test_b_motion_cross_line_in_headers() {
    let content = "Header: value1\nHeader: value2\nHeader: value3\n";

    let mut editor = VimEditor::new();
    editor.load_content(content);

    // 设置光标到第二行行首
    editor.set_cursor_position(1, 0);

    // 执行 b 操作
    editor.move_prev_short_word();

    println!("test_b_motion_cross_line_in_headers:");
    println!("  从 (1, 0) 按 b");
    println!("  实际位置: ({}, {})", editor.cursor_row(), editor.cursor_col());

    // 应该移动到上一行的 'value1' 单词
    assert_eq!(editor.cursor_row(), 0, "应该移动到上一行");
    // 'value1' 从第 8 列开始
    assert_eq!(editor.cursor_col(), 8, "应该移动到 'value1' 的开头");
}

#[test]
fn test_b_motion_cross_blank_line() {
    let content = "Header: value1\n\nBody line1\n";

    let mut editor = VimEditor::new();
    editor.load_content(content);

    // 设置光标到第三行（空白行后）的行首
    editor.set_cursor_position(2, 0);

    // 执行 b 操作
    editor.move_prev_short_word();

    println!("\ntest_b_motion_cross_blank_line:");
    println!("  从 (2, 0) 按 b (跨越空白行)");
    println!("  实际位置: ({}, {})", editor.cursor_row(), editor.cursor_col());

    // 应该跨越空白行，移动到第一行的单词
    assert_eq!(editor.cursor_row(), 0, "应该跨越空白行到第一行");
}

#[test]
fn test_b_motion_cross_blank_line_long() {
    let content = "Header: value1\n\nBody line1\n";

    let mut editor = VimEditor::new();
    editor.load_content(content);

    // 设置光标到第三行（空白行后）的行首
    editor.set_cursor_position(2, 0);

    // 执行 B 操作 (long word)
    editor.move_prev_long_word();

    println!("\ntest_b_motion_cross_blank_line_long:");
    println!("  从 (2, 0) 按 B (跨越空白行)");
    println!("  实际位置: ({}, {})", editor.cursor_row(), editor.cursor_col());

    // B 操作也应该跨越空白行
    assert_eq!(editor.cursor_row(), 0, "B 操作也应该跨越空白行");
}
