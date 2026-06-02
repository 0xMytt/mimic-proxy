# 语义节点渲染重构方案

## 目标

用 tree-sitter 语义节点遍历替换扁平事件+二分查找的渲染方式，从根本上消除坐标转换问题。

## 现状问题

`GraphemeStyleProvider` 的工作方式：
1. `HttpSyntax::highlight_iter()` 返回 `Vec<HighlightEvent>`（byte start, byte end, capture_index）
2. `build_header_events()` 将 byte 位置 → char_idx 位置，把 capture_index → Style
3. 渲染时逐字符二分查找 `header_style_at(char_idx)` 确定样式

**问题**：每个步骤都涉及手动坐标转换，并且丢失了语义信息——只知道"第 N 个字符是这个颜色"，不知道"这一片是 URL"。

## 新方案：语义节点遍历

不再从 tree-sitter 提取扁平事件流，而是在渲染循环中**直接遍历语法树**，按 `node.kind()` 查 THEME 样式，用 `node.byte_range()` 直接取原文内容。

### 核心变化

```
旧: Query → matches → events → byte_to_char → 二分查找 → 逐字符 Span
新: Query → matches → 遍历 nodes → node.kind → THEME lookup → node.byte_range → slice → Span
```

### 渲染循环伪码

```rust
fn render_grapheme_editor(editor: &VimEditor) -> Vec<Line> {
    let source = editor.get_content(); // \r\n 文本
    let split_lines: Vec<&str> = source.split("\r\n").collect();

    // 1. 获取 tree-sitter 的 node 流（header 区域）
    let header_nodes = if let Some(syntax) = editor.http_syntax() {
        collect_header_highlight_nodes(syntax, &source)
    } else {
        Vec::new()
    };

    // 2. 获取 body 样式（现成，不用改）
    let body_styles = build_body_styles(syntax, &source, &split_lines);

    for each visible line at `row`:
        let line_text = split_lines[row];
        let line_byte_offset = compute_line_byte_offset(row, &split_lines);

        // 3. 收集该行上所有语义样式片段
        let mut fragments: Vec<(Range<usize>, Style)> = Vec::new();

        // 3a. header 区域：从 tree-sitter nodes 取
        for node in &header_nodes {
            if node.byte_range overlaps this line {
                let col_start = max(0, node.start - line_byte_offset);
                let col_end = min(line_len, node.end - line_byte_offset);
                fragments.push((col_start..col_end, node.style));
            }
        }

        // 3b. body 区域：从 body_styles 取
        if let Some(line_styles) = body_styles.get(&row) {
            for (col, style) in line_styles.iter().enumerate() {
                fragments.push((col..col+1, *style));
            }
        }

        // 3c. 合并相邻同样式（可选优化）
        fragments.sort_by_key(|f| f.0.start);
        // ...

        // 4. 直接按 fragment 输出 Span
        let mut spans = Vec::new();
        let mut pos = 0;
        for (range, style) in &fragments {
            if range.start > pos {
                spans.push(Span::styled(
                    line_text[pos..range.start].to_string(),
                    default_style,
                ));
            }
            spans.push(Span::styled(
                line_text[range.start..range.end].to_string(),
                *style,
            ));
            pos = range.end;
        }
        if pos < line_text.len() {
            spans.push(Span::styled(
                line_text[pos..].to_string(),
                default_style,
            ));
        }

        // 5. 后续处理不变：highlight_url_params, apply_span_modifiers, tab, wrap, cursor
```

### 关键组件

#### `HeaderHighlightNode`
```rust
struct HeaderHighlightNode {
    start_byte: usize,
    end_byte: usize,
    style: Style,
    // 保留 capture_index 用于特殊处理（HTTP/1.1 检测）
    capture_index: u32,
}
```

#### `collect_header_highlight_nodes()`
替代 `GraphemeStyleProvider::build_header_events()`。

不再返回 `Vec<StyleSpan>`（char_idx 空间），返回 `Vec<HeaderHighlightNode>`（byte 空间）。

```rust
fn collect_header_highlight_nodes(syntax: &HttpSyntax, source: &str) -> Vec<HeaderHighlightNode> {
    let tree = syntax.tree.as_ref()?;
    let query = syntax.query.as_ref()?;
    let mut cursor = tree_sitter::QueryCursor::new();
    let mut nodes = Vec::new();

    let matches = cursor.matches(query, tree.root_node(), source.as_bytes());
    while let Some(m) = matches.next() {
        for capture in m.captures {
            let node = capture.node;
            let start = node.start_byte();
            let end = node.end_byte().min(syntax.headers_end);

            // 跳过跨行节点（或处理之）
            if is_multiline_node(node, source) { continue; }

            let style = capture_index_to_style(capture.index);
            // HTTP/1.1 特殊处理
            let style = if source[start..end] == "HTTP/1.1" {
                THEME.http_version_11
            } else {
                style
            };

            nodes.push(HeaderHighlightNode { start_byte: start, end_byte: end, style, capture_index: capture.index });
        }
    }

    nodes.sort_by_key(|n| n.start_byte);
    merge_adjacent_nodes(&mut nodes); // 合并相邻同样式
    nodes
}
```

