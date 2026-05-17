use super::chars::{categorize_char, CharCategory};
use super::range::{line_len, offset_to_pos, pos_to_offset, Direction, Range};
use super::surround;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum TextObject {
    Around,
    Inside,
}


/// 查找光标所在的 HTML/XML 标签范围
///
/// 返回 (start_offset, end_offset)，表示从开始标签到结束标签的完整范围
/// 如果找不到标签或光标不在标签内，返回 None
fn find_tag_range(content: &[String], cursor_offset: usize) -> Option<(usize, usize)> {
    let content_str = content.join("\n");

    // 将字符偏移转换为字节偏移
    let byte_offset = char_offset_to_byte_offset(&content_str, cursor_offset);

    // 向后查找最近的开始标签 '<'
    let mut pos = byte_offset;
    let mut found_lt = false;
    while pos > 0 {
        pos -= 1;
        if content_str.as_bytes()[pos] == b'<' {
            found_lt = true;
            break;
        }
    }

    if !found_lt {
        return None;
    }

    // 检查是否是注释、DOCTYPE 等特殊标签
    if pos + 1 < content_str.len() {
        let next_char = content_str.as_bytes()[pos + 1] as char;
        if next_char == '!' || next_char == '?' {
            // 注释、DOCTYPE 等特殊标签，不作为普通标签处理
            return None;
        }
    }

    // 提取标签名
    let tag_name = extract_tag_name(&content_str, pos + 1)?;

    // 检查是否是自闭合标签
    let tag_end = find_end_of_opening_tag(&content_str, pos)?;
    if is_self_closing_tag(&content_str, pos, tag_end) {
        // 自闭合标签，返回整个标签的范围
        return Some((pos, tag_end));
    }

    // 查找匹配的结束标签
    let closing_tag_start = content_str[pos..].find(&format!("</{}>", tag_name))?;
    let closing_tag_end = closing_tag_start + pos + format!("</{}>", tag_name).len();

    Some((pos, closing_tag_end))
}

/// 提取标签名
/// 从 '<' 后的位置开始，提取标签名（不包括属性）
fn extract_tag_name(content: &str, start: usize) -> Option<String> {
    if start >= content.len() {
        return None;
    }

    let bytes = content.as_bytes();
    let mut tag_name = String::new();
    let mut pos = start;

    // 跳过可能的 '/'（用于结束标签）
    if pos < bytes.len() && bytes[pos] == b'/' {
        pos += 1;
    }

    // 提取标签名（字母、数字、某些特殊字符）
    while pos < bytes.len() {
        let c = bytes[pos] as char;
        if c.is_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '.' {
            tag_name.push(c);
            pos += 1;
        } else {
            break;
        }
    }

    if tag_name.is_empty() {
        None
    } else {
        Some(tag_name)
    }
}

/// 查找开始标签的结束位置（找到匹配的 '>' 或 '/>'）
fn find_end_of_opening_tag(content: &str, start: usize) -> Option<usize> {
    let bytes = content.as_bytes();
    let mut pos = start + 1; // 跳过 '<'

    let mut in_quote = false;
    let mut quote_char = b'\0';

    while pos < bytes.len() {
        let c = bytes[pos];

        // 处理引号内的内容
        if c == b'"' || c == b'\'' {
            if !in_quote {
                in_quote = true;
                quote_char = c;
            } else if c == quote_char {
                in_quote = false;
            }
        }

        // 在引号外查找结束标记
        if !in_quote {
            if c == b'>' {
                return Some(pos + 1);
            }
            // 检查自闭合标签的 '/>'
            if c == b'/' && pos + 1 < bytes.len() && bytes[pos + 1] == b'>' {
                return Some(pos + 2);
            }
        }

        pos += 1;
    }

    None
}

