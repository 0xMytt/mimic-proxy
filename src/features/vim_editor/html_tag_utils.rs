/// HTML/XML 标签相关的工具函数
/// 提供标签判断、查找、分类等基础功能，供多个模块共享使用

use ropey::Rope;
use crate::features::vim_editor::line_utils::line_content;
use std::collections::HashMap;

/// 标签类型
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagType {
    StartTag,      // 开始标签 <div>
    EndTag,        // 结束标签 </div>
    SelfClosingTag, // 自闭合标签 <img />
}

/// 标签信息
#[derive(Debug, Clone)]
pub struct TagInfo {
    pub tag_type: TagType,
    pub tag_name: String,
    pub start_row: usize,
    pub start_col: usize,
    pub end_row: usize,
    pub end_col: usize,
    pub attributes: HashMap<String, String>, // 标签属性
}

/// 判断字符是否可以出现在标签名中
/// 标签名可以包含：字母、数字、下划线、连字符、冒号（XML 命名空间）
pub fn is_tag_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '.'
}

/// 判断字符是否是标签的特殊字符
pub fn is_tag_special_char(c: char) -> bool {
    c == '<' || c == '>' || c == '/' || c == '=' || c == '"' || c == '\'' || c == ' '
}

/// 判断指定位置是否在标签上
/// 返回标签的起始位置 (row, col)，如果不在标签上返回 None
pub fn is_tag_at_position(content: &Rope, row: usize, col: usize) -> Option<(usize, usize)> {
    if row >= content.len_lines() {
        return None;
    }

    let line = content.line(row);
    let chars: Vec<char> = line.chars().collect();

    if col >= chars.len() {
        return None;
    }

    // 向后查找 '<'
    let mut pos = col;
    let mut found_lt = false;
    while pos > 0 {
        pos -= 1;
        if chars[pos] == '<' {
            found_lt = true;
            break;
        }
    }

    if !found_lt {
        return None;
    }

    // 向前查找 '>'
    let mut end_pos = pos;
    while end_pos < chars.len() {
        if chars[end_pos] == '>' {
            return Some((row, pos));
        }
        end_pos += 1;
    }

    // 可能跨行标签
    if end_pos >= chars.len() && row + 1 < content.len_lines() {
        let next_line = content.line(row + 1);
        let next_chars: Vec<char> = next_line.chars().collect();
        let mut next_pos = 0;
        while next_pos < next_chars.len() {
            if next_chars[next_pos] == '>' {
                return Some((row, pos));
            }
            next_pos += 1;
        }
    }

    None
}

/// 判断指定位置是否是有效的标签
/// 至少有完整的开始标签或自闭合标签
pub fn is_valid_tag_at_position(content: &Rope, row: usize, col: usize) -> bool {
    if let Some((start_row, start_col)) = is_tag_at_position(content, row, col) {
        // 提取标签名
        let line = content.line(start_row);
        let chars: Vec<char> = line.chars().collect();

        if start_col + 1 >= chars.len() {
            return false;
        }

        // 检查是否是有效的标签开始
        let mut pos = start_col + 1;
        let mut tag_name_chars = 0;

        // 跳过可能的 '/'（结束标签）
        if pos < chars.len() && chars[pos] == '/' {
            pos += 1;
        }

        // 收集标签名字符
        while pos < chars.len() && is_tag_name_char(chars[pos]) {
            tag_name_chars += 1;
            pos += 1;
        }

        tag_name_chars >= 1
    } else {
        false
    }
}

/// 查找下一个标签的起始位置
/// 返回 (row, col) 或 None
pub fn find_next_tag_start(content: &Rope, start_row: usize, start_col: usize, end_row: usize) -> Option<(usize, usize)> {
    for row in start_row..=end_row.min(content.len_lines().saturating_sub(1)) {
        let line = content.line(row);
        let chars: Vec<char> = line.chars().collect();
        let start_col = if row == start_row { start_col } else { 0 };

        for col in start_col..chars.len() {
            if chars[col] == '<' {
                // 检查是否是注释或特殊标签
                if col + 1 < chars.len() {
                    let next_char = chars[col + 1];
                    if next_char == '!' || next_char == '?' {
                        continue; // 跳过注释、DOCTYPE 等
                    }
                }
                return Some((row, col));
            }
        }
    }

    None
}

