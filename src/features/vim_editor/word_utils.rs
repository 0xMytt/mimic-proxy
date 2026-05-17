/// 单词相关的工具函数
/// 提供单词判断、分类等基础功能，供多个模块共享使用

/// 判断字符是否是短单词字符（字母、数字、下划线）
/// 与 Helix 的实现保持一致
pub fn is_short_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// 判断指定位置是否是有效单词（至少 2 个单词字符）
/// 用于跳转标签功能
pub fn is_valid_word_at_position(content: &[String], row: usize, col: usize) -> bool {
    if row >= content.len() {
        return false;
    }

    let line = &content[row];
    let chars: Vec<char> = line.chars().collect();

    if col >= chars.len() {
        return false;
    }

    // 检查从 col 开始是否至少有 2 个单词字符
    let mut word_chars = 0;
    for i in col..chars.len().min(col + 10) {
        if is_short_word_char(chars[i]) {
            word_chars += 1;
            if word_chars >= 2 {
                return true;
            }
        } else {
            break;
        }
    }

    false
}

/// 查找下一个单词的起始位置
/// 返回 (row, col) 或 None
pub fn find_next_word_start(content: &[String], start_row: usize, start_col: usize, end_row: usize) -> Option<(usize, usize)> {
    for row in start_row..end_row {
        if row >= content.len() {
            break;
        }

        let line = &content[row];
        let chars: Vec<char> = line.chars().collect();
        let start_col = if row == start_row { start_col } else { 0 };

        for col in start_col..chars.len() {
            if is_short_word_char(chars[col]) {
                // 找到单词字符，需要找到单词的开头
                // 向前找单词的真正开头
                let mut word_start_col = col;
                while word_start_col > 0 && is_short_word_char(chars[word_start_col - 1]) {
                    word_start_col -= 1;
                }
                return Some((row, word_start_col));
            }
        }
    }

    None
}

/// 查找上一个单词的起始位置
/// 返回 (row, col) 或 None
pub fn find_prev_word_start(content: &[String], start_row: usize, start_col: usize, end_row: usize) -> Option<(usize, usize)> {
    // 从 start_row-1 开始，倒序遍历
    for row in (end_row..=start_row).rev() {
        if row >= content.len() {
            continue;
        }

        let line = &content[row];
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            continue;
        }
        let start_col = if row == start_row { start_col.saturating_sub(1) } else { chars.len() - 1 };

        for col in (0..=start_col).rev() {
            if is_short_word_char(chars[col]) {
                // 找到单词字符
                // 继续向前找到单词的开头
                let mut word_start_col = col;
                while word_start_col > 0 && is_short_word_char(chars[word_start_col - 1]) {
                    word_start_col -= 1;
                }
                return Some((row, word_start_col));
            }
        }
    }

    None
}

/// 找到单词的结束位置（不包含，即单词后第一个非单词字符的列号）
pub fn find_word_end(content: &[String], row: usize, col: usize) -> usize {
    if row >= content.len() {
        return col;
    }

    let line = &content[row];
    let chars: Vec<char> = line.chars().collect();

    if col >= chars.len() {
        return col;
    }

    let mut pos = col;
    while pos < chars.len() {
        if is_short_word_char(chars[pos]) {
            pos += 1;
        } else {
            break;
        }
    }

    pos
}