/// 检查是否是自闭合标签
fn is_self_closing_tag(content: &str, start: usize, end: usize) -> bool {
    if end < 2 || end > content.len() {
        return false;
    }

    let bytes = content.as_bytes();

    // 检查是否以 '/>' 结尾
    if end >= 2 && bytes[end - 2] == b'/' && bytes[end - 1] == b'>' {
        return true;
    }

    // 检查是否是已知的自闭合标签（没有单独的结束标签）
    if let Some(tag_name) = extract_tag_name(content, start + 1) {
        let self_closing_tags = vec![
            "area", "base", "br", "col", "embed", "hr", "img", "input",
            "link", "meta", "param", "source", "track", "wbr"
        ];
        self_closing_tags.contains(&tag_name.as_str())
    } else {
        false
    }
}

/// 将字符偏移转换为字节偏移
fn char_offset_to_byte_offset(source: &str, char_offset: usize) -> usize {
    let mut char_count = 0;
    for (byte_offset, _) in source.char_indices() {
        if char_count == char_offset {
            return byte_offset;
        }
        char_count += 1;
    }
    source.len()
}

/// 标签文本对象
///
/// 支持 `it` (inner tag) 和 `at` (around tag)
/// - `it`: 选中标签内容（不包含开始标签和结束标签）
/// - `at`: 选中整个标签（包含开始标签和结束标签）
pub fn textobject_tag(
    content: &[String],
    range: Range,
    textobject: TextObject,
) -> Range {
    let cursor_offset = range.cursor();
    let total = content_len(content);

    if total == 0 {
        return Range::point(0);
    }

    // 查找标签范围
    let (tag_start, tag_end) = match find_tag_range(content, cursor_offset) {
        Some(range) => range,
        None => return range,
    };

    // 将字节偏移转换为字符偏移
    let content_str = &content.join("\n");
    let start_char_offset = byte_offset_to_char_offset(content_str, tag_start);
    let end_char_offset = byte_offset_to_char_offset(content_str, tag_end);

    match textobject {
        TextObject::Inside => {
            // Inner 模式：排除开始标签和结束标签
            // 需要找到内容区域的起始和结束位置
            if let Some((content_start, content_end)) = find_tag_content_range(content, tag_start, tag_end) {
                Range::new(content_start, content_end)
            } else {
                // 如果无法找到内容区域，返回整个标签
                Range::new(start_char_offset, end_char_offset)
            }
        }
        TextObject::Around => {
            // Around 模式：包含整个标签（开始标签 + 内容 + 结束标签）
            Range::new(start_char_offset, end_char_offset)
        }
    }
}

/// 查找标签内容区域的范围（不包含开始标签和结束标签）
fn find_tag_content_range(content: &[String], tag_start: usize, tag_end: usize) -> Option<(usize, usize)> {
    let content_str = &content.join("\n");

    // 找到开始标签的结束位置（>）
    let mut pos = tag_start;
    let mut found_gt = false;
    while pos < tag_end && pos < content_str.len() {
        if content_str.as_bytes()[pos] == b'>' {
            found_gt = true;
            pos += 1;
            break;
        }
        pos += 1;
    }

    if !found_gt {
        return None;
    }

    let content_start = byte_offset_to_char_offset(content_str, pos);

    // 找到结束标签的开始位置（从 tag_end 向前找 <）
    let mut pos = tag_end;
    let mut found_lt = false;
    while pos > tag_start && pos > 0 {
        pos -= 1;
        if content_str.as_bytes()[pos] == b'<' {
            // 检查是否是 </
            if pos + 1 < content_str.len() && content_str.as_bytes()[pos + 1] == b'/' {
                found_lt = true;
                break;
            }
        }
    }

    if !found_lt {
        // 可能是自闭合标签，没有内容
        return None;
    }

    let content_end = byte_offset_to_char_offset(content_str, pos);

    if content_start >= content_end {
        return None;
    }

    Some((content_start, content_end))
}

