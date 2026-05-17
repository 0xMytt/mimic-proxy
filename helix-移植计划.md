# Helix 编辑逻辑移植计划

## Helix 核心代码位置总览

### 移动命令

| 概念 | 文件 | 关键内容 |
|------|------|----------|
| 核心移动逻辑 | `helix-core/src/movement.rs` | `word_move()`, `range_to_target()`, `reached_target()`, `is_word_boundary()` |
| 公开移动函数 | 同上 行168-214 | `move_next_word_start`, `move_prev_word_start`, `move_next_word_end`, `move_prev_word_end` + LongWord/SubWord 变体 |
| 段落移动 | 同上 | `move_prev_paragraph`, `move_next_paragraph` |
| 垂直移动 | 同上 行106 | `move_vertically`（无 softwrap 简化版） |
| 命令包装层 | `helix-term/src/commands.rs` 行1195 | `move_word_impl()` / `extend_word_impl()` |
| 选择扩展 | 同上 行1588 | `put_cursor(text, pos, true)` extend 模式 |
| 按键绑定 | `helix-term/src/keymap/default.rs` 行29/349 | Normal 模式与 Select 模式 |
| Range/Selection 模型 | `helix-core/src/selection.rs` | `Range`, `Selection`, `put_cursor()` |

### 字符分类

| 概念 | 文件 | 关键内容 |
|------|------|----------|
| CharCategory | `helix-core/src/chars.rs` | Word/Punctuation/Whitespace/Eol 分类 |

### 文本对象