/// 获取指定位置的单词内容
pub fn get_word_at_position(content: &[String], row: usize, col: usize) -> String {
    if row >= content.len() {
        return String::new();
    }

    let line = &content[row];
    let chars: Vec<char> = line.chars().collect();

    if col >= chars.len() {
        return String::new();
    }

    let mut word = String::new();
    for i in col..chars.len().min(col + 50) {
        if is_short_word_char(chars[i]) {
            word.push(chars[i]);
        } else {
            break;
        }
    }

    word
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_word_char_classification() {
        println!("\n=== 字符分类测试 ===");

        // 测试各种字符的分类
        let test_chars = vec![
            ('a', "字母 a"),
            ('Z', "字母 Z"),
            ('0', "数字 0"),
            ('_', "下划线"),
            (' ', "空格"),
            ('\t', "制表符"),
            ('<', "小于号"),
            ('>', "大于号"),
            ('/', "斜杠"),
            ('=', "等号"),
            ('"', "双引号"),
            ('(', "左括号"),
            (')', "右括号"),
            (',', "逗号"),
            ('.', "点号"),
        ];

        // 使用统一的 categorize_char 进行分类
        use crate::features::vim_editor::changes::chars::{categorize_char, CharCategory};

        for (c, description) in test_chars {
            let category = categorize_char(c);
            let class_name = match category {
                CharCategory::Whitespace => "whitespace",
                CharCategory::Eol => "eol",
                CharCategory::Word => "word",
                CharCategory::Punctuation => "punctuation",
            };
            println!("'{}' ({}) -> {:?}", c, description, class_name);
        }
    }

    #[test]
    fn test_w_operation_simulation() {
        println!("\n=== w 操作模拟测试 ===");

        let test_cases = vec![
            ("hello world", 0, "简单英文"),
            ("function(arg1, arg2)", 0, "带标点"),
            ("<child id=\"1\">Content</child>", 0, "XML 标签"),
            ("<!DOCTYPE html><!--STATUS OK-->", 0, "HTML DOCTYPE"),
            ("test123_value", 0, "混合"),
        ];

        for (text, start_col, description) in test_cases {
            println!("\n测试: {}", description);
            println!("文本: '{}'", text);
            println!("起始位置: {}", start_col);

            let chars: Vec<char> = text.chars().collect();
            let mut col = start_col;

            // 显示字符分类（使用统一的 categorize_char）
            println!("  字符分类:");
            use crate::features::vim_editor::changes::chars::{categorize_char, CharCategory};
            for (i, c) in chars.iter().enumerate() {
                let category = categorize_char(*c);
                let class_name = match category {
                    CharCategory::Whitespace => "0:whitespace",
                    CharCategory::Eol => "0:eol",
                    CharCategory::Word => "1:word",
                    CharCategory::Punctuation => "2:punctuation",
                };
                println!("    [{}] '{}' -> {}", i, c, class_name);
            }
        }
    }

    #[test]
    fn test_multiline_textobject_word() {
        println!("\n=== 多行文本 textobject_word 测试 ===");

        use crate::features::vim_editor::changes::textobject::{TextObject, textobject_word};
        use crate::features::vim_editor::changes::range::Range;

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

        // 计算总字符数（包括换行符）
        let total: usize = content.iter().map(|l| l.chars().count() + 1).sum::<usize>().saturating_sub(1);
        println!("总字符数: {} (包含 {} 个换行符)", total, content.len() - 1);

        // 显示字符位置映射
        println!("\n字符位置映射：");
        let mut offset = 0;
        for (i, line) in content.iter().enumerate() {
            println!("  行 {}: 偏移 {} 到 {} (长度 {})",
                i, offset, offset + line.len(), line.len());
            for (j, c) in line.chars().enumerate() {
                println!("    位置 {} '{}'", offset + j, c);
            }
            if i < content.len() - 1 {
                println!("    位置 {} '\\n' (换行符)", offset + line.len());
            }
            offset += line.len() + 1; // +1 for newline
        }

        // 测试关键位置
        let test_positions = vec![
            (0, "行0开头 'h'"),
            (6, "行0 'world' 的 'w'"),
            (11, "行0末尾（换行符）"),
            (12, "行1开头 'f'"),
            (16, "行1 'bar' 的 'b'"),
            (20, "行2开头 't'"),
        ];

        println!("\n=== textobject_word 结果 ===");
        for (pos, description) in test_positions {
            if pos >= total {
                continue;
            }
            let range = Range::point(pos);
            let result = textobject_word(&content, range, TextObject::Inside, false);
            println!("位置 {} ({}) -> from={}, to={}, cursor={}",
                pos, description, result.from(), result.to(), result.cursor());
        }

        // 模拟 select_word_forward 的逻辑
        println!("\n=== 模拟 select_word_forward（从行0末尾开始）===");
        let pos = 11; // "hello world" 后的换行符位置
        let cur_range = textobject_word(&content, Range::point(pos), TextObject::Inside, false);
        println!("起始位置: {}", pos);
        println!("当前单词范围: from={}, to={}, cursor={}",
            cur_range.from(), cur_range.to(), cur_range.cursor());
        println!("pos ({}) >= cur_range.cursor() ({}) ? {}",
            pos, cur_range.cursor(), pos >= cur_range.cursor());

        if pos >= cur_range.cursor() {
            let next_start = cur_range.to();
            println!("next_start = {}", next_start);
            if next_start < total {
                let next_range = textobject_word(&content, Range::point(next_start), TextObject::Inside, false);
                println!("下一个单词范围: from={}, to={}, cursor={}",
                    next_range.from(), next_range.to(), next_range.cursor());

                // 检查问题
                let content_str = content.join("\n");
                if next_range.from() < content_str.len() {
                    let selected = &content_str[next_range.from()..next_range.to()];
                    println!("选中内容: '{}'", selected);
                    println!("预期内容: 'foo'，实际内容: '{}' - {}",
                        selected,
                        if selected == "foo" { "正确" } else { "错误！" });
                }
            }
        }
    }
}