#### 行 byte 偏移计算

不再需要 `byte_to_char_idx`。直接算 `\r\n` 空间下每行的 byte offset：

```rust
fn compute_line_byte_offsets(source: &str) -> Vec<usize> {
    let mut offsets = Vec::new();
    let mut offset = 0usize;
    for line in source.split("\r\n") {
        offsets.push(offset);
        offset += line.len() + 2; // +2 for \r\n
    }
    offsets
}
```

这是 **trivial 的加法**，没有 `\r` 减法逻辑，不需要 `char_idx` 概念。

### 删除的代码

| 代码 | 行数 | 说明 |
|------|------|------|
| `GraphemeStyleProvider` 整个结构体 | ~200 行 | 不再需要 |
| `StyleSpan` | 5 行 | 不再需要 |
| `line_char_idx()` | 8 行 | 不再需要 |
| `byte_to_char_idx()` | 6 行 | 不再需要 |
| `char_idx_to_row()` | 3 行 | 不再需要 |
| `compute_line_starts()` | 10 行 | 不再需要 |
| `header_style_at()` | 14 行 | 不再需要 |
| `body_style_at()` | 4 行 | 不再需要 |
| 旧 `build_header_events()` | 29 行 | 被 `collect_header_highlight_nodes()` 替代 |

### 新增/修改的代码

| 代码 | 行数 | 说明 |
|------|------|------|
| `HeaderHighlightNode` 结构体 | 6 行 | 替代 StyleSpan |
| `collect_header_highlight_nodes()` | ~35 行 | 替代 build_header_events |
| `compute_line_byte_offsets()` | 7 行 | 新增 |
| `render_grapheme_editor()` 改写 | ~30 行改动 | 核心循环从逐字符改片段 |
| 保留：`highlight_url_params` | 0 行 | 逻辑不变 |
| 保留：`apply_span_modifiers` | 0 行 | 逻辑不变 |
| 保留：`wrap_long_line_by_chars` | 0 行 | 逻辑不变 |
| 保留：`build_body_styles` | 0 行 | 逻辑不变 |

**净变化：约 +80 行，-270 行，文件规模从 1026 → ~830 行。**

### 边界情况处理

1. **多字节字符**：tree-sitter node 的 `start_byte` / `end_byte` 是 byte 位置。用 `line_text[byte_start - line_byte_offset..byte_end - line_byte_offset]` 切片——如果 line_text 是 `&str`，直接 byte slice 是安全的（`\r\n` 空间下每行不含换行符，byte 索引对齐）。

2. **跨行 node**：当前的 `highlight_iter` 直接 `continue` 跳过跨行事件。新方案同样跳过 `is_multiline_node(node)`。跨行 node 的 `start_byte` 和 `end_byte` 不在同一行的 `\r\n` 范围内。

3. **Body 和 Header 样式叠加**：当前 body 样式优先（`if let Some(body_style) = ... { style = body_style; }`）。新方案需要保证 body fragments 在 Header 区域不会被覆盖——body 只在 `row >= body_start_line` 的区域生效。当前逻辑已经通过 `find_body_start_line` 做了这个区分，新方案同样保持。

4. **highlight_url_params 覆盖**：在片段生成后，对 row=0 额外调用 `highlight_url_params(&mut spans)`。这是后处理，在所有样式（包括默认样式）已确定后执行。

5. **光标、选择、搜索高亮**：都是在已有 spans 上修改 `span.style`，不关心坐标，完全不变。

### 测试策略

现有 120 个测试覆盖渲染输出。新方案的测试验证：

1. `collect_header_highlight_nodes()` 返回正确的 byte 范围和样式
2. `compute_line_byte_offsets()` 对 `\r\n` 文本的偏移计算正确
3. 集成测试：`render_editor()` 输出与之前一致（可以用旧输出做 snapshot）

---

## 实施步骤

### Step 1: 新增 `HeaderHighlightNode` 和 `collect_header_highlight_nodes()`
在 `renderer.rs` 中添加新结构体和函数，**保留旧代码**。

### Step 2: 新增 `compute_line_byte_offsets()`
简单函数，用于 `\r\n` 空间下每行的 byte offset。

### Step 3: 改写 `render_grapheme_editor()` 核心循环
从逐字符改片段式渲染。使用新函数，**暂时保留从头构建 provider 的旧逻辑**，可以通过条件编译或 flag 切换。

### Step 4: 运行测试，对比新旧输出
确保渲染结果完全一致。

### Step 5: 删除旧代码
删除 `GraphemeStyleProvider` 整个结构体、`StyleSpan`、所有坐标转换辅助函数。

### Step 6: 清理
删除不再需要的 import，确保编译无 warning。
