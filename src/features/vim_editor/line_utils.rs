use ropey::Rope;

/// 行相关的工具函数
/// 提供行边界检查、位置获取等基础功能，供多个模块共享使用

/// 判断是否存在上一行
pub fn has_prev_row(_content: &Rope, row: usize) -> bool {
    row > 0
}

/// 判断是否存在下一行
pub fn has_next_row(content: &Rope, row: usize) -> bool {
    row + 1 < content.len_lines()
}

/// 获取上一行的行末位置（列号）
/// 返回 None 表示没有上一行
pub fn get_prev_row_end(content: &Rope, row: usize) -> Option<usize> {
    if !has_prev_row(content, row) {
        return None;
    }
    let prev_row = row - 1;
    Some(get_line_len(content, prev_row))
}

/// 获取上一行的行首位置（总是 0）
/// 返回 None 表示没有上一行
pub fn get_prev_row_start(content: &Rope, row: usize) -> Option<usize> {
    if has_prev_row(content, row) {
        Some(0)
    } else {
        None
    }
}

/// 获取下一行的行末位置（列号）
/// 返回 None 表示没有下一行
pub fn get_next_row_end(content: &Rope, row: usize) -> Option<usize> {
    if !has_next_row(content, row) {
        return None;
    }
    let next_row = row + 1;
    Some(get_line_len(content, next_row))
}

/// 获取下一行的行首位置（总是 0）
/// 返回 None 表示没有下一行
pub fn get_next_row_start(content: &Rope, row: usize) -> Option<usize> {
    if has_next_row(content, row) {
        Some(0)
    } else {
        None
    }
}

/// 获取指定行的长度（字符数）
pub fn get_line_len(content: &Rope, row: usize) -> usize {
    if row >= content.len_lines() {
        return 0;
    }
    let line = content.line(row);
    let len = line.len_chars();
    // Rope::line() includes trailing \n, subtract it
    if len > 0 && line.char(len - 1) == '\n' {
        len - 1
    } else {
        len
    }
}

/// 获取指定行的内容（String），去掉末尾 \n
pub fn line_content(rope: &Rope, row: usize) -> String {
    if row >= rope.len_lines() {
        return String::new();
    }
    let line = rope.line(row);
    let len = line.len_chars();
    if len > 0 && line.char(len - 1) == '\n' {
        line.slice(0..len - 1).to_string()
    } else {
        line.to_string()
    }
}

/// 获取行范围的内容，每行去掉末尾 \n，用 \n 重新拼接
pub fn lines_content(rope: &Rope, range: std::ops::Range<usize>) -> String {
    if range.start >= rope.len_lines() {
        return String::new();
    }
    let end = range.end.min(rope.len_lines());
    (range.start..end).map(|i| line_content(rope, i)).collect::<Vec<_>>().join("\n")
}

/// 判断指定行是否为空行（完全没有内容）
pub fn is_line_empty(content: &Rope, row: usize) -> bool {
    if row >= content.len_lines() {
        return false;
    }
    let line = content.line(row);
    let len = line.len_chars();
    // Rope::line() includes \n, so empty line is either 0 chars or just \n
    len == 0 || (len == 1 && line.char(0) == '\n')
}

/// 判断指定行是否为空白行（只包含空白字符）
pub fn is_blank_line(content: &Rope, row: usize) -> bool {
    if row >= content.len_lines() {
        return false;
    }
    content.line(row).to_string().trim().is_empty()
}

/// 查找段落起始行
/// 段落是由空白行分隔的连续非空行
pub fn find_paragraph_start(content: &Rope, row: usize) -> usize {
    if row >= content.len_lines() {
        return 0;
    }

    let mut current_row = row;
    while current_row > 0 {
        let prev_row = current_row - 1;
        if is_blank_line(content, prev_row) {
            break;
        }
        current_row = prev_row;
    }
    current_row
}

/// 查找段落结束行
pub fn find_paragraph_end(content: &Rope, row: usize) -> usize {
    if row >= content.len_lines() {
        return content.len_lines().saturating_sub(1);
    }

    let mut current_row = row;
    while current_row + 1 < content.len_lines() {
        let next_row = current_row + 1;
        if is_blank_line(content, next_row) {
            break;
        }
        current_row = next_row;
    }
    current_row
}