| 概念 | 文件 | 关键内容 |
|------|------|----------|
| Pair-based 文本对象 | `helix-core/src/textobject.rs` | `textobject_word()`(iw/aw), `textobject_paragraph()`(ip/ap), `textobject_pair_surround()`(i(/a(等) |
| 成对符号定位 | `helix-core/src/surround.rs` | `find_nth_pairs_pos()` 栈匹配 |
| Tree-sitter 文本对象 | `helix-core/src/textobject.rs` 行257 | `textobject_treesitter()` — 暂不移植 |

### 操作符

| 概念 | 文件 | 关键内容 |
|------|------|----------|
| 删除/修改 | `helix-term/src/commands.rs` 行2980-3100 | `Operation` 枚举, `delete_selection_impl()` |
| 复制 | 同上 行4765 | `yank()` / `yank_impl()` |
| 粘贴 | 同上 行4874 | `paste_impl()` |
| 选择模式 | 同上 行4066 | `select_mode()` 切换 Mode::Select |

---

## 从零开始的完整实现顺序

### 第一阶段：基础数据结构

| # | 文件 | 内容 | Helix 来源 |
|---|------|------|------------|
| 1 | `src/presentation/editors/range.rs` | **Range 结构体**：`anchor`/`head` 双向选择模型，`put_cursor()`（extend/move），`cursor()`，`fragments()` | `helix-core/src/selection.rs` |
| 2 | `src/presentation/editors/selection.rs` | **Selection 结构体**：多选区支持（`Vec<Range>`），`transform()` 统一映射 | `helix-core/src/selection.rs` |
| 3 | `src/presentation/editors/chars.rs` | **字符分类**：`CharCategory`，`categorize_char()`，`char_is_word()`，`char_is_punctuation()` | `helix-core/src/chars.rs` |

**适配注意**：Helix 用 ropey 全局 char offset。需要 `(row, col)` ↔ `offset` 双向转换函数。
**建议**：内部用全局 `usize` offset，提供 `content_to_str()` / `str_to_content()` 转换器。

### 第二阶段：移动命令

| # | 文件 | 内容 | Helix 来源 |
|---|------|------|------------|
| 4 | `src/presentation/editors/movement.rs` | **WordMotionTarget** 枚举（NextWordStart/End, PrevWordStart/End, LongWord*, SubWord*） | `movement.rs:390-410` |
| 5 | 同上 | **边界检测**：`is_word_boundary()`，`is_long_word_boundary()`，`is_sub_word_boundary()` | `movement.rs:492-560` |
| 6 | 同上 | **`reached_target()`** — 判断是否到达目标边界 | `movement.rs:524-558` |
| 7 | 同上 | **核心 `word_move()`** + **`Chars::range_to_target()`**（适配到 `Vec<String>` 迭代器） | `movement.rs:216-489` |
| 8 | 同上 | **公开函数**：`move_next_word_start`, `move_prev_word_start`, `move_next_word_end`, `move_prev_word_end` + LongWord/SubWord 各 4 个 | `movement.rs:168-214` |
| 9 | 同上 | **段落移动**：`move_prev_paragraph`, `move_next_paragraph` | `movement.rs` |
| 10 | 同上 | **垂直移动**：`move_vertically`（简化版，行级 no-softwrap） | `movement.rs:106-166` |

### 第三阶段：文本对象

| # | 文件 | 内容 | Helix 来源 |
|---|------|------|------------|
| 11 | `src/presentation/editors/surround.rs` | **成对符号定位**：`find_nth_pairs_pos()` — 栈匹配算法 | `helix-core/src/surround.rs` |
| 12 | `src/presentation/editors/textobject.rs` | **TextObject 枚举**（Inside/Around/Movement） | `helix-core/src/textobject.rs` |
| 13 | 同上 | **`textobject_word()`** — `iw`/`aw`，通过 `find_word_boundary()` 扫描字符类别 | `textobject.rs` |
| 14 | 同上 | **`textobject_paragraph()`** — `ip`/`ap`，通过空行检测段落边界 | `textobject.rs` |
| 15 | 同上 | **`textobject_pair_surround()`** — `i(`/`a(`/`i{`/`a{`/`i"`/`a"` 等 | `textobject.rs` |
| 16 | 同上 | **`textobject_pair_surround_closest()`** — 最近符号对 | `textobject.rs` |

### 第四阶段：操作方法

| # | 文件 | 内容 | Helix 来源 |
|---|------|------|------------|
| 17 | VimEditor 新增方法 | **`delete_selection()`** — 删除选中范围，存入寄存器 | `commands.rs:3004` |
| 18 | VimEditor 新增方法 | **`change_selection()`** — 删除 + 进入 INSERT 模式 | `commands.rs:3096` |
| 19 | VimEditor 新增方法 | **`yank_selection()`** — 复制到寄存器 | `commands.rs:4765` |
| 20 | VimEditor 新增方法 | **`paste_before()` / `paste_after()`** — 粘贴 | `commands.rs:4874` |

**关键差异**：Helix 用 `Transaction` 做原子变更；我们直接操作 `Vec<String>` 即可。

### 第五阶段：Select 模式与按键集成

| # | 文件 | 内容 | 说明 |
|---|------|------|------|
| 21 | `src/presentation/editors/vim.rs` | **VimMode::Select** 新增变体 | 用于区分 Move/Extend 行为 |
| 22 | `intercept.rs` VimEditor.handle_key_event | Normal 模式：`w`/`b`/`e`/`W`/`B`/`E`/`j`/`k`/`{`/`}` → 对应 `move_*` | 纯移动 |
| 23 | 同上 | Select 模式：`w`/`b`/`e` → 对应 `extend_*`（`put_cursor(extend=true)`） | 扩展选择 |
| 24 | 同上 | **`v` 键：Normal ↔ Select** | 模式切换 |
| 25 | 同上 | `d` → `delete_selection()`，`c` → `change_selection()`，`y` → `yank_selection()` | 操作符 |
| 26 | 同上 | 文本对象：`i → w/b/(/"/{/[`，`a → w/b/(/"/{/[` | 文本对象入口 |
| 27 | 同上 | `/` → 前向搜索，`?` → 反向搜索（已有） | 搜索集成 |

### 第六阶段：渲染

| # | 文件 | 内容 | 说明 |
|---|------|------|------|
| 28 | `intercept.rs` VimEditor 渲染 | **`render_editor()`** 更新：Selection 中所有 Range 的 anchor→head 区间显示高亮背景 | 视觉反馈 |
| 29 | `intercept.rs` `create_span()` | 检查 `(row, col)` 是否在当前 selection 的某个 range 区间内 | 逐字符判断 |
| 30 | `intercept.rs` `apply_cursor_to_line()` | cursor 位置改为显示 range 的非锚点端（head） | 块光标定位 |

---

## 关键设计决策

### Range 坐标系统

- **内部表示**：全局 `usize` 字符偏移（简化边界检测代码）
- **外部交互**：通过 `offset_to_pos()` / `pos_to_offset()` 与 `(row, col)` 互转
- **行模型**：`Vec<String>` + `\n` 分隔，行长度 = `string.chars().count()`

### Selection 模型对比

| 方面 | Helix (ropedy) | 本移植 (Vec<String>) |
|------|----------------|----------------------|
| 字符索引 | `usize` 全局 char index | `usize` 全局 char index |
| 行操作 | ropey API | `offset_to_pos()` 转换 |
| 文本切分 | ropey slice | `chars().skip().take()` |
| 撤销/事务 | `Transaction` + `ChangeSet` | `Vec<String>` 快照 |

### 采纳原则

- **直接复制**：`chars.rs`（字符分类）、`movement.rs`（reach_target/boundary 纯函数）
- **适配调整**：`selection.rs`、`textobject.rs`、`surround.rs` — 将 ropey API 替换为 `Vec<String>` + offset 操作
- **参考实现**：`commands.rs`、`keymap/default.rs` — 参考其逻辑，按我们现有架构实现
