# Helix `g w` 操作实现原理

## 概述

`g w` 是 Helix 中的一个快速跳转功能，允许用户通过双字符标签快速跳转到可见窗口中的单词。

## 按键映射

在 `helix-term/src/keymap/default.rs` 中定义：

```rust
"g" => { "Goto"
    // ...
    "w" => goto_word,
},
```

## 核心实现

### 1. 入口函数 `goto_word`

位置：`helix-term/src/commands.rs:6907-6909`

```rust
fn goto_word(cx: &mut Context) {
    jump_to_word(cx, Movement::Move)
}
```

### 2. 主函数 `jump_to_word`

位置：`helix-term/src/commands.rs:7006-7102`

#### 步骤 1：初始化

```rust
let jump_label_limit = alphabet.len() * alphabet.len();  // 标签数量上限（默认 26*26=676）
let mut words = Vec::with_capacity(jump_label_limit);

// 获取可见区域的文本范围
let start = text.line_to_char(text.char_to_line(doc.view_offset(view.id).anchor));
let end = text.line_to_char(view.estimate_last_doc_line(doc) + 1);

let primary_selection = doc.selection(view.id).primary();
let cursor = primary_selection.cursor(text);
```

#### 步骤 2：处理光标当前位置的单词

如果光标在一个单词上，先跳过它，避免重复标签：

```rust
let mut cursor_fwd = Range::point(cursor);
let mut cursor_rev = Range::point(cursor);
if text.get_char(cursor).is_some_and(|c| !c.is_whitespace()) {
    // 向前跳到当前单词末尾
    let cursor_word_end = movement::move_next_word_end(text, cursor_fwd, 1);
    if cursor_word_end.anchor == cursor {
        cursor_fwd = cursor_word_end;
    }
    // 向后跳到当前单词开头
    let cursor_word_start = movement::move_prev_word_start(text, cursor_rev, 1);
    if cursor_word_start.anchor == next_grapheme_boundary(text, cursor) {
        cursor_rev = cursor_word_start;
    }
}
```

#### 步骤 3：双向扫描单词候选

**向前扫描**（从光标位置到文件末尾）：

```rust
'outer: loop {
    let mut changed = false;
    
    // 向前移动到下一个单词末尾
    while cursor_fwd.head < end {
        cursor_fwd = movement::move_next_word_end(text, cursor_fwd, 1);
        
        // 检查是否符合条件：
        // 1. 单词至少 2 个字符
        // 2. 由单词字符组成（字母、数字、下划线）
        let add_label = text
            .slice(..cursor_fwd.head)
            .graphemes_rev()
            .take(2)
            .take_while(|g| g.chars().all(char_is_word))
            .count()
            == 2;
        
        if !add_label {
            continue;
        }
        
        changed = true;
        
        // 跳过前导空白字符
        cursor_fwd.anchor += text
            .chars_at(cursor_fwd.anchor)
            .take_while(|&c| !char_is_word(c))
            .count();
        
        words.push(cursor_fwd);
        
        if words.len() == jump_label_limit {
            break 'outer;
        }
        break;
    }
    
    // 向后扫描类似...
}
```

**向后扫描**（从光标位置到文件开头）：

逻辑与向前扫描类似，使用 `movement::move_prev_word_start` 向后移动。

#### 步骤 4：跳转到标签显示

```rust
jump_to_label(cx, words, behaviour)
```

### 3. 标签显示与跳转 `jump_to_label`

位置：`helix-term/src/commands.rs:6915-7004`

#### 步骤 1：为每个候选单词创建双字符标签

```rust
fn jump_to_label(cx: &mut Context, labels: Vec<Range>, behaviour: Movement) {
    let alphabet = &cx.editor.config().jump_label_alphabet;  // 默认 "abcdefghijklmnopqrstuvwxyz"
    
    let alphabet_char = |i| {
        let mut res = Tendril::new();
        res.push(alphabet[i]);
        res
    };
    
    // 为每个跳转候选添加两个字符的标签作为虚拟文本
    let mut overlays: Vec<_> = labels
        .iter()
        .enumerate()
        .flat_map(|(i, range)| {
            [
                // 第一个字符标签
                Overlay::new(range.from(), alphabet_char(i / alphabet.len())),
                // 第二个字符标签（在下一个字符位置）
                Overlay::new(
                    graphemes::next_grapheme_boundary(text, range.from()),
                    alphabet_char(i % alphabet.len()),
                ),
            ]
        })
        .collect();
    
    overlays.sort_unstable_by_key(|overlay| overlay.char_idx);
    doc.set_jump_labels(view.id, overlays);
}
```