/// 查找上一个标签的起始位置
/// 返回 (row, col) 或 None
pub fn find_prev_tag_start(content: &Rope, start_row: usize, start_col: usize, end_row: usize) -> Option<(usize, usize)> {
    // 从 start_row-1 开始，倒序遍历
    for row in (end_row..=start_row).rev() {
        if row >= content.len_lines() {
            continue;
        }

        let line = content.line(row);
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            continue;
        }

        let start_col = if row == start_row { start_col.saturating_sub(1) } else { chars.len() - 1 };

        for col in (0..=start_col).rev() {
            if chars[col] == '<' {
                // 检查是否是注释或特殊标签
                if col + 1 < chars.len() {
                    let next_char = chars[col + 1];
                    if next_char == '!' || next_char == '?' {
                        continue; // 跳过注释、DOCTYPE 等
                    }
                }
                return Some((row, col));
            }
        }
    }

    None
}

/// 查找匹配的标签
/// 从开始标签找结束标签，或从结束标签找开始标签
/// 返回匹配标签的起始位置 (row, col)，如果没有找到返回 None
pub fn find_matching_tag(content: &Rope, row: usize, col: usize) -> Option<(usize, usize)> {
    use crate::features::vim_editor::changes::range::{pos_to_offset, offset_to_pos};

    // 提取当前标签信息
    let tag_info = get_tag_at_position(content, row, col)?;
    let tag_name = tag_info.tag_name;

    match tag_info.tag_type {
        TagType::StartTag | TagType::SelfClosingTag => {
            // 查找对应的结束标签 </tagname>
            let end_tag = format!("</{}>", tag_name);
            let content_str = rope_to_string(content);

            // 计算当前标签结束位置
            let current_end_offset = pos_to_offset(content, tag_info.end_row, tag_info.end_col);

            // 从当前位置向后搜索
            if let Some(offset) = content_str[current_end_offset..].find(&end_tag) {
                let abs_offset = current_end_offset + offset;
                if abs_offset < content_str.len() {
                    let (match_row, match_col) = offset_to_pos(content, abs_offset);
                    return Some((match_row, match_col));
                }
            }

            None
        }
        TagType::EndTag => {
            // 查找对应的开始标签 <tagname>
            let start_tag_pattern = format!("<{}>", tag_name);
            let content_str = rope_to_string(content);

            // 计算当前标签开始位置
            let current_start_offset = pos_to_offset(content, row, col);

            // 从当前位置向前搜索
            let search_str = &content_str[..current_start_offset];
            if let Some(offset) = search_str.rfind(&start_tag_pattern) {
                if offset < content_str.len() {
                    let (match_row, match_col) = offset_to_pos(content, offset);
                    return Some((match_row, match_col));
                }
            }

            None
        }
    }
}

/// Convert Rope to String with \n line endings
fn rope_to_string(content: &Rope) -> String {
    let mut result = String::new();
    for i in 0..content.len_lines() {
        if i > 0 {
            result.push('\n');
        }
        result.push_str(&line_content(content, i));
    }
    result
}

/// 获取指定位置的标签名
pub fn get_tag_name_at_position(content: &Rope, row: usize, col: usize) -> Option<String> {
    if let Some((start_row, start_col)) = is_tag_at_position(content, row, col) {
        extract_tag_name_at(content, start_row, start_col)
    } else {
        None
    }
}

/// 在指定位置提取标签名
fn extract_tag_name_at(content: &Rope, row: usize, col: usize) -> Option<String> {
    let line = content.line(row);
    let chars: Vec<char> = line.chars().collect();

    if col + 1 >= chars.len() {
        return None;
    }

    let mut pos = col + 1; // 跳过 '<'

    // 跳过可能的 '/'（结束标签）
    if pos < chars.len() && chars[pos] == '/' {
        pos += 1;
    }

    // 收集标签名字符
    let mut tag_name = String::new();
    while pos < chars.len() && is_tag_name_char(chars[pos]) {
        tag_name.push(chars[pos]);
        pos += 1;
    }

    if tag_name.is_empty() {
        None
    } else {
        Some(tag_name)
    }
}

/// 获取指定位置的完整标签信息
pub fn get_tag_at_position(content: &Rope, row: usize, col: usize) -> Option<TagInfo> {
    is_tag_at_position(content, row, col).and_then(|(start_row, start_col)| {
        extract_full_tag_info(content, start_row, start_col)
    })
}