/// 段落文本对象
///
/// 支持 `ip` (inner paragraph) 和 `ap` (around paragraph)
/// - `ip`: 选中段落内容（不包含前后的空白行）
/// - `ap`: 选中段落内容加上前后的空白行
pub fn textobject_paragraph(
    content: &[String],
    range: Range,
    textobject: TextObject,
) -> Range {
    use crate::features::vim_editor::line_utils;

    let cursor_offset = range.cursor();

    // 获取当前光标位置
    let (cursor_row, _) = offset_to_pos(content, cursor_offset);

    // 找到段落边界
    let start_row = line_utils::find_paragraph_start(content, cursor_row);
    let end_row = line_utils::find_paragraph_end(content, cursor_row);

    // 计算偏移量
    let start_offset = pos_to_offset(content, start_row, 0);
    let end_offset = pos_to_offset(content, end_row, line_len(content, end_row));

    match textobject {
        TextObject::Inside => {
            // Inner 模式：只选中段落内容
            Range::new(start_offset, end_offset)
        }
        TextObject::Around => {
            // Around 模式：包含前后的空白行
            let before = if start_row > 0 { 1 } else { 0 };
            let after = if end_row + 1 < content.len() { 1 } else { 0 };

            let s = if before > 0 {
                pos_to_offset(content, start_row.saturating_sub(1), 0)
            } else {
                start_offset
            };

            let e = if after > 0 {
                pos_to_offset(content, end_row + 1, line_len(content, end_row + 1))
            } else {
                end_offset
            };

            Range::new(s, e)
        }
    }
}

/// 将字节偏移转换为字符偏移
fn byte_offset_to_char_offset(source: &str, byte_offset: usize) -> usize {
    source.char_indices()
        .map(|(char_offset, _)| char_offset)
        .find(|&char_offset| char_offset >= byte_offset)
        .unwrap_or(source.chars().count())
}

/// 成对符号文本对象

fn content_char(content: &[String], offset: usize) -> Option<char> {
    let total = content_len(content);
    if offset >= total {
        return None;
    }
    let mut remaining = offset;
    for line in content.iter() {
        let line_len = line.chars().count();
        if remaining < line_len {
            return line.chars().nth(remaining);
        }
        remaining -= line_len;
        // 检查是否在换行符位置
        if remaining == 0 {
            return Some('\n');
        }
        remaining -= 1; // 跳过换行符
    }
    None
}

fn content_len(content: &[String]) -> usize {
    content.iter().map(|l| l.chars().count()).sum()
}

/// 从 pos 开始按 direction 搜索单词边界
fn find_word_boundary(
    content: &[String],
    mut pos: usize,
    direction: Direction,
    long: bool,
) -> usize {
    let total = content_len(content);

    let prev_category = match direction {
        Direction::Forward if pos == 0 => CharCategory::Whitespace,
        Direction::Forward => {
            content_char(content, pos.saturating_sub(1))
                .map(categorize_char)
                .unwrap_or(CharCategory::Whitespace)
        }
        Direction::Backward if pos >= total => CharCategory::Whitespace,
        Direction::Backward => {
            content_char(content, pos)
                .map(categorize_char)
                .unwrap_or(CharCategory::Whitespace)
        }
    };

    let mut prev_category = prev_category;
    let iter: Box<dyn Iterator<Item = (usize, char)>> = match direction {
        Direction::Forward => {
            Box::new((pos..total).map(move |i| (i, content_char(content, i).unwrap_or('\0'))))
        }
        Direction::Backward => {
            Box::new((0..pos).rev().map(move |i| (i, content_char(content, i).unwrap_or('\0'))))
        }
    };

    for (i, ch) in iter {
        if ch == '\0' {
            continue;
        }
        match categorize_char(ch) {
            CharCategory::Whitespace | CharCategory::Eol => {
                if direction == Direction::Backward {
                    return i + 1;
                }
                return i;
            }
            category => {
                if !long && category != prev_category && pos != 0 && pos != total {
                    if direction == Direction::Backward {
                        return i + 1;
                    }
                    return i;
                }
                match direction {
                    Direction::Forward => pos = i + 1,
                    Direction::Backward => pos = i,
                }
                prev_category = category;
            }
        }
    }

    pos
}