#### 步骤 2：等待用户输入两个字符

```rust
cx.on_next_key(move |cx, event| {
    // 接收第一个字符
    let Some(i) = event
        .char()
        .filter(|_| event.modifiers.is_empty())
        .and_then(|ch| alphabet.iter().position(|&it| it == ch))
    else {
        doc_mut!(cx.editor, &doc).remove_jump_labels(view_id);
        return;
    };
    
    let outer = i * alphabet.len();  // 计算外层索引
    
    cx.on_next_key(move |cx, event| {
        // 接收第二个字符
        let Some(inner) = event
            .char()
            .filter(|_| event.modifiers.is_empty())
            .and_then(|ch| alphabet.iter().position(|&it| it == ch))
        else {
            return;
        };
        
        // 跳转到对应的单词
        if let Some(mut range) = labels.get(outer + inner).copied() {
            // 处理扩展选择模式
            range = if behaviour == Movement::Extend {
                // ... 扩展逻辑
            } else {
                range.with_direction(Direction::Forward)
            };
            
            push_jump(view, doc);
            doc.set_selection(view.id, range.into());
        }
    });
});
```

## 单词判断标准

### `char_is_word` 函数

位置：`helix-core/src/chars.rs:84-86`

```rust
pub fn char_is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}
```

**单词字符定义**：字母、数字、下划线

**候选单词条件**：
1. 至少 2 个字符长
2. 所有字符都是单词字符（不包含 `=<` 这样的符号组合）

## 标签分配算法

使用双字母组合（26×26=676 个标签）：

```
第 1 个候选: aa
第 2 个候选: ab
...
第 26 个候选: az
第 27 个候选: ba
第 28 个候选: bb
...
第 676 个候选: zz
```

计算公式：
- 第一个字符索引：`i / 26`
- 第二个字符索引：`i % 26`

## 虚拟文本标签

使用 `helix_core::text_annotations::Overlay` 在编辑器中显示标签：

```rust
Overlay::new(char_index, label_text)
```

标签显示在：
1. 第一个字符：单词起始位置
2. 第二个字符：单词起始位置的下一个字素边界

## 双向扫描策略

为了优化用户体验，同时从光标位置向前和向后扫描单词：

1. **向前**：使用 `move_next_word_end` 移动到下一个单词末尾
2. **向后**：使用 `move_prev_word_start` 移动到上一个单词开头
3. **交替**：每轮各扫描一个单词，确保标签均匀分布

## 配置选项

在 `helix-view/src/editor_config.rs` 中定义：

```rust
pub struct Config {
    /// 用于跳转标签的字母表
    pub jump_label_alphabet: Vec<char>,  // 默认 a-z
}
```

## 使用示例

1. 按 `g w` 进入跳转模式
2. 可见窗口中的每个单词显示双字符标签（如 `aa`, `ab`, `ac`...）
3. 输入标签对应的两字符（如 `ab`）
4. 光标跳转到对应单词

## 性能优化

1. **限制扫描范围**：只扫描可见区域内的文本
2. **限制标签数量**：最多 676 个标签（26×26）
3. **跳过当前单词**：避免重复标签
4. **单词过滤**：只标记至少 2 个单词字符的单词

## 与 Vim 的区别

- **Vim**：没有内置的双字符标签跳转功能
- **Helix**：`g w` 提供了快速视觉跳转，类似于 EasyMotion 插件

## 总结

`g w` 的核心原理：

1. **扫描可见区域**：查找符合条件的单词候选
2. **分配双字符标签**：使用字母表组合为每个候选分配唯一标签
3. **显示虚拟文本**：在编辑器中显示标签
4. **等待输入**：接收用户输入的两个字符
5. **执行跳转**：根据输入的字符组合跳转到对应位置

这个设计既快速又直观，特别适合在大型文件中快速导航到可见区域的特定位置。
