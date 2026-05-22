// 测试 w 操作（单词移动）
use mimic::features::vim_editor::word_utils;

fn word_char_class(c: char) -> u8 {
    if c.is_whitespace() { 0 }
    else if word_utils::is_short_word_char(c) { 1 }
    else { 2 }
}

fn main() {
    let test_cases = vec![
        ("hello world", 0, "简单英文: 'hello world' 从位置 0"),
        ("function(arg1, arg2)", 0, "带标点: 'function(arg1, arg2)' 从位置 0"),
        ("<child id=\"1\">Content</child>", 0, "XML 标签: '<child id=\"1\">Content</child>' 从位置 0"),
        ("<!DOCTYPE html><!--STATUS OK-->", 0, "HTML DOCTYPE: '<!DOCTYPE html><!--STATUS OK-->' 从位置 0"),
        ("test123_value", 0, "混合: 'test123_value' 从位置 0"),
    ];

    println!("=== w 操作测试 ===\n");

    for (text, start_col, description) in test_cases {
        println!("测试: {}", description);
        println!("文本: '{}'", text);
        println!("起始位置: {}", start_col);

        let chars: Vec<char> = text.chars().collect();
        let mut col = start_col;

        println!("\n--- 模拟 w 操作 ---");

        for step in 0..5 {
            if col >= chars.len() {
                println!("步骤 {}: 到达行尾", step);
                break;
            }

            let class = word_char_class(chars[col]);
            println!("步骤 {}: col={}, char='{}', class={}",
                step, col, chars[col], class);

            if class == 0 {
                while col < chars.len() && chars[col].is_whitespace() {
                    col += 1;
                }
                println!("  → 跳过空白，新位置: {}", col);
            } else {
                let start_class_col = col;
                while col + 1 < chars.len() && word_char_class(chars[col + 1]) == class {
                    col += 1;
                }
                println!("  → 当前 class 结束在: {}", col);

                if col + 1 < chars.len() {
                    col += 1;
                    while col < chars.len() && chars[col].is_whitespace() {
                        col += 1;
                    }
                    println!("  → 跳过空白，下一个单词从: {}", col);
                }
            }

            if col >= chars.len() {
                println!("  → 到达行尾");
                break;
            }

            if col < chars.len() {
                println!("  → 最终位置: col={}, char='{}'", col, chars[col]);
            }
        }

        println!("\n--- 字符分类 ---");
        for (i, c) in chars.iter().enumerate() {
            let class = word_char_class(*c);
            let class_name = match class {
                0 => "whitespace",
                1 => "word_char",
                2 => "other",
                _ => "unknown",
            };
            println!("  [{}]: '{}' -> class {} ({})", i, c, class, class_name);
        }

        println!("\n{}\n", "=".repeat(60));
    }
}