/// 移动到上一个段落开头（Vim 的 [ 命令）
/// 返回新的 (row, col)，如果无法移动返回 None
/// 跳转到段落第一行行首，如果已经在段落第一行则跳转到上一个段落第一行
pub fn move_to_prev_paragraph(content: &Rope, row: usize, col: usize) -> Option<(usize, usize)> {
    if content.len_lines() == 0 {
        return None;
    }

    // 如果当前在空白行，先跳过空白行
    let mut current_row = row;
    if is_blank_line(content, current_row) {
        while current_row > 0 && is_blank_line(content, current_row) {
            current_row -= 1;
        }
        if is_blank_line(content, current_row) {
            // 全是空白行
            return Some((current_row, 0));
        }
    }

    // 找到当前段落的起始行和结束行
    let para_start = find_paragraph_start(content, current_row);
    let _para_end = find_paragraph_end(content, current_row);

    // 判断是否在段落第一行开头
    let at_para_start = current_row == para_start && col == 0;

    if at_para_start {
        // 已经在段落第一行开头，去找上一个段落的第一行
        if para_start == 0 {
            // 已经是第一段落，保持不变
            return Some((para_start, 0));
        }
        // 跳过空白行找上一个段落
        let mut prev_row = para_start.saturating_sub(1);
        while prev_row > 0 && is_blank_line(content, prev_row) {
            prev_row -= 1;
        }
        if is_blank_line(content, prev_row) {
            Some((0, 0))
        } else {
            let prev_para_start = find_paragraph_start(content, prev_row);
            Some((prev_para_start, 0))
        }
    } else {
        // 不在段落第一行开头，移动到当前段落开头
        Some((para_start, 0))
    }
}

