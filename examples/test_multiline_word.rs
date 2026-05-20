// 测试多行文本的 w 操作
use mimic::features::vim_editor::changes::textobject::{TextObject, textobject_word};
use mimic::features::vim_editor::changes::range::Range;

fn main() {
    println!("=== 测试多行文本的 w 操作 ===\n");

    // 创建多行文本
    let content = vec![
        "hello world".to_string(),      // 行 0: 11 个字符
        "foo bar".to_string(),           // 行 1: 7 个字符
        "test".to_string(),              // 行 2: 4 个字符
    ];

    println!("测试内容：");
    for (i, line) in content.iter().enumerate() {
        println!("  行 {}: '{}' ({} 个字符)", i, line, line.len());
    }

    // 计算字符偏移
    println!("\n字符偏移映射：");
    let mut offset = 0;
    for (i, line) in content.iter().enumerate() {
        println!("  行 {} 偏移: {} 到 {}", i, offset, offset + line.len());
        offset += line.len() + 1; // +1 for newline
    }

    // 测试 textobject_word 在不同位置的行为
    println!("\n=== 测试 textobject_word ===");

    let test_positions = vec![
        (0, "行0开头 'h'"),
        (6, "行0 'world' 的 'w'"),
        (11, "行0末尾（换行符位置）"),
        (12, "行1开头 'f'"),
        (16, "行1 'bar' 的 'b'"),
        (20, "行2开头 't'"),
    ];

    for (pos, description) in test_positions {
        let range = Range::point(pos);
        let result = textobject_word(&content, range, TextObject::Inside, false);
        println!("位置 {} ({}) -> 范围: from={}, to={}", pos, description, result.from(), result.to());
    }

    // 模拟 select_word_forward 的逻辑
    println!("\n=== 模拟 select_word_forward 逻辑 ===");

    let test_positions = vec![
        (0, "行0开头，选中 'hello'"),
        (6, "行0 'world'，选中 'world'"),
        (12, "行1开头，选中 'foo'"),
    ];

    for (pos, description) in test_positions {
        println!("\n测试: {}", description);
        println!("  起始位置: {}", pos);

        // 第一步：获取当前单词范围
        let cur_range = textobject_word(&content, Range::point(pos), TextObject::Inside, false);
        println!("  当前单词: from={}, to={}", cur_range.from(), cur_range.to());

        // 第二步：检查是否需要移动到下一个单词
        let total = content.iter().map(|l| l.len() + 1).sum::<usize>() - 1; // -1 for last line no newline

        if pos >= cur_range.cursor() {
            let next_start = cur_range.to();
            println!("  需要移动到下一个单词，起始位置: {}", next_start);

            if next_start < total {
                let next_range = textobject_word(&content, Range::point(next_start), TextObject::Inside, false);
                println!("  下一个单词: from={}, to={}", next_range.from(), next_range.to());

                // 检查是否有偏移问题
                if next_range.from() > 0 {
                    let content_str = content.join("\n");
                    let char_before = content_str.chars().nth(next_range.from() - 1);
                    println!("  下一个单词前一个字符: {:?}", char_before);
                }
            }
        }
    }
}
