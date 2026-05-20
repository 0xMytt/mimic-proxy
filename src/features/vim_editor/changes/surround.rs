use super::range::{total_chars_with_newlines, Direction, Range};

const PAIRS: [(char, char); 13] = [
    ('(', ')'),
    ('{', '}'),
    ('[', ']'),
    ('<', '>'),
    ('\u{2018}', '\u{2019}'), // ‘’ (curly single quotes)
    ('\u{201C}', '\u{201D}'), // “” (curly double quotes)
    ('\u{00AB}', '\u{00BB}'), // «»
    ('\u{300C}', '\u{300D}'), // 「」
    ('\u{FF08}', '\u{FF09}'), // （）
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
    ('|', '|'),
];

pub fn is_open_bracket(ch: char) -> bool {
    PAIRS.iter().any(|(l, _)| *l == ch)
}

pub fn is_close_bracket(ch: char) -> bool {
    PAIRS.iter().any(|(_, r)| *r == ch)
}

pub fn get_pair(ch: char) -> (char, char) {
    PAIRS
        .iter()
        .copied()
        .find(|(l, r)| *l == ch || *r == ch)
        .unwrap_or((ch, ch))
}

fn content_char(content: &[String], offset: usize) -> Option<char> {
    let total = total_chars_with_newlines(content);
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
        if remaining == 0 {
            return Some('\n');
        }
        remaining -= 1;
    }
    None
}

/// 从 pos 向前（左）查找第 n 个 open 字符，考虑嵌套深度
fn find_nth_open_pair(
    content: &[String],
    open: char,
    close: char,
    mut pos: usize,
    n: usize,
) -> Option<usize> {
    let total = total_chars_with_newlines(content);
    if pos >= total {
        return None;
    }

    if content_char(content, pos)? == open {
        return Some(pos);
    }

    for _ in 0..n {
        let mut step_over = 0usize;
        loop {
            if pos == 0 {
                return None;
            }
            pos = pos.saturating_sub(1);
            let c = content_char(content, pos)?;
            if c == close {
                step_over += 1;
            } else if c == open {
                if step_over == 0 {
                    break;
                }
                step_over = step_over.saturating_sub(1);
            }
        }
    }
    Some(pos)
}

/// 从 pos 向后（右）查找第 n 个 close 字符，考虑嵌套深度
fn find_nth_close_pair(
    content: &[String],
    open: char,
    close: char,
    mut pos: usize,
    n: usize,
) -> Option<usize> {
    let total = total_chars_with_newlines(content);
    if pos >= total {
        return None;
    }

    if content_char(content, pos)? == close {
        return Some(pos);
    }

    for _ in 0..n {
        let mut step_over = 0usize;
        loop {
            pos += 1;
            if pos >= total {
                return None;
            }
            let c = content_char(content, pos)?;
            if c == open {
                step_over += 1;
            } else if c == close {
                if step_over == 0 {
                    break;
                }
                step_over = step_over.saturating_sub(1);
            }
        }
    }
    Some(pos)
}

/// 从 pos 向前（左）查找第 n 个指定字符（用于同字符成对，如引号）
fn find_nth_char_backward(content: &[String], ch: char, pos: usize, n: usize) -> Option<usize> {
    let mut count = 0usize;
    for i in (0..pos).rev() {
        if content_char(content, i)? == ch {
            count += 1;
            if count == n {
                return Some(i);
            }
        }
    }
    None
}

/// 从 pos 向后（右）查找第 n 个指定字符（用于同字符成对，如引号）
fn find_nth_char_forward(content: &[String], ch: char, pos: usize, n: usize) -> Option<usize> {
    let total = total_chars_with_newlines(content);
    let mut count = 0usize;
    for i in pos..total {
        if content_char(content, i)? == ch {
            count += 1;
            if count == n {
                return Some(i);
            }
        }
    }
    None
}

/// 查找光标附近第 n 对成对符号的位置（考虑嵌套深度）
pub fn find_nth_pairs_pos(
    content: &[String],
    ch: char,
    range: Range,
    n: usize,
) -> Option<(usize, usize)> {
    let total = total_chars_with_newlines(content);
    if total < 2 {
        return None;
    }
    if range.to() >= total {
        return None;
    }

    let (open, close) = get_pair(ch);
    let pos = range.cursor();

    if open == close {
        let open_pos = find_nth_char_backward(content, open, pos, n)?;
        let close_pos = find_nth_char_forward(content, close, open_pos + 1, 1)?;
        match range.direction() {
            Direction::Forward => Some((open_pos, close_pos)),
            Direction::Backward => Some((close_pos, open_pos)),
        }
    } else {
        let open_pos = find_nth_open_pair(content, open, close, pos, n)?;
        let close_pos = find_nth_close_pair(content, open, close, pos, n)?;
        match range.direction() {
            Direction::Forward => Some((open_pos, close_pos)),
            Direction::Backward => Some((close_pos, open_pos)),
        }
    }
}