/// 提取完整的标签信息
fn extract_full_tag_info(content: &Rope, row: usize, col: usize) -> Option<TagInfo> {
    let line = content.line(row);
    let chars: Vec<char> = line.chars().collect();

    if col >= chars.len() || chars[col] != '<' {
        return None;
    }

    let start_col = col;
    let mut pos = col + 1;

    // 判断标签类型
    let tag_type = if pos < chars.len() && chars[pos] == '/' {
        TagType::EndTag
    } else {
        TagType::StartTag
    };

    // 如果是结束标签，跳过 '/'
    if tag_type == TagType::EndTag {
        pos += 1;
    }

    // 提取标签名
    let mut tag_name = String::new();
    while pos < chars.len() && is_tag_name_char(chars[pos]) {
        tag_name.push(chars[pos]);
        pos += 1;
    }

    if tag_name.is_empty() {
        return None;
    }

    // 解析属性
    let attributes = HashMap::new();
    let mut end_col = pos;
    let mut end_row = row;

    // 查找标签结束位置 '>'
    while end_row < content.len_lines() {
        let line = content.line(end_row);
        let line_chars: Vec<char> = line.chars().collect();

        while end_col < line_chars.len() {
            if line_chars[end_col] == '>' {
                // 检查是否是自闭合标签 '/>'
                if end_col > 0 && line_chars[end_col - 1] == '/' {
                    return Some(TagInfo {
                        tag_type: TagType::SelfClosingTag,
                        tag_name,
                        start_row: row,
                        start_col,
                        end_row,
                        end_col,
                        attributes,
                    });
                }

                let tag_end_col = end_col + 1;

                return Some(TagInfo {
                    tag_type,
                    tag_name,
                    start_row: row,
                    start_col,
                    end_row,
                    end_col: tag_end_col,
                    attributes,
                });
            }

            end_col += 1;
        }

        end_row += 1;
        end_col = 0;
    }

    None
}

/// 找到标签的结束位置（不包含，即标签后第一个非标签字符的列号）
pub fn find_tag_end(content: &Rope, row: usize, col: usize) -> usize {
    if let Some(tag_info) = get_tag_at_position(content, row, col) {
        if tag_info.end_col + 1 <= content.line(tag_info.end_row).len_chars() {
            tag_info.end_col + 1
        } else {
            tag_info.end_col
        }
    } else {
        col
    }
}

