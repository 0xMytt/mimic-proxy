# 重构计划

## 阶段一：vim_editor 工具函数抽象

### 1.1 提取 `line_content()` / `lines_content()` 到 `line_utils.rs`

**目标**：消除 Rope 行内容提取时 strip `\n` 的重复模式

**改动文件**：
- `src/features/vim_editor/line_utils.rs` — 新增两个函数
- `src/features/vim_editor/renderer.rs` — 替换 L77-85
- `src/features/vim_editor/mod.rs` — 替换 `get_visual_text()` 中的行提取、`content_lines()` 实现
- `src/features/vim_editor/command.rs` — 替换 4 处 `trim_end_matches('\n')` + join 模式
- `src/features/vim_editor/html_tag_utils.rs` — 修复 `rope_to_string()` 的双倍 `\n` bug

**验证**：`cargo test --lib` 全部通过

---

### 1.2 修复 `.line(i).to_string()` 不带 strip 的潜在 bug

**目标**：审查 18+ 处 `.line(i).to_string()` 调用，对需要 strip 的地方加 `line_content()`

**关键修复点**：
- `command.rs:210,798` — HTTP 请求行 split 包含 `\n` 导致尾部污染
- `command.rs:893` — `find_body_start()` 中 `line.is_empty()` 永远 false
- `command.rs:488` — 中间行 double newline 从 `get_visual_text` 修过但 command 自己还有一处

**验证**：`cargo test --lib` 全部通过

---

## 阶段二：HTTP 工具层统一

### 2.1 抽取 `build_http_request_bytes()` / `build_http_response_bytes()`

**目标**：消除 3 个 view 文件中重复的 HTTP 字节重建逻辑

**改动文件**：
- `src/shared/http_utils/content.rs` — 新增两个公共函数
- `src/features/details/view.rs` — 替换 L164-187 手写重建
- `src/features/intercept/view.rs` — 替换 L93-114 手写重建
- `src/features/replay/view.rs` — 替换 L116-139 + L235-241 手写重建

**函数签名**：
```rust
pub fn build_http_request_bytes(
    method: &str, path: &str, query_string: &str, http_version: &str,
    headers: &IndexMap<String, String>, body: &[u8],
) -> (Vec<u8>, usize)  // (bytes, header_end)

pub fn build_http_response_bytes(
    status: u16, status_text: &str, http_version: &str,
    headers: &IndexMap<String, String>, body: &[u8],
) -> (Vec<u8>, usize)  // (bytes, header_end)
```

**验证**：`cargo test --lib` 全部通过，hex 模式渲染正常

---

### 2.2 让 `HttpRenderer` 使用 `build_http_header_bytes()`

**目标**：消除 `HttpRenderer::format_request_for_edit()` 和 `format_response_for_display()` 中手动迭代 headers 的重复

**改动文件**：
- `src/shared/http_utils/renderer.rs` — 替换手动 header 拼接

**验证**：`cargo test --lib` 全部通过

---

### 2.3 "Unknown" 状态文本（cosmetic 问题，建议跳过）

**现象**：replay 视图在 hex 重建时用硬编码 `"Unknown"`，details 视图用 `HttpRenderer::get_status_text()`。
**原因**：hex 视图的字节是人工从解析后字段拼出来的，原始 wire bytes 没存，状态文本本来就跟真实传输不一致。
**建议**：搁置，不影响功能。如果以后需要 wire-fidelity hex view，应改为保存原始 bytes 而非重建。

---

## 阶段三：视图层去重

### 3.1 `DisplayMode` 枚举统一

**目标**：消除 3 个重复定义，提取到共享位置

**改动文件**：
- `src/shared/http_utils/mod.rs` 或新建 `src/shared/view_types.rs` — 定义一次
- `src/features/details/view.rs` — 删除重复定义，改用共享引用
- `src/features/intercept/view.rs` — 同上
- `src/features/replay/view.rs` — 同上

**验证**：`cargo build --lib` 通过

---

### 3.2 Completion popup 渲染统一

**目标**：消除 7 个重复的 popup 渲染块

**改动文件**：
- `src/features/vim_editor/renderer.rs` — 在 `EditorRenderer` 中新增 `render_popup()` 方法，或已有 `render_completion_popup()`
- `src/features/details/view.rs` — 替换 4 处调用
- `src/features/intercept/view.rs` — 替换 1 处调用
- `src/features/replay/view.rs` — 替换 2 处调用

**函数签名**：
```rust
pub fn render_completion_popup(f: &mut Frame<'_>, editor: &VimEditor, area: Rect);
```

**验证**：`cargo test --lib` 全部通过

---

### 3.3 Hex 键盘处理统一

**目标**：消除 3 个重复的 hex 键盘处理函数

**改动文件**：
- `src/shared/http_utils/mod.rs` 或 hex 模块 — 新增 `handle_hex_input(cursor: &mut usize, data: &[u8], event: KeyEvent)`
- `src/features/details/view.rs` — 替换 `handle_hex_input()`
- `src/features/intercept/view.rs` — 替换 `handle_hex_input()`
- `src/features/replay/view.rs` — 替换 `handle_hex_input()`

**验证**：`cargo test --lib` 全部通过

---

### 3.4 编辑器渲染 + Paragraph 包装统一

**目标**：消除 8 个重复的"设置 viewport + 渲染 + 包装 Paragraph + render_widget"序列

**改动**：提取成 `render_editor_panel()` 辅助函数，接受 `(editor, area, title, border_style)` 参数

**验证**：`cargo test --lib` 全部通过

---

## 执行顺序

每阶段完成后跑 `cargo test --lib` 确保 116/116 通过。

```
阶段一 (vim_editor 工具)
  → 阶段二 (HTTP 工具层)
    → 阶段三 (视图层去重)
```

阶段间无依赖，但建议按此顺序执行以尽早捕获回归。