/// 单词文本对象
pub fn textobject_word(
    content: &[String],
    range: Range,
    textobject: TextObject,
    long: bool,
) -> Range {
    let pos = range.cursor();
    let total = content_len(content);

    if total == 0 {
        return Range::point(0);
    }

    let current_category = content_char(content, pos).map(categorize_char);

    let (word_start, word_end) = match current_category {
        // 光标在空白上：选中空白区间
        Some(CharCategory::Whitespace | CharCategory::Eol) | None => {
            let ws_start = (0..pos)
                .rev()
                .find(|&i| content_char(content, i).map_or(true, |c| !c.is_whitespace()))
                .map(|i| i + 1)
                .unwrap_or(0);
            let ws_end = (pos..total)
                .find(|&i| content_char(content, i).map_or(true, |c| !c.is_whitespace()))
                .unwrap_or(total);
            (ws_start, ws_end)
        }
        // 光标在词上：用 find_word_boundary 找词边界，限制在当前行内
        _ => {
            let (row, _) = offset_to_pos(content, pos);
            let line_start = pos_to_offset(content, row, 0);
            let line_end = pos_to_offset(content, row, line_len(content, row));

            let ws = find_word_boundary(content, pos, Direction::Backward, long)
                .max(line_start);
            let we = find_word_boundary(content, (pos + 1).min(total), Direction::Forward, long)
                .min(line_end);
            (ws, we)
        }
    };

    if word_start == word_end {
        return Range::new(word_start, word_end);
    }

    match textobject {
        TextObject::Inside => Range::new(word_start, word_end),
        TextObject::Around => {
            // 从 word_end 开始向右数空白字符
            let whitespace_count_right = (word_end..total)
                .map(|i| content_char(content, i))
                .take_while(|c| c.map_or(false, |c| c.is_whitespace()))
                .count();

            if whitespace_count_right > 0 {
                Range::new(word_start, word_end + whitespace_count_right)
            } else {
                let whitespace_count_left = (0..word_start)
                    .rev()
                    .map(|i| content_char(content, i))
                    .take_while(|c| c.map_or(false, |c| c.is_whitespace()))
                    .count();
                Range::new(word_start.saturating_sub(whitespace_count_left), word_end)
            }
        }
    }
}

/// 成对符号文本对象
pub fn textobject_pair_surround(
    content: &[String],
    range: Range,
    textobject: TextObject,
    ch: char,
    count: usize,
) -> Range {
    textobject_pair_surround_impl(content, range, textobject, Some(ch), count)
}

pub fn textobject_pair_surround_closest(
    content: &[String],
    range: Range,
    textobject: TextObject,
    count: usize,
) -> Range {
    textobject_pair_surround_impl(content, range, textobject, None, count)
}

