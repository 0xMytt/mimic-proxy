# MimicProxy VimEditor Rope 重构进度

## 目标
将 `VimEditor.content` 从 `Vec<String>` 重构为 `Rope`（ropey crate），实现 Helix 风格的字素事件渲染管线。

## 当前状态

### 已完成
- [x] `Cargo.toml` 添加 `ropey = "1.6"`
- [x] `VimEditor.content` 字段类型改为 `Rope`
- [x] `load_content()` / `get_content()` 构造函数
- [x] 所有行编辑方法（insert_char, insert_newline, backspace 等）
- [x] `Transaction::apply()` 签名更新
- [x] `content_lines()` 返回 `Vec<String>`
- [x] **Body 语法高亮修复**（chunk→char 展开）
- [x] 11 个文件函数签名从 `&[String]` 改为 `&Rope`

### 当前工作：command.rs Rope API 适配
- [x] `iter().enumerate()` → `for i in 0..len_lines()`
- [x] `len()` → `len_lines()`
- [x] `is_empty()` → `len_lines() == 0`
- [x] 切片 join 改为 `.map(line).to_string().collect::<Vec<_>>().join()`
- [x] `get_mut()` 改为 `.line().to_string()` + `remove`/`insert`
- [x] `truncate()` + `extend()` 改为 `remove` + `insert`
- [x] `splice()` 改为 `remove` + `insert`
- [x] `drain()` 改为 `remove`
- [x] 索引写入改为 `line_to_char` + `remove`/`insert`
- [ ] **修复 RopeSlice 缺少 str 方法**（~6处）
- [ ] **修复 Rope::replace 不存在**（~6处）

### 其他文件待修复
- [ ] `state_machine.rs`：`len()` → `len_lines()`，索引 → `.line()`
- [ ] `jump_label.rs`：`len()`，索引，`get()` → Rope API
- [ ] `mod.rs:180`：`remove(char_idx, 1)` → `remove(char_idx..char_idx+1)`
- [ ] `motion.rs:375`：`is_empty` → `len_lines() == 0`
- [ ] `html_tag_utils.rs:243`：`push_str` RopeSlice → `.to_string()`
- [ ] `line_utils.rs:77`：`trim()` → `.to_string()`

## 关键 API 差异

| Vec<String> API | Rope API |
|----------------|----------|
| `content[i]` | `content.line(i)` → RopeSlice |
| RopeSlice.str_method() | ❌ 不支持，需 `.to_string()` |
| `content.replace(range, text)` | ❌ 不支持，`remove(range)` + `insert(idx, text)` |
| `content.insert(char_idx, text)` | ✅ 支持 |
| `content.remove(range)` | ✅ `remove(range)` 但参数是 RangeBounds |
| `content.len()` → 行数 | `content.len_lines()` |
| `line.len()` → 字节长度 | `line.len_bytes()` |
| `content.is_empty()` | `content.len_lines() == 0` |
| `content.get(row)` | `row < len_lines()` + `content.line(row)` |
