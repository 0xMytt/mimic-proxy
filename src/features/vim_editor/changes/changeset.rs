/// 基于 Helix 模型的增量变更系统
///
/// 用 Retain/Delete/Insert 操作表示文本变更，而非存储全量快照。

/// 单次变更操作
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    /// 保留 n 个字符
    Retain(usize),
    /// 删除 n 个字符
    Delete(usize),
    /// 插入字符串
    Insert(String),
}

/// 变更集：一组有序操作，将源字符串转换为目标字符串
#[derive(Debug, Clone)]
pub struct ChangeSet {
    pub operations: Vec<Operation>,
    /// 应用此变更集所需的源文档长度（字符数）
    pub expected_len: usize,
}

impl ChangeSet {
    /// 创建空变更集（无操作）
    pub fn new(expected_len: usize) -> Self {
        Self {
            operations: Vec::new(),
            expected_len,
        }
    }

    /// 应用此变更集后得到的目标文档长度
    pub fn result_len(&self) -> usize {
        let mut len = 0;
        for op in &self.operations {
            match op {
                Operation::Retain(n) => len += n,
                Operation::Delete(_) => {}
                Operation::Insert(s) => len += s.chars().count(),
            }
        }
        len
    }

    /// 将变更集应用到源字符串，返回新字符串
    pub fn apply_to_string(&self, source: &str) -> String {
        let src_chars: Vec<char> = source.chars().collect();
        let mut output = String::with_capacity(self.result_len());
        let mut pos = 0;

        for op in &self.operations {
            match op {
                Operation::Retain(n) => {
                    for _ in 0..*n {
                        if pos < src_chars.len() {
                            output.push(src_chars[pos]);
                            pos += 1;
                        }
                    }
                }
                Operation::Delete(n) => {
                    pos = pos.saturating_add(*n).min(src_chars.len());
                }
                Operation::Insert(s) => {
                    output.push_str(s);
                }
            }
        }

        output
    }
}

