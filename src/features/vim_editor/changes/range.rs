/// 行向量 (row, col) 与全局字符偏移 (usize) 的双向转换
///
/// `content` 以 `Vec<String>` 表示，行末不含换行符。
/// 全局偏移计算方式：前 row 行的字符数总和 + row（每行之间一个换行符） + col。
/// 每行的长度取 `line.chars().count()`，保证字符级精度。

/// 将 (row, col) 转换为全局字符偏移
pub fn pos_to_offset(content: &[String], row: usize, col: usize) -> usize {
    let mut offset = 0usize;
    for (i, line) in content.iter().enumerate() {
        if i == row {
            let line_len = line.chars().count();
            return offset + col.min(line_len);
        }
        offset += line.chars().count() + 1; // +1 for newline
    }
    offset
}

/// 将全局字符偏移转换为 (row, col)
pub fn offset_to_pos(content: &[String], offset: usize) -> (usize, usize) {
    let mut remaining = offset;
    for (row, line) in content.iter().enumerate() {
        let line_len = line.chars().count();
        if remaining < line_len {
            return (row, remaining);
        }
        remaining -= line_len;
        if remaining > 0 {
            remaining -= 1; // 跳过换行符
        }
    }
    if content.is_empty() {
        (0, 0)
    } else {
        let last_row = content.len() - 1;
        (last_row, content[last_row].chars().count())
    }
}

/// 获取内容的总字符数（不包括换行符）
pub fn total_chars(content: &[String]) -> usize {
    content.iter().map(|l| l.chars().count()).sum()
}

/// 获取内容的总字符数（包括换行符）
pub fn total_chars_with_newlines(content: &[String]) -> usize {
    if content.is_empty() {
        return 0;
    }
    let content_chars: usize = content.iter().map(|l| l.chars().count()).sum();
    content_chars + content.len() - 1 // 每行之间一个换行符
}

/// 获取第 row 行的字符数
pub fn line_len(content: &[String], row: usize) -> usize {
    content.get(row).map(|l| l.chars().count()).unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub anchor: usize,
    pub head: usize,
    pub old_visual_position: Option<(u32, u32)>,
}

impl Range {
    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head, old_visual_position: None }
    }

    pub fn point(head: usize) -> Self {
        Self::new(head, head)
    }

    #[inline]
    pub fn from(&self) -> usize {
        std::cmp::min(self.anchor, self.head)
    }

    #[inline]
    pub fn to(&self) -> usize {
        std::cmp::max(self.anchor, self.head)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.to() - self.from()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    #[inline]
    pub fn direction(&self) -> Direction {
        if self.head < self.anchor {
            Direction::Backward
        } else {
            Direction::Forward
        }
    }

    pub fn flip(&self) -> Self {
        Self {
            anchor: self.head,
            head: self.anchor,
            old_visual_position: self.old_visual_position,
        }
    }

    pub fn with_direction(self, direction: Direction) -> Self {
        if self.direction() == direction {
            self
        } else {
            self.flip()
        }
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.from() == other.from()
            || (self.to() > other.from() && other.to() > self.from())
    }

    #[inline]
    pub fn contains_range(&self, other: &Self) -> bool {
        self.from() <= other.from() && self.to() >= other.to()
    }

    pub fn contains(&self, pos: usize) -> bool {
        self.from() <= pos && pos < self.to()
    }

    /// Extend the range to cover at least `from` `to`.
    pub fn extend(&self, from: usize, to: usize) -> Self {
        debug_assert!(from <= to);
        if self.anchor <= self.head {
            Self {
                anchor: self.anchor.min(from),
                head: self.head.max(to),
                old_visual_position: None,
            }
        } else {
            Self {
                anchor: self.anchor.max(to),
                head: self.head.min(from),
                old_visual_position: None,
            }
        }
    }

    /// Returns a range that encompasses both input ranges.
    pub fn merge(&self, other: Self) -> Self {
        if self.anchor > self.head && other.anchor > other.head {
            Range {
                anchor: self.anchor.max(other.anchor),
                head: self.head.min(other.head),
                old_visual_position: None,
            }
        } else {
            Range {
                anchor: self.from().min(other.from()),
                head: self.to().max(other.to()),
                old_visual_position: None,
            }
        }
    }

    /// 获取光标所在的全局偏移（block cursor 左边缘）
    pub fn cursor(&self) -> usize {
        if self.head > self.anchor {
            self.head.saturating_sub(1)
        } else {
            self.head
        }
    }

    /// 获取行号（基于 content）
    pub fn cursor_line(&self, content: &[String]) -> usize {
        let (row, _) = offset_to_pos(content, self.cursor());
        row
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

impl From<(usize, usize)> for Range {
    fn from((anchor, head): (usize, usize)) -> Self {
        Self::new(anchor, head)
    }
}
