# Grapheme 级渲染器重构方案

## 问题：3 套坐标系统

当前渲染器在 3 套坐标间手动转换，每次渲染都做，极易产生偏差：

| 来源 | 坐标类型 | 用途 |
|---|---|---|
| tree-sitter 事件 | 字节偏移（`\r\n` 版本） | `byte_to_line_crlf` / `byte_to_col_in_line_crlf` |
| 行分割 | `split("\r\n")` 行号 + 列号 | 匹配 body 高亮器输出 |
| Rope | 字符索引 | 编辑器内容 / 行长度 / 光标位置 |

每次转换都是手动维护，只要一条路径被遗漏或算错，着色就偏移。这就是所谓的"着色偏移"（一个单词内出现多个颜色）——高亮器的 byte 位置和渲染器的字符位置不同步。

## 方案：统一到 Rope 字符索引空间

```
转换只做一次（内容变化时），不做在渲染循环里：

  tree-sitter byte_pos  ──→  Rope char_idx
    (减掉 byte_pos 之前的 \r 数量)
```

渲染循环里只有一套坐标：**`char_idx`**。高亮器按 `char_idx` 推进，渲染器按 `char_idx` 取字符，天然对齐。

## 架构变化

### 当前（行级）

```
HttpSyntax → highlight_iter() → Vec<ByteRangeEvent>
BodyHighlighter → next_line() → Vec<Span> (per line)

渲染循环：
  for each visible line:
    byte_to_line_crlf() + byte_to_col_in_line_crlf()   ← 每次渲染都转换
    应用 events → spans
    body_spans → spans
    修饰 (cursor/selection/search/jump)
    wrap 换行
```

### 重构后（grapheme 级）

```
GraphemeStyleProvider (创建一次，缓存到内容变化)
  ├─ 来自 HttpSyntax (headers): Vec<(char_idx, char_idx_end, Style)>
  └─ 来自 BodyHighlighter (body): Vec<Vec<Style>> (per-line per-char)

渲染循环：
  for each character in visible range (by char_idx):
    advance GraphemeStyleProvider to char_idx → current_style
    body style lookup → body_style
    final_style = current_style over body_style
    修饰 (cursor/selection/search/jump)
    tab 展开 / CJK 宽字符处理
    到达视口宽度则换行
```

## 改动清单

### 新增文件/结构体

**`GraphemeStyleProvider`** — 核心新结构体：

```rust
pub struct GraphemeStyleProvider {
    /// 每行每个字符的样式 (body 层)
    body_char_styles: Vec<Vec<Style>>,
    /// 排序后的样式事件，按 char_idx (headers 层)
    events: Vec<StyleEvent>,
    /// 当前事件游标
    cursor: usize,
    /// 当前累积样式
    current_style: Style,
}
```

支持方法：
- `from_http(editor, syntax)` — 从 HttpSyntax 和 BodyHighlighter 构建
- `advance_to(char_idx)` — 推进到指定字符位置

### 修改文件

| 文件 | 操作 | 预估变动 |
|---|---|---|
| `renderer.rs` | 重写核心渲染函数 | **-250 行**（982→730） |
| `mod.rs` (VimEditor) | 可选：添加 char_idx 辅助方法 | +10~20 行 |

### 不修改文件

- `syntax_http.rs` — 解析器逻辑不变
- `json.rs` / `xml.rs` / `form.rs` / `plain.rs` — 子高亮器接口不变

## 测试策略

1. 现有 `syntax_http` 测试继续通过（解析器不变）
2. 现有 `renderer` 测试需重写（接口改变）
3. 新增集成测试：验证 HTTP 消息的每一行渲染结果有正确的着色边界

## 执行步骤

### Step 1：构建 `GraphemeStyleProvider`
- 在 `renderer.rs` 中实现结构体和构建方法
- 核心逻辑：将 `HttpSyntax::highlight_iter()` 的 byte 事件转换为 char_idx 事件
- 集成 `BodyHighlighter::next_line()` 的输出

### Step 2：新渲染循环
- 实现 `render_grapheme_editor()` 作为入口
- 保留旧的 `render_editor_with_syntax()` 作对照
- tab 展开 / CJK 宽字符 / 长行换行

### Step 3：迁移修饰逻辑
- 光标样式（只设 bg，不覆盖 fg）
- 选中高亮
- 搜索匹配
- 跳转标签

### Step 4：清理
- 删除 `byte_to_line_crlf` / `byte_to_col_in_line_crlf` / `line_start_byte_crlf`
- 删除 `build_highlight_map_from_syntax`
- 删除 `highlight_index_to_style`
- 删除 `render_line_with_modifiers` / `render_plain_line_chars`
- 删除 `wrap_long_line_by_chars`
- 删除 `apply_cursor_to_line` / `apply_cursor_to_line_at_col`
- 删除 `highlight_url_params`
- 删除 `is_http_version_span` / `is_http_11_version`
- 删除 `row_col_to_char_index` / `is_in_selection_range`
- 重写 `render_editor()` 入口指向新循环

## 风险与注意事项

- **\r 计数转换**：`\r` 在 Rope 中不存在（`load_content` 已去除），所以从 `http_syntax` 的 byte 事件中减去每个 `\r` 即可。具体：对 `get_content()` 返回的 `\r\n` 文本，在 byte_pos 之前每出现一个 `\r` 就减 1。
- **CJK 宽字符**：当前行级方案没有处理 CJK 宽字符，grapheme 级方案需要处理，否则同样会出现着色偏移。ratatui 的 `Paragraph` + `Wrap` 会为每个字符分配 1 列，需要手动计算 CJK 宽度。
- **性能**：每次编辑后重新构建 `GraphemeStyleProvider` 需要一次全量 tree-sitter 解析（当前已有）。渲染循环变为 char-by-char，但只遍历可见区域，与当前行级遍历等价。
