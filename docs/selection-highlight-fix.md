# VimEditor 选择高亮修复

## 问题描述

VimEditor 在多行 Selection 下的高亮逻辑存在问题，尤其是在 SELECT 模式下。经常在每一行 Selection 范围的尾部没有进行高亮。

## 根本原因

原始实现使用**矩形判断**逻辑来检测字符是否在选择范围内：

```rust
let is_visual = if let Some((start_row, start_col)) = editor.visual_start() {
    let (end_row, end_col) = (editor.cursor_row(), editor.cursor_col());
    let (min_row, max_row) = (start_row.min(end_row), start_row.max(end_row));
    let (min_col, max_col) = (start_col.min(end_col), start_col.max(end_col));
    row >= min_row && row <= max_row && col >= min_col && col <= max_col
} else {
    false
};
```

**问题**：这个逻辑假设选择范围是一个矩形，将 `min_col` 和 `max_col` 应用于所有行。但实际选择是**基于字符索引**的范围，而非矩形。

例如：
- 选择从第 0 行第 5 列到第 2 行第 3 列
- 原始逻辑会认为第 1 行的 0-3 列都不在选择范围内（因为 `min_col=3`, `max_col=5`）
- 但实际上第 1 行的所有字符都应该被选中

## 解决方案

参考 Helix 的实现，改为使用**字符索引范围**来判断选择：

1. **新增 `row_col_to_char_index` 方法**：将行列坐标转换为字符索引
2. **新增 `is_in_selection_range` 方法**：基于字符索引范围判断是否在选择中
3. **修改 `render_plain_line` 和 `create_span`**：使用新的判断逻辑

### 关键代码

```rust
/// 将行列坐标转换为字符索引（类似 Helix 的 line_to_char）
fn row_col_to_char_index(editor: &VimEditor, row: usize, col: usize) -> usize {
    let content = editor.content_lines();
    let mut char_idx = 0;
    for r in 0..row {
        if r < content.len() {
            char_idx += content[r].chars().count() + 1; // +1 for newline
        }
    }
    char_idx + col.min(if row < content.len() { content[row].chars().count() } else { 0 })
}

/// 检查字符索引是否在选择范围内（基于字符索引，类似 Helix 的 Range::contains）
fn is_in_selection_range(editor: &VimEditor, row: usize, col: usize) -> bool {
    if let Some((start_row, start_col)) = editor.visual_start() {
        let (end_row, end_col) = (editor.cursor_row(), editor.cursor_col());

        let start_idx = Self::row_col_to_char_index(editor, start_row, start_col);
        let end_idx = Self::row_col_to_char_index(editor, end_row, end_col);

        let current_idx = Self::row_col_to_char_index(editor, row, col);

        let (from, to) = if start_idx <= end_idx {
            (start_idx, end_idx)
        } else {
            (end_idx, start_idx)
        };

        current_idx >= from && current_idx <= to
    } else {
        false
    }
}
```

## 测试

添加了单元测试验证字符索引转换的正确性：

```rust
#[test]
fn test_row_col_to_char_index() {
    let editor = create_test_editor();

    // 第一行（line 0）第 0 列应该是 0
    assert_eq!(EditorRenderer::row_col_to_char_index(&editor, 0, 0), 0);

    // 第二行（line 1）第 0 列应该是 7（line 0 的 6 个字符 + 1 个换行符）
    assert_eq!(EditorRenderer::row_col_to_char_index(&editor, 1, 0), 7);

    // 第三行（line 2）第 0 列应该是 14（前两行各 6 字符 + 2 个换行符）
    assert_eq!(EditorRenderer::row_col_to_char_index(&editor, 2, 0), 14);
}
```

## 效果

修复后，多行选择的高亮行为与 Helix 一致：
- 每行的选择范围基于字符索引，而非矩形
- SELECT 模式下每行选择范围的尾部都能正确高亮
- 支持正向和反向选择

## 参考

- Helix 选择高亮实现：`helix-term/src/ui/editor.rs::doc_selection_highlights`
- Helix Range 结构：`helix-core/src/selection.rs`
- Helix OverlayHighlights：`helix-core/src/syntax.rs`