/// 获取标签内容范围（不包含标签本身）
pub fn get_tag_content_range(content: &Rope, row: usize, col: usize) -> Option<(usize, usize, usize, usize)> {
    if let Some(tag_info) = get_tag_at_position(content, row, col) {
        match tag_info.tag_type {
            TagType::SelfClosingTag => {
                None
            }
            TagType::StartTag => {
                if let Some((end_row, end_col)) = find_matching_tag(content, row, col) {
                    use crate::features::vim_editor::changes::range::{pos_to_offset, offset_to_pos};

                    let start_offset = pos_to_offset(content, tag_info.end_row, tag_info.end_col);
                    let end_offset = pos_to_offset(content, end_row, end_col);

                    let (content_start_row, content_start_col) = offset_to_pos(content, start_offset);
                    let (content_end_row, content_end_col) = offset_to_pos(content, end_offset);

                    Some((content_start_row, content_start_col, content_end_row, content_end_col))
                } else {
                    None
                }
            }
            TagType::EndTag => {
                None
            }
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
use ropey::Rope;
use crate::features::vim_editor::line_utils::line_content;

    fn create_test_content(html: &str) -> Rope {
        Rope::from_str(html)
    }

    #[test]
    fn test_tag_name_classification() {
        println!("\n=== 标签名字符分类测试 ===");

        let test_chars = vec![
            ('a', "字母 a"),
            ('Z', "字母 Z"),
            ('0', "数字 0"),
            ('_', "下划线"),
            ('-', "连字符"),
            (':', "冒号（命名空间）"),
            ('<', "小于号（标签开始）"),
            ('>', "大于号（标签结束）"),
            ('/', "斜杠"),
            ('=', "等号"),
            (' ', "空格"),
        ];

        for (c, description) in test_chars {
            let is_tag_char = is_tag_name_char(c);
            let is_special = is_tag_special_char(c);
            println!("'{}' ({}) -> 标签名: {}, 特殊字符: {}",
                c, description, is_tag_char, is_special);
        }
    }

    #[test]
    fn test_find_next_tag() {
        println!("\n=== 查找下一个标签测试 ===");

        let html = r#"<div class="test">
    <p>Hello World</p>
    <span class="highlight">Text</span>
</div>"#;

        let content = create_test_content(html);

        let test_cases = vec![
            (0, 0, 3, "从开头查找"),
            (0, 5, 1, "从 div 属性中查找"),
            (1, 0, 2, "从第二行开头查找"),
        ];

        for (row, col, end_row, description) in test_cases {
            println!("\n测试: {}", description);
            println!("  起始: 行{} 列{}", row, col);

            if let Some((found_row, found_col)) = find_next_tag_start(&content, row, col, end_row) {
                println!("  找到: 行{} 列{} '{}'",
                    found_row, found_col, content.line(found_row).chars().nth(found_col).unwrap_or(' '));
            } else {
                println!("  未找到");
            }
        }
    }

    #[test]
    fn test_get_tag_info() {
        println!("\n=== 获取标签信息测试 ===");

        let html = r#"<div class="test" id="main">Content</div>"#;
        let content = create_test_content(html);

        let test_positions = vec![
            (0, 0, "<div> 开始"),
            (0, 15, "属性中"),
            (0, 35, "Content 文本"),
        ];

        for (row, col, description) in test_positions {
            println!("\n测试: 行{} 列{} ({})", row, col, description);

            if let Some(tag_info) = get_tag_at_position(&content, row, col) {
                println!("  标签类型: {:?}", tag_info.tag_type);
                println!("  标签名: '{}'", tag_info.tag_name);
                println!("  位置: 行{}:列{} 到 行{}:列{}",
                    tag_info.start_row, tag_info.start_col,
                    tag_info.end_row, tag_info.end_col);
            } else {
                println!("  不在标签上");
            }
        }
    }

    #[test]
    fn test_find_matching_tag() {
        println!("\n=== 查找匹配标签测试 ===");

        let html = r#"<div class="test">
    <p>Paragraph</p>
</div>"#;

        let content = create_test_content(html);

        println!("\n从 <div> 查找匹配的结束标签:");
        if let Some((row, col)) = find_matching_tag(&content, 0, 0) {
            println!("  找到: 行{} 列{} '{}'",
                row, col, content.line(row).chars().nth(col).unwrap_or(' '));
        } else {
            println!("  未找到");
        }

        let end_div_pos = html.find("</div>").unwrap();
        let (end_row, end_col) = offset_to_pos_direct(&content, end_div_pos);

        println!("\n从 </div> 查找匹配的开始标签:");
        if let Some((row, col)) = find_matching_tag(&content, end_row, end_col) {
            println!("  找到: 行{} 列{} '{}'",
                row, col, content.line(row).chars().nth(col).unwrap_or(' '));
        } else {
            println!("  未找到");
        }
    }

    #[test]
    fn test_self_closing_tag_detection() {
        println!("\n=== 自闭合标签检测测试 ===");

        let html = r#"<div>
    <img src="test.jpg" alt="test" />
    <br/>
</div>"#;

        let content = create_test_content(html);

        let test_positions = vec![
            (1, 4, "<img> 标签"),
            (2, 4, "<br/> 标签"),
        ];

        for (row, col, description) in test_positions {
            println!("\n测试: 行{} 列{} ({})", row, col, description);

            if let Some(tag_info) = get_tag_at_position(&content, row, col) {
                println!("  标签类型: {:?}", tag_info.tag_type);
                println!("  是否自闭合: {}", tag_info.tag_type == TagType::SelfClosingTag);
            }
        }
    }
}

/// 辅助函数：将偏移量转换为行列
#[allow(dead_code)]
fn offset_to_pos_direct(content: &Rope, offset: usize) -> (usize, usize) {
    let mut remaining = offset;
    for row in 0..content.len_lines() {
        let line_len = content.line(row).len_chars();
        if remaining < line_len {
            return (row, remaining);
        }
        remaining -= line_len;
        if remaining > 0 {
            remaining -= 1;
        }
    }
    if content.len_lines() == 0 {
        (0, 0)
    } else {
        let last_row = content.len_lines() - 1;
        (last_row, content.line(last_row).len_chars())
    }
}