/// 计算将 `old` 转换为 `new` 的变更集
///
/// 使用公共前缀/后缀算法，适用于局部编辑场景（undo/redo）。
pub fn build_changeset(old: &str, new: &str) -> ChangeSet {
    let old_chars: Vec<char> = old.chars().collect();
    let new_chars: Vec<char> = new.chars().collect();
    let old_len = old_chars.len();
    let new_len = new_chars.len();

    if old_len == 0 && new_len == 0 {
        return ChangeSet::new(0);
    }

    // 找公共前缀
    let prefix = old_chars
        .iter()
        .zip(new_chars.iter())
        .take_while(|(a, b)| a == b)
        .count();

    // 在前缀之后的区域找公共后缀
    let suffix = old_chars[prefix..]
        .iter()
        .rev()
        .zip(new_chars[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();

    let mut ops = Vec::new();

    if prefix > 0 {
        ops.push(Operation::Retain(prefix));
    }

    let old_deleted = old_len.saturating_sub(prefix + suffix);
    let new_inserted = new_len.saturating_sub(prefix + suffix);

    if old_deleted > 0 {
        ops.push(Operation::Delete(old_deleted));
    }

    if new_inserted > 0 {
        let inserted: String = new_chars[prefix..prefix + new_inserted].iter().collect();
        ops.push(Operation::Insert(inserted));
    }

    if suffix > 0 {
        ops.push(Operation::Retain(suffix));
    }

    ChangeSet {
        operations: ops,
        expected_len: old_len,
    }
}

/// 计算变更集的逆（用于 Undo）
///
/// `original` 是应用 `cs` 之前的原始文档内容。
pub fn invert_changeset(cs: &ChangeSet, original: &str) -> ChangeSet {
    let src_chars: Vec<char> = original.chars().collect();
    let mut ops = Vec::new();
    let mut pos = 0;

    for op in &cs.operations {
        match op {
            Operation::Retain(n) => {
                ops.push(Operation::Retain(*n));
                pos += n;
            }
            Operation::Delete(n) => {
                let text: String = src_chars[pos..pos + n].iter().collect();
                ops.push(Operation::Insert(text));
                pos += n;
            }
            Operation::Insert(s) => {
                let n = s.chars().count();
                ops.push(Operation::Delete(n));
            }
        }
    }

    ChangeSet {
        operations: ops,
        expected_len: cs.result_len(),
    }
}

/// 事务：变更集 + 光标/选区/搜索信息
#[derive(Debug, Clone)]
pub struct Transaction {
    pub changeset: ChangeSet,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub visual_start: Option<(usize, usize)>,
    pub search_matches: Vec<(usize, usize, usize)>,
    pub current_match_index: Option<usize>,
}

impl Transaction {
    /// 创建空事务（无变更）
    pub fn empty() -> Self {
        Self {
            changeset: ChangeSet::new(0),
            cursor_row: 0,
            cursor_col: 0,
            visual_start: None,
            search_matches: Vec::new(),
            current_match_index: None,
        }
    }

    /// 将事务应用到 `Vec<String>` 内容，同时恢复光标/选区/搜索状态
    pub fn apply(&self, content: &mut Vec<String>, cursor_row: &mut usize, cursor_col: &mut usize, visual_start: &mut Option<(usize, usize)>,
                 search_matches: &mut Vec<(usize, usize, usize)>, current_match_index: &mut Option<usize>) {
        let old_str = content.join("\n");
        let new_str = self.changeset.apply_to_string(&old_str);

        *content = if new_str.is_empty() {
            vec![String::new()]
        } else {
            new_str.split('\n').map(|l| l.to_string()).collect()
        };

        *cursor_row = self.cursor_row.min(content.len().saturating_sub(1));
        let row_len = content[*cursor_row].chars().count();
        *cursor_col = self.cursor_col.min(row_len);
        *visual_start = self.visual_start;
        *search_matches = self.search_matches.clone();
        *current_match_index = self.current_match_index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(old: &str, new: &str) {
        let cs = build_changeset(old, new);
        let result = cs.apply_to_string(old);
        assert_eq!(result, new, "forward diff failed: {:?}", cs);
        let inv = invert_changeset(&cs, old);
        let back = inv.apply_to_string(&result);
        assert_eq!(back, old, "inverse diff failed: old={:?} new={:?} inv={:?}", old, new, inv);
    }

    #[test]
    fn test_simple_insert() {
        roundtrip("abc", "abcXYZ");
    }

    #[test]
    fn test_simple_delete() {
        roundtrip("abcXYZdef", "abcdef");
    }

    #[test]
    fn test_replace() {
        roundtrip("hello world", "hello everyone");
    }

    #[test]
    fn test_insert_line() {
        roundtrip("ab\ncd", "ab\nXY\ncd");
    }

    #[test]
    fn test_delete_line() {
        roundtrip("a\nb\nc", "a\nc");
    }

    #[test]
    fn test_empty() {
        roundtrip("", "");
    }

    #[test]
    fn test_from_empty() {
        roundtrip("", "hello\nworld");
    }

    #[test]
    fn test_to_empty() {
        roundtrip("hello\nworld", "");
    }

    #[test]
    fn test_prefix_suffix_same() {
        roundtrip("abcdefgh", "abcXYZgh");
    }

    #[test]
    fn test_multiline_replace() {
        roundtrip("line one\nline two\nline three", "line one\nmodified\nline three");
    }

    #[test]
    fn test_full_replace() {
        roundtrip("old content", "completely different");
    }

    #[test]
    fn test_insert_at_start() {
        roundtrip("world", "hello world");
    }

    #[test]
    fn test_append_at_end() {
        roundtrip("hello", "hello world");
    }

    #[test]
    fn test_delete_at_start() {
        roundtrip("hello world", "world");
    }

    #[test]
    fn test_delete_at_end() {
        roundtrip("hello world", "hello");
    }
}