/// 移动到下一个段落末尾（Vim 的 ] 命令）
/// 返回新的 (row, col)，如果无法移动返回 None
/// 跳转到段落最后一行末尾，如果已经在段落最后一行末尾则跳转到下一段
pub fn move_to_next_paragraph(content: &Rope, row: usize, col: usize) -> Option<(usize, usize)> {
    if content.len_lines() == 0 {
        return None;
    }

    // 如果当前在空白行，先跳过空白行找下一个段落
    let mut current_row = row;
    if is_blank_line(content, current_row) {
        while current_row + 1 < content.len_lines() && is_blank_line(content, current_row) {
            current_row += 1;
        }
        // 跳过所有连续空白行
        while current_row < content.len_lines() && is_blank_line(content, current_row) {
            current_row += 1;
        }
        if current_row >= content.len_lines() {
            let last_row = content.len_lines().saturating_sub(1);
            let last_col = get_line_len(content, last_row);
            return Some((last_row, last_col));
        }
        // 找到该段落的末尾（最后一行行末）
    let para_end = find_paragraph_end(content, current_row);
        let para_end_col = get_line_len(content, para_end);
        return Some((para_end, para_end_col));
    }

    // 找到当前段落的结尾
    let para_end = find_paragraph_end(content, current_row);
    let para_end_col = get_line_len(content, para_end);

    // 判断是否在段落最后一行末尾
    let at_para_end = current_row == para_end && col == para_end_col;

    if at_para_end {
        // 已经在段落最后一行末尾，去找下一个段落的最后一行末尾
        if para_end + 1 >= content.len_lines() {
            // 已经是最后段落，保持不变
            return Some((para_end, para_end_col));
        }
        // 跳过空白行找下一个段落
        let mut next_row = para_end + 1;
        while next_row < content.len_lines() && is_blank_line(content, next_row) {
            next_row += 1;
        }
        if next_row < content.len_lines() {
            let next_para_end = find_paragraph_end(content, next_row);
            let next_para_end_col = get_line_len(content, next_para_end);
            Some((next_para_end, next_para_end_col))
        } else {
            let last_row = content.len_lines().saturating_sub(1);
            let last_col = get_line_len(content, last_row);
            Some((last_row, last_col))
        }
    } else {
        // 不在段落最后一行末尾，移动到当前段落末尾
        Some((para_end, para_end_col))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_content(lines: &[&str]) -> Rope {
        lines.join("\n").into()
    }

    #[test]
    fn test_has_prev_row() {
        let content = create_test_content(&["line1", "line2", "line3"]);

        assert!(!has_prev_row(&content, 0));
        assert!(has_prev_row(&content, 1));
        assert!(has_prev_row(&content, 2));
    }

    #[test]
    fn test_has_next_row() {
        let content = create_test_content(&["line1", "line2", "line3"]);

        assert!(has_next_row(&content, 0));
        assert!(has_next_row(&content, 1));
        assert!(!has_next_row(&content, 2));
    }

    #[test]
    fn test_get_prev_row_end() {
        let content = create_test_content(&["hello", "world", "test"]);
        eprintln!("DEBUG: len_lines={}", content.len_lines());
        for i in 0..content.len_lines() {
            let line = content.line(i);
            eprintln!("DEBUG: line {}: '{}' len_chars={} len_bytes={}", i, line, line.len_chars(), line.len_bytes());
        }

        assert_eq!(get_prev_row_end(&content, 0), None);
        assert_eq!(get_prev_row_end(&content, 1), Some(5)); // "hello"
        assert_eq!(get_prev_row_end(&content, 2), Some(5)); // "world"
    }

    #[test]
    fn test_get_next_row_end() {
        let content = create_test_content(&["hello", "world", "test"]);

        assert_eq!(get_next_row_end(&content, 0), Some(5)); // "world"
        assert_eq!(get_next_row_end(&content, 1), Some(4)); // "test"
        assert_eq!(get_next_row_end(&content, 2), None);
    }

    #[test]
    fn test_is_blank_line() {
        let content = create_test_content(&["", "  ", "hello", "  \t  ", "world"]);

        assert!(is_blank_line(&content, 0));
        assert!(is_blank_line(&content, 1));
        assert!(!is_blank_line(&content, 2));
        assert!(is_blank_line(&content, 3));
        assert!(!is_blank_line(&content, 4));
    }

    #[test]
    fn test_find_paragraph_boundaries() {
        let content = create_test_content(&[
            "line1",
            "line2",
            "",
            "line3",
            "line4",
            "line5",
            "",
            "line6",
        ]);

        // 第一段落
        assert_eq!(find_paragraph_start(&content, 0), 0);
        assert_eq!(find_paragraph_end(&content, 0), 1);

        // 第二段落
        assert_eq!(find_paragraph_start(&content, 3), 3);
        assert_eq!(find_paragraph_end(&content, 5), 5);

        // 第三段落
        assert_eq!(find_paragraph_start(&content, 7), 7);
        assert_eq!(find_paragraph_end(&content, 7), 7);
    }

    #[test]
    fn test_move_to_prev_paragraph() {
        let content = create_test_content(&[
            "line1",
            "line2",
            "",
            "line3",
            "line4",
            "",
            "line5",
        ]);

        // 从第二段落中间移动（应该到当前段落开头）
        let result = move_to_prev_paragraph(&content, 4, 2);
        assert_eq!(result, Some((3, 0)));

        // 从第二段落开头移动（应该到第一段落开头）
        let result = move_to_prev_paragraph(&content, 3, 0);
        assert_eq!(result, Some((0, 0)));

        // 从第一段落开头移动（应该保持在第一段落开头）
        let result = move_to_prev_paragraph(&content, 0, 0);
        assert_eq!(result, Some((0, 0)));

        // 从空白行移动（应该到上一段落开头）
        let result = move_to_prev_paragraph(&content, 5, 0);
        assert_eq!(result, Some((3, 0)));
    }

    #[test]
    fn test_move_to_next_paragraph() {
        let content = create_test_content(&[
            "line1",
            "line2",
            "",
            "line3",
            "line4",
            "",
            "line5",
        ]);

        // 从第一段落开头移动（应该到当前段落末尾）
        let result = move_to_next_paragraph(&content, 0, 0);
        assert_eq!(result, Some((1, 5))); // "line2" 长度为5

        // 从第一段落末尾移动（应该到下一段落末尾）
        let result = move_to_next_paragraph(&content, 1, 5);
        assert_eq!(result, Some((4, 5))); // "line4" 长度为5

        // 从空白行移动（应该到下一段落末尾）
        let result = move_to_next_paragraph(&content, 2, 0);
        assert_eq!(result, Some((4, 5)));

        // 从最后段落末尾移动（应该保持在最后段落末尾）
        let result = move_to_next_paragraph(&content, 6, 5);
        assert_eq!(result, Some((6, 5)));
    }
}