fn textobject_pair_surround_impl(
    content: &[String],
    range: Range,
    textobject: TextObject,
    ch: Option<char>,
    count: usize,
) -> Range {
    let pair_pos = match ch {
        Some(ch) => surround::find_nth_pairs_pos(content, ch, range, count),
        None => None,
    };

    match pair_pos {
        Some((anchor, head)) => match textobject {
            TextObject::Inside => {
                if anchor < head {
                    Range::new(anchor.saturating_add(1), head)
                } else {
                    Range::new(anchor, head.saturating_add(1))
                }
            }
            TextObject::Around => {
                if anchor < head {
                    Range::new(anchor, head.saturating_add(1))
                } else {
                    Range::new(anchor.saturating_add(1), head)
                }
            }
        },
        None => range,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_editor(content: &str) -> Vec<String> {
        content.lines().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_html_tag_inner() {
        let html = r#"<div class="test">
    <p>Hello World</p>
</div>"#;

        let content = create_test_editor(html);
        let total = content_len(&content);

        // 测试光标在 "Hello World" 中间时的 it 操作
        let pos = html.find("Hello").unwrap() + 2; // "Hello" 中的某个位置
        let range = Range::point(pos);

        let result = textobject_tag(&content, range, TextObject::Inside);

        println!("\n=== HTML 标签 Inner 测试 ===");
        println!("HTML: {}", html);
        println!("光标位置: {} ('H')", pos);
        println!("选中范围: {:?}", result);

        // 应该选中 "Hello World"（不包含 <p> 和 </p>）
        let selected = &html[result.from()..result.to()];
        println!("选中内容: '{}'", selected);

        // 验证选中的内容不包含标签
        assert!(!selected.contains('<'), "选中内容不应包含开始标签");
        assert!(!selected.contains('>'), "选中内容不应包含结束标签");
        assert!(selected.contains("Hello World"), "选中内容应包含文本");
    }

    #[test]
    fn test_html_tag_around() {
        let html = r#"<div class="test">
    <p>Hello World</p>
</div>"#;

        let content = create_test_editor(html);

        // 测试光标在 "Hello World" 中间时的 at 操作
        let pos = html.find("Hello").unwrap() + 2;
        let range = Range::point(pos);

        let result = textobject_tag(&content, range, TextObject::Around);

        println!("\n=== HTML 标签 Around 测试 ===");
        println!("HTML: {}", html);
        println!("光标位置: {} ('H')", pos);
        println!("选中范围: {:?}", result);

        // 应该选中整个 <p>Hello World</p>
        let selected = &html[result.from()..result.to()];
        println!("选中内容: '{}'", selected);

        // 验证选中的内容包含标签
        assert!(selected.starts_with("<p>"), "选中内容应包含 <p>");
        assert!(selected.ends_with("</p>"), "选中内容应包含 </p>");
    }

    #[test]
    fn test_xml_tag_inner() {
        let xml = r#"<?xml version="1.0"?>
<root>
    <child id="1">Content</child>
</root>"#;

        let content = create_test_editor(xml);

        // 测试光标在 "Content" 中间时的 it 操作
        let pos = xml.find("Content").unwrap() + 2;
        let range = Range::point(pos);

        let result = textobject_tag(&content, range, TextObject::Inside);

        println!("\n=== XML 标签 Inner 测试 ===");
        println!("XML: {}", xml);
        println!("光标位置: {} ('n')", pos);
        println!("选中范围: {:?}", result);

        // 应该选中 "Content"（不包含 <child> 和 </child>）
        let selected = &xml[result.from()..result.to()];
        println!("选中内容: '{}'", selected);

        // 验证
        assert!(!selected.contains("<child"), "选中内容不应包含开始标签");
        assert!(!selected.contains("</child>"), "选中内容不应包含结束标签");
        assert!(selected.contains("Content"), "选中内容应包含文本");
    }

    #[test]
    fn test_xml_tag_around() {
        let xml = r#"<root>
    <child id="1">Content</child>
</root>"#;

        let content = create_test_editor(xml);

        // 测试光标在 "Content" 中间时的 at 操作
        let pos = xml.find("Content").unwrap() + 2;
        let range = Range::point(pos);

        let result = textobject_tag(&content, range, TextObject::Around);

        println!("\n=== XML 标签 Around 测试 ===");
        println!("XML: {}", xml);
        println!("光标位置: {} ('n')", pos);
        println!("选中范围: {:?}", result);

        // 应该选中整个 <child id="1">Content</child>
        let selected = &xml[result.from()..result.to()];
        println!("选中内容: '{}'", selected);

        // 验证
        assert!(selected.starts_with("<child"), "选中内容应包含 <child>");
        assert!(selected.ends_with("</child>"), "选中内容应包含 </child>");
    }

    #[test]
    fn test_self_closing_tag() {
        let html = r#"<div>
    <img src="test.jpg" />
</div>"#;

        let content = create_test_editor(html);

        // 测试光标在自闭合标签上
        let pos = html.find("img").unwrap() + 1;
        let range = Range::point(pos);

        let result = textobject_tag(&content, range, TextObject::Inside);

        println!("\n=== 自闭合标签测试 ===");
        println!("HTML: {}", html);
        println!("光标位置: {} ('m')", pos);
        println!("选中范围: {:?}", result);

        // 对于自闭合标签，it 和 at 应该选中相同的内容
        let selected = &html[result.from()..result.to()];
        println!("选中内容: '{}'", selected);

        // 验证选中了自闭合标签
        assert!(selected.contains("<img"), "选中内容应包含 <img>");
        assert!(selected.ends_with("/>") || selected.ends_with(" />"), "选中内容应包含 />");
    }
}
