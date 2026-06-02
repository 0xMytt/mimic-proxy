// Vim Editor - HTTP 专用编辑器
//
// 专为 HTTP 消息编辑设计的 Vim 模式编辑器，包含：
// - 核心 VimEditor 实现（本文件）
// - HTTP 语法高亮（syntax/）
// - 文本变更操作（changes/）
// - Vim 动作和模式

pub mod changes;
pub mod syntax;
pub mod mode;
pub mod types;
pub mod renderer;

mod motion;
mod command;
mod status_bar;
mod state_machine;
mod completion;
mod completion_data;
pub mod jump_label;

pub mod word_utils;
pub mod html_tag_utils;
pub mod line_utils;

// 导入必要的类型和模块
use crate::features::vim_editor::changes::changeset::{self, Transaction};
use crate::features::vim_editor::syntax::syntax_http::HttpSyntax;
use crate::features::vim_editor::line_utils::line_content;
use std::sync::{Mutex, OnceLock};
use ropey::Rope;
use tracing;

/// 跨 VimEditor 实例共享的全局剪贴板
pub(crate) fn global_clipboard() -> &'static Mutex<String> {
    static C: OnceLock<Mutex<String>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(String::new()))
}

/// Vim 编辑器
pub struct VimEditor {
    /// 内容（Rope 存储，支持字节偏移高效编辑和 tree-sitter 解析）
    content: Rope,
    /// 光标行
    cursor_row: usize,
    /// 光标列
    cursor_col: usize,
    /// 当前模式
    mode: VimMode,
    /// 可视模式起始位置
    visual_start: Option<(usize, usize)>,
    /// 滚动偏移
    scroll_row: usize,
    /// 滚动列偏移
    scroll_col: usize,
    /// 统一的单行输入状态
    pub line_input: crate::shared::infrastructure::line_input::LineInput,
    /// 搜索结果匹配位置 (row, col_start, col_end)
    search_matches: Vec<(usize, usize, usize)>,
    /// 当前匹配索引
    current_match_index: Option<usize>,
    /// 寄存器
    registers: std::collections::HashMap<char, String>,
    /// 历史修订（Helix 树形模型，[0] 为根）
    history: Vec<Revision>,
    /// 当前修订索引
    current_revision: usize,
    /// 编辑开始前的旧状态快照（用于构建 diff）
    old_state: Option<(Rope, usize, usize, Option<(usize, usize)>, Vec<(usize, usize, usize)>, Option<usize>)>,
    /// 修改标记
    modified: bool,
    /// text object 前缀（i 或 a）
    text_object_prefix: Option<char>,
    /// 已输入的按键序列（用于状态行显示）
    pending_keys: String,
    /// find/till 字符查找状态（f/F/t/T 等待下一个按键）
    find_char_state: Option<FindCharState>,
    /// Helix 选择文本对象模式：m 按下后等待 i/a
    helix_select_prefix: bool,
    /// Goto 前缀模式：g 按下后等待操作字符
    pending_goto: bool,
    /// 视口高度（用于 gt/gc/gb 计算，AtomicUsize 用于 &self 渲染时更新）
    viewport_height: std::sync::atomic::AtomicUsize,
    /// 视口宽度（用于字符截断计算，AtomicUsize 用于 &self 渲染时更新）
    viewport_width: std::sync::atomic::AtomicUsize,
    /// 动作反馈信息（yank/delete/paste 等操作结果显示）
    action_feedback: String,
    /// 最后一次编辑位置（用于 g. 跳转）
    last_edit_position: Option<(usize, usize)>,
    /// 只读模式（禁止切换到 INSERT 模式）
    read_only: bool,
    /// 跳转标签模式状态
    jump_label_mode: jump_label::JumpLabelMode,
    /// HTTP 语法高亮对象（Helix 风格，同步解析）
    http_syntax: Option<HttpSyntax>,
    /// 补全状态
    completion: Option<completion::CompletionState>,
    /// 自动格式化开关（:fmt enable/disable）
    pub fmt_enabled: bool,
}

impl VimEditor {
    pub fn new() -> Self {
        Self {
            content: Rope::new(),
            cursor_row: 0,
            cursor_col: 0,
            mode: VimMode::Normal,
            visual_start: None,
            scroll_row: 0,
            scroll_col: 0,
            line_input: crate::shared::infrastructure::line_input::LineInput::command(),
            search_matches: Vec::new(),
            current_match_index: None,
            registers: std::collections::HashMap::new(),
            history: vec![Revision::root()],
            current_revision: 0,
            old_state: None,
            modified: false,
            text_object_prefix: None,
            pending_keys: String::new(),
            find_char_state: None,
            helix_select_prefix: false,
            pending_goto: false,
            viewport_height: std::sync::atomic::AtomicUsize::new(20),
            viewport_width: std::sync::atomic::AtomicUsize::new(80),
            action_feedback: String::new(),
            last_edit_position: None,
            read_only: false,
            jump_label_mode: jump_label::JumpLabelMode::Inactive,
            http_syntax: None,
            completion: None,
            fmt_enabled: false,
        }
    }

    pub fn new_read_only() -> Self {
        let mut editor = VimEditor::new();
        editor.read_only = true;
        editor
    }

    pub fn load_content(&mut self, content: &str) {
        let mut normalized = content.replace("\r\n", "\n");
        if normalized.ends_with('\n') {
            normalized.pop();
        }
        self.content = Rope::from_str(&normalized);
        if self.content.len_lines() == 0 {
            self.content = Rope::from_str("\n");
        }
        self.cursor_row = 0;
        self.cursor_col = 0;
        self.scroll_row = 0;
        self.scroll_col = 0;
        self.pending_goto = false;
        self.mode = VimMode::Normal;
        self.visual_start = None;
        self.history = vec![Revision::root()];
        self.current_revision = 0;
        self.old_state = None;
        self.last_edit_position = None;

        // HTTP 规范：使用 \r\n 换行符（RFC 7230）
        // 确保语法解析和渲染使用相同的换行符
        let normalized_content = self.get_content();
        self.http_syntax = HttpSyntax::new(&normalized_content).ok();
    }

    fn insert_char(&mut self, c: char) {
        let pre = self.get_content();
        let char_idx = self.content.line_to_char(self.cursor_row) + self.cursor_col;
        self.content.insert(char_idx, &c.to_string());
        self.move_right();
        self.update_http_syntax(&pre);
    }

    fn insert_newline(&mut self) {
        let pre = self.get_content();
        let char_idx = self.content.line_to_char(self.cursor_row) + self.cursor_col;
        self.content.insert(char_idx, "\n");
        self.cursor_row += 1;
        self.cursor_col = 0;
        self.update_http_syntax(&pre);
    }

    fn backspace(&mut self) {
        let pre = self.get_content();
        if self.cursor_col > 0 {
            let char_idx = self.content.line_to_char(self.cursor_row) + self.cursor_col - 1;
            self.content.remove(char_idx..char_idx + 1);
            self.move_left();
        } else if self.cursor_row > 0 && self.get_line_len(self.cursor_row) == 0 {
            let line_start = self.content.line_to_char(self.cursor_row);
            self.content.remove(line_start - 1..line_start);
            self.cursor_row -= 1;
            self.cursor_col = self.get_line_len(self.cursor_row);
        }
        self.update_http_syntax(&pre);
    }

    fn delete_forward(&mut self) {
        let pre = self.get_content();
        if self.cursor_col < self.get_line_len(self.cursor_row) {
            let char_idx = self.content.line_to_char(self.cursor_row) + self.cursor_col;
            self.content.remove(char_idx..char_idx + 1);
        }
        self.update_http_syntax(&pre);
    }

    fn insert_tab(&mut self) {
        self.insert_str("    ");
    }

    fn insert_str(&mut self, s: &str) {
        let pre = self.get_content();
        let char_idx = self.content.line_to_char(self.cursor_row) + self.cursor_col;
        self.content.insert(char_idx, s);
        self.cursor_col += s.chars().count();
        self.update_http_syntax(&pre);
    }

    fn delete_char(&mut self) {
        if self.cursor_col < self.get_line_len(self.cursor_row) {
            let char_idx = self.content.line_to_char(self.cursor_row) + self.cursor_col;
            self.content.remove(char_idx..char_idx + 1);
        } else if self.cursor_row + 1 < self.content.len_lines() {
            let line_start = self.content.line_to_char(self.cursor_row);
            let line_len = self.get_line_len(self.cursor_row);
            self.content.remove(line_start + line_len..line_start + line_len + 1);
        }
    }

    #[allow(dead_code)]
    fn delete_line(&mut self) {
        let line_start = self.content.line_to_char(self.cursor_row);
        let line_len = self.get_line_len(self.cursor_row);
        self.content.remove(line_start..line_start + line_len + 1);
        if self.content.len_lines() == 0 {
            self.content = Rope::from_str("\n");
        }
        if self.cursor_row >= self.content.len_lines() {
            self.cursor_row = self.content.len_lines().saturating_sub(1);
        }
        self.cursor_col = 0;
    }

    #[allow(dead_code)]
    fn change_line(&mut self) {
        let line_start = self.content.line_to_char(self.cursor_row);
        let line_len = self.get_line_len(self.cursor_row);
        self.content.remove(line_start..line_start + line_len);
        self.cursor_col = 0;
        self.set_insert_mode();
    }

    fn substitute_char(&mut self) {
        self.delete_char();
        self.set_insert_mode();
    }

    #[allow(dead_code)]
    fn substitute_line(&mut self) {
        let line_start = self.content.line_to_char(self.cursor_row);
        let line_len = self.get_line_len(self.cursor_row);
        self.content.remove(line_start..line_start + line_len);
        self.cursor_col = 0;
        self.set_insert_mode();
    }

    /// 复制文本到剪贴板（本地寄存器 + 全局剪贴板 + Yank 历史）
    pub fn save_to_clipboard(&mut self, text: String) {
        self.registers.insert('"', text.clone());
        if let Ok(mut g) = global_clipboard().lock() {
            *g = text.clone();
        }
        if let Ok(mut mgr) = crate::features::clipboard::manager::global_clipboard_manager().lock() {
            mgr.push(text);
        }
    }

    /// 从剪贴板获取文本（优先全局剪贴板，回退到本地寄存器）
    pub fn clipboard_content(&self) -> String {
        global_clipboard().lock().ok()
            .and_then(|g| {
                if g.is_empty() {
                    None
                } else {
                    Some(g.clone())
                }
            })
            .or_else(|| self.registers.get(&'"').cloned())
            .unwrap_or_default()
    }

    /// 直接插入粘贴的文本（终端 paste 事件用，不走状态机逐字模拟）
    /// Insert text segments at a position, first segment merges into current line,
    /// remaining segments become new lines (Vec<String>-compatible paste behavior).
    fn insert_segments_at(&mut self, row: usize, col: usize, segments: &[&str]) {
        if segments.is_empty() || (segments.len() == 1 && segments[0].is_empty()) {
            return;
        }
        let char_idx = self.content.line_to_char(row) + col;
        if !segments[0].is_empty() {
            self.content.insert(char_idx, segments[0]);
        }
        let mut current_row = row;
        for i in 1..segments.len() {
            let line_end = self.content.line_to_char(current_row) + self.get_line_len(current_row);
            self.content.insert(line_end, &format!("\n{}", segments[i]));
            current_row += 1;
        }
    }

    pub fn paste_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let in_insert = self.mode == VimMode::Insert;
        if !in_insert {
            self.save_old_state();
        }
        let segments: Vec<&str> = text.split('\n').collect();
        let total = segments.len();
        self.insert_segments_at(self.cursor_row, self.cursor_col, &segments);
        if total > 1 {
            self.cursor_row += total - 1;
            self.cursor_col = segments[total - 1].chars().count();
        } else {
            self.cursor_col += segments[0].chars().count();
        }
        if !in_insert {
            self.commit_revision();
        }
        self.modified = true;
        let current = self.get_content();
        self.update_http_syntax(&current);
    }

    /// Replace text and reposition cursor with new selection
    ///
    /// This is a generic method that:
    /// 1. Records the current cursor/selection relative position
    /// 2. Performs the replacement
    /// 3. Recalculates cursor position based on new text
    /// 4. Sets new selection on the result
    ///
    /// # Arguments
    /// * `new_text` - The replacement text
    /// * `cursor_at_end` - If true, cursor was at end of selection, otherwise at start
    pub(super) fn replace_text_with_selection(&mut self, new_text: &str, cursor_at_end: bool) {
        // Save state for undo before modification
        self.save_old_state();

        // Calculate selection bounds
        let (start_row, start_col, end_row, end_col) = if let Some((vs_row, vs_col)) = self.visual_start {
            let (min_row, max_row) = (vs_row.min(self.cursor_row), vs_row.max(self.cursor_row));
            let (min_col, max_col) = (vs_col.min(self.cursor_col), vs_col.max(self.cursor_col));
            (min_row, min_col, max_row, max_col)
        } else {
            // No selection - this shouldn't happen for command operations
            return;
        };

        // Perform the replacement on the Rope (char-index based)
        let start_char = self.content.line_to_char(start_row) + start_col;
        let end_char = {
            let line_len = self.get_line_len(end_row);
            let end = (end_col + 1).min(line_len);
            self.content.line_to_char(end_row) + end
        };
        self.content.remove(start_char..end_char);
        self.content.insert(start_char, new_text);

        // Calculate new cursor position and selection
        let new_text_chars: Vec<char> = new_text.chars().collect();
        let new_text_char_count = new_text_chars.len();

        // Check if replacement spans multiple lines now
        let new_lines: Vec<&str> = new_text.split('\n').collect();

        if new_lines.len() == 1 {
            // Still single line
            if cursor_at_end {
                // Cursor at end of new text (on the last character)
                self.cursor_row = start_row;
                self.cursor_col = start_col + new_text_char_count.saturating_sub(1);
                // Set visual selection from start to cursor
                self.visual_start = Some((start_row, start_col));
            } else {
                // Cursor at start of new text
                self.cursor_row = start_row;
                self.cursor_col = start_col;
                // Set visual selection to end (last character)
                self.visual_start = Some((start_row, start_col + new_text_char_count.saturating_sub(1)));
            }
        } else {
            // Multi-line result
            if cursor_at_end {
                // Cursor at end of new text
                self.cursor_row = start_row + new_lines.len() - 1;
                self.cursor_col = new_lines.last().map_or(0, |s| s.chars().count().saturating_sub(1));
                // Set visual selection from start
                self.visual_start = Some((start_row, start_col));
            } else {
                // Cursor at start of new text
                self.cursor_row = start_row;
                self.cursor_col = start_col;
                // Set visual selection to end
                let end_row = start_row + new_lines.len() - 1;
                let end_col = new_lines.last().map_or(0, |s| s.chars().count().saturating_sub(1));
                self.visual_start = Some((end_row, end_col));
            }
        }

        self.modified = true;

        self.commit_revision();
    }

    fn paste(&mut self, before: bool) {
        let content = self.clipboard_content();
        if !content.is_empty() {
            let (paste_row, paste_col) = if let Some((start_row, start_col)) = self.visual_start {
                let (end_row, end_col) = (self.cursor_row, self.cursor_col);
                let (min_row, max_row) = (start_row.min(end_row), start_row.max(end_row));
                let (min_col, max_col) = (start_col.min(end_col), start_col.max(end_col));
                if before {
                    (min_row, min_col)
                } else {
                    let end = (max_col + 1).min(self.get_line_len(max_row));
                    (max_row, end)
                }
            } else {
                let col = if before {
                    self.cursor_col
                } else {
                    (self.cursor_col + 1).min(self.get_line_len(self.cursor_row))
                };
                (self.cursor_row, col)
            };

            let segments: Vec<&str> = content.split('\n').collect();
            if segments.is_empty() {
                return;
            }

            let first = segments[0];
            self.insert_segments_at(paste_row, paste_col, &segments);

            let total_lines = segments.len();
            let last_line_len = segments.last().map(|s| s.chars().count()).unwrap_or(0);
            let last_row = paste_row + total_lines - 1;
            self.visual_start = Some((paste_row, paste_col));
            self.cursor_row = last_row;
            self.cursor_col = if total_lines > 1 {
                last_line_len
            } else {
                (paste_col + first.chars().count()).saturating_sub(1)
            };
            self.mode = VimMode::Normal;
        }
    }

    fn open_line_below(&mut self) {
        let char_idx = self.content.line_to_char(self.cursor_row) + self.get_line_len(self.cursor_row);
        self.content.insert(char_idx, "\n");
        self.cursor_row += 1;
        self.cursor_col = 0;
        self.set_insert_mode();
        self.visual_start = None;
    }

    fn open_line_above(&mut self) {
        let char_idx = self.content.line_to_char(self.cursor_row);
        self.content.insert(char_idx, "\n");
        self.cursor_col = 0;
        self.set_insert_mode();
        self.visual_start = None;
    }

    fn delete_visual_no_yank(&mut self) {
        if let Some((start_row, start_col)) = self.visual_start {
            let (end_row, end_col) = (self.cursor_row, self.cursor_col);
            let (min_row, max_row) = (start_row.min(end_row), start_row.max(end_row));
            let (min_col, max_col) = (start_col.min(end_col), start_col.max(end_col));

            let start_char = self.content.line_to_char(min_row) + min_col;
            let end_char = {
                let line_len = self.get_line_len(max_row);
                let end = (max_col + 1).min(line_len);
                self.content.line_to_char(max_row) + end
            };
            self.content.remove(start_char..end_char);
            if self.content.len_lines() == 0 {
                self.content = Rope::from_str("\n");
            }
            self.cursor_row = min_row.min(self.content.len_lines().saturating_sub(1));
            self.cursor_col = min_col.min(self.get_line_len(self.cursor_row));
        }
    }

    fn ensure_cursor_in_view(&mut self) {
        let vh = self.viewport_height.load(std::sync::atomic::Ordering::Relaxed);
        let visible_text_height = vh.saturating_sub(2).max(1);
        const SCROLLOFF: usize = 3;
        let scrolloff = SCROLLOFF.min(visible_text_height.saturating_sub(1) / 2);

        let total_visual_lines = self.total_visual_line_count();
        if total_visual_lines <= visible_text_height {
            self.scroll_row = 0;
            return;
        }

        // 将光标位置转换为视觉行索引
        let cursor_visual_row = self.cursor_to_visual_row();

        if cursor_visual_row < self.scroll_row + scrolloff {
            self.scroll_row = cursor_visual_row.saturating_sub(scrolloff);
        } else if cursor_visual_row >= self.scroll_row + visible_text_height.saturating_sub(scrolloff) {
            self.scroll_row = (cursor_visual_row + scrolloff + 1)
                .saturating_sub(visible_text_height);
        }

        let max_scroll = total_visual_lines.saturating_sub(visible_text_height);
        self.scroll_row = self.scroll_row.min(max_scroll);
    }

    pub fn get_visual_text(&self) -> Option<String> {
        self.visual_start.map(|(start_row, start_col)| {
            let (end_row, end_col) = (self.cursor_row, self.cursor_col);
            let (min_row, max_row) = (start_row.min(end_row), start_row.max(end_row));
            let (min_col, max_col) = (start_col.min(end_col), start_col.max(end_col));

            let mut result = String::new();
            if min_row == max_row {
                let line = self.content.line(min_row);
                let len = line.len_chars();
                // exclude trailing \n if present
                let strip_trailing_newline = len > 0 && line.char(len - 1) == '\n';
                let content_len = if strip_trailing_newline { len - 1 } else { len };
                let end = (max_col + 1).min(content_len);
                if min_col < end {
                    let chars: Vec<char> = line.chars().take(content_len).collect();
                    result.push_str(&chars[min_col..end].iter().collect::<String>());
                }
            } else {
                for row in min_row..=max_row {
                    let line = self.content.line(row);
                    let len = line.len_chars();
                    let strip_trailing_newline = len > 0 && line.char(len - 1) == '\n';
                    let content_len = if strip_trailing_newline { len - 1 } else { len };
                    let chars: Vec<char> = line.chars().take(content_len).collect();
                    if row == min_row {
                        if min_col < chars.len() {
                            result.push_str(&chars[min_col..].iter().collect::<String>());
                        }
                    } else if row == max_row {
                        let end = (max_col + 1).min(chars.len());
                        result.push_str(&chars[..end].iter().collect::<String>());
                    } else {
                        result.push_str(&chars.iter().collect::<String>());
                    }
                    if row < max_row {
                        result.push('\n');
                    }
                }
            }
            result
        })
    }

    fn yank_visual(&mut self) {
        if let Some(text) = self.get_visual_text() {
            self.registers.insert('"', text.clone());
            if let Ok(mut g) = global_clipboard().lock() {
                *g = text.clone();
            }
            if let Ok(mut mgr) = crate::features::clipboard::manager::global_clipboard_manager().lock() {
                mgr.push(text.clone());
            }
            self.set_feedback("YANK", &text);
        }
    }

    fn save_old_state(&mut self) {
        self.old_state = Some((
            self.content.clone(),
            self.cursor_row,
            self.cursor_col,
            self.visual_start,
            self.search_matches.clone(),
            self.current_match_index,
        ));
    }

    fn commit_revision(&mut self) {
        let (ref old_content, old_row, old_col, old_visual, ref old_search_matches, old_match_index) = match self.old_state {
            Some(ref state) => state,
            None => {
                tracing::debug!("commit_revision: no old_state, skipping");
                return;
            }
        };

        let old_str = old_content.to_string();
        let new_str = self.content.to_string();

        if old_str == new_str {
            tracing::debug!("commit_revision: no changes, skipping");
            return;
        }

        let changeset = changeset::build_changeset(&old_str, &new_str);
        let inversion = changeset::invert_changeset(&changeset, &old_str);

        let forward_txn = Transaction {
            changeset,
            cursor_row: self.cursor_row,
            cursor_col: self.cursor_col,
            visual_start: self.visual_start,
            search_matches: self.search_matches.clone(),
            current_match_index: self.current_match_index,
        };
        let inverse_txn = Transaction {
            changeset: inversion,
            cursor_row: *old_row,
            cursor_col: *old_col,
            visual_start: *old_visual,
            search_matches: old_search_matches.clone(),
            current_match_index: *old_match_index,
        };

        let new_idx = self.history.len();
        tracing::debug!("commit_revision: new_idx={} parent={}", new_idx, self.current_revision);
        self.history[self.current_revision].last_child = Some(new_idx);
        self.history.push(Revision::new(self.current_revision, forward_txn, inverse_txn));
        self.current_revision = new_idx;

        if self.history.len() > 500 {
            self.history.remove(1);
            if self.current_revision > 0 {
                self.current_revision -= 1;
            }
            for i in 1..self.history.len() {
                self.history[i].parent = if self.history[i].parent > 0 { self.history[i].parent - 1 } else { 0 };
            }
            for i in 0..self.history.len() {
                if let Some(ref mut lc) = self.history[i].last_child {
                    if *lc > 0 {
                        *lc -= 1;
                    }
                }
            }
        }

        if self.http_syntax.is_some() {
            let old_str = old_content.to_string();
            self.update_http_syntax(&old_str);
        }
    }

    fn undo(&mut self) {
        if self.current_revision == 0 {
            tracing::debug!("undo: already at root");
            return;
        }
        let current_rev = &self.history[self.current_revision];
        let parent_idx = current_rev.parent;
        tracing::debug!("undo: from_revision={} parent={}", self.current_revision, parent_idx);

        current_rev.inversion.apply(
            &mut self.content,
            &mut self.cursor_row,
            &mut self.cursor_col,
            &mut self.visual_start,
            &mut self.search_matches,
            &mut self.current_match_index,
        );
        self.mode = VimMode::Normal;
        self.current_revision = parent_idx;
        if self.http_syntax.is_some() {
            let current = self.get_content();
            self.update_http_syntax(&current);
        }
    }

    fn redo(&mut self) {
        let child = match self.history[self.current_revision].last_child {
            Some(idx) => idx,
            None => {
                tracing::debug!("redo: no child");
                return;
            }
        };
        tracing::debug!("redo: from_revision={} child={}", self.current_revision, child);

        let child_rev = &self.history[child];
        child_rev.transaction.apply(
            &mut self.content,
            &mut self.cursor_row,
            &mut self.cursor_col,
            &mut self.visual_start,
            &mut self.search_matches,
            &mut self.current_match_index,
        );
        self.mode = VimMode::Normal;
        self.current_revision = child;
        if self.http_syntax.is_some() {
            let current = self.get_content();
            self.update_http_syntax(&current);
        }
    }

    pub fn get_line_len(&self, row: usize) -> usize {
        if row < self.content.len_lines() {
            let line = self.content.line(row);
            let len = line.len_chars();
            // Rope::line() includes trailing \n, subtract it
            if len > 0 && line.char(len - 1) == '\n' {
                len - 1
            } else {
                len
            }
        } else {
            0
        }
    }

    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
        if read_only && self.mode == VimMode::Insert {
            self.mode = VimMode::Normal;
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Auto-format body based on Content-Type detection
    pub fn auto_format_body(&mut self) {
        self.cmd_format("");
    }

    fn set_insert_mode(&mut self) {
        if !self.read_only {
            self.mode = VimMode::Insert;
        }
    }

    pub fn set_viewport_height(&self, height: usize) {
        self.viewport_height.store(height, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn set_viewport_width(&self, width: usize) {
        self.viewport_width.store(width, std::sync::atomic::Ordering::Relaxed);
    }

    /// 同时设置视口的宽度和高度
    pub fn set_viewport_size(&self, width: usize, height: usize) {
        self.viewport_width.store(width, std::sync::atomic::Ordering::Relaxed);
        self.viewport_height.store(height, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn get_mode(&self) -> VimMode {
        self.mode
    }

    pub fn content_lines(&self) -> Vec<String> {
        (0..self.content.len_lines()).map(|i| line_content(&self.content, i)).collect()
    }
    pub fn cursor_row(&self) -> usize { self.cursor_row }
    pub fn cursor_col(&self) -> usize { self.cursor_col }

    // Setter methods for testing
    pub fn set_cursor_position(&mut self, row: usize, col: usize) {
        self.cursor_row = row.min(self.content.len_lines().saturating_sub(1));
        self.cursor_col = col.min(self.get_line_len(self.cursor_row));
    }

    pub fn visual_start(&self) -> Option<(usize, usize)> { self.visual_start }
    pub fn scroll_row(&self) -> usize { self.scroll_row }
    pub fn scroll_col(&self) -> usize { self.scroll_col }
    pub fn viewport_height(&self) -> usize { self.viewport_height.load(std::sync::atomic::Ordering::Relaxed) }
    pub fn viewport_width(&self) -> usize { self.viewport_width.load(std::sync::atomic::Ordering::Relaxed) }

    /// 获取内容层的可用显示宽度（预留换行符标记的空间）
    ///
    /// 显示宽度 = viewport_width
    /// 内容可用宽度 = viewport_width - 2（边框） - 2（" ↩" 标记） = viewport_width - 4
    pub fn content_display_width(&self) -> usize {
        self.viewport_width()
            .saturating_sub(4) // 预留边框和 " ↩" 标记的空间
            .max(1)
    }

    pub fn command_prefix(&self) -> char { self.line_input.mode.prompt() }
    pub fn command_cursor(&self) -> usize { self.line_input.cursor }
    pub fn command_buffer(&self) -> &str { &self.line_input.buffer }
    pub fn search_matches(&self) -> &[(usize, usize, usize)] { &self.search_matches }

    pub fn is_search_match(&self, row: usize, col: usize) -> bool {
        self.search_matches.iter().any(|&(r, start, end)| r == row && col >= start && col < end)
    }

    pub fn get_content(&self) -> String {
        let text = self.content.to_string();
        if text.contains("\r\n") {
            text
        } else {
            text.replace("\n", "\r\n")
        }
    }

    pub fn is_modified(&self) -> bool {
        self.modified
    }

    pub fn is_jump_label_active(&self) -> bool {
        self.jump_label_mode.is_active()
    }

    /// 判断当前行是否需要自动换行
    #[allow(dead_code)]
    pub(super) fn line_needs_wrapping(&self) -> bool {
        self.line_needs_wrapping_at_row(self.cursor_row)
    }

    /// 判断指定行是否需要自动换行
    pub(super) fn line_needs_wrapping_at_row(&self, row: usize) -> bool {
        let display_width = self.content_display_width();
        if display_width == 0 {
            return false;
        }
        if row >= self.content.len_lines() {
            return false;
        }
        let line_len = self.get_line_len(row);
        line_len > display_width
    }

    /// 计算指定真实行占用的视觉行数
    pub fn visual_line_count_for_row(&self, row: usize) -> usize {
        if row >= self.content.len_lines() {
            return 1;
        }
        let display_width = self.content_display_width();
        if display_width == 0 {
            return 1;
        }
        let line_len = self.get_line_len(row);
        if line_len == 0 {
            return 1; // 空行占用1个视觉行
        }
        // 计算需要多少个视觉行：(line_len - 1) / display_width + 1
        ((line_len - 1) / display_width) + 1
    }

    /// 计算从第0行到指定行（不含）的总视觉行数
    fn total_visual_lines_before(&self, row: usize) -> usize {
        let mut total = 0;
        for i in 0..row.min(self.content.len_lines()) {
            total += self.visual_line_count_for_row(i);
        }
        total
    }

    /// 计算整个内容的总视觉行数
    pub fn total_visual_line_count(&self) -> usize {
        self.total_visual_lines_before(self.content.len_lines())
    }

    /// 将视觉行索引转换为真实行索引
    /// 返回 (real_row, visual_offset_in_row)
    /// visual_offset_in_row 表示是该真实行的第几个视觉行（0-based）
    pub fn visual_to_real_row(&self, visual_row: usize) -> (usize, usize) {
        let mut remaining_visual = visual_row;
        for real_row in 0..self.content.len_lines() {
            let visual_count = self.visual_line_count_for_row(real_row);
            if remaining_visual < visual_count {
                return (real_row, remaining_visual);
            }
            remaining_visual -= visual_count;
        }
        // 超出范围，返回最后一行
        let last_row = self.content.len_lines().saturating_sub(1);
        let visual_offset = self.visual_line_count_for_row(last_row).saturating_sub(1);
        (last_row, visual_offset)
    }

    /// 将光标位置（真实行+列）转换为视觉行索引
    fn cursor_to_visual_row(&self) -> usize {
        let visual_before = self.total_visual_lines_before(self.cursor_row);
        let display_width = self.content_display_width();
        if display_width == 0 {
            return visual_before;
        }
        let visual_offset = self.cursor_col / display_width;
        visual_before + visual_offset
    }

    pub fn get_jump_label_candidates(&self) -> Vec<jump_label::JumpLabel> {
        self.jump_label_mode.get_candidates_cloned()
    }

    /// 获取 HTTP 语法对象（用于渲染）
    pub fn http_syntax(&self) -> Option<&HttpSyntax> {
        self.http_syntax.as_ref()
    }

    /// 获取补全状态（用于渲染）
    pub fn completion(&self) -> Option<&completion::CompletionState> {
        self.completion.as_ref()
    }

    /// 更新补全状态（在 INSERT 模式下按键后调用）
    fn update_completion(&mut self) {
        // 只在 INSERT 模式下触发补全
        if self.mode != VimMode::Insert {
            self.completion = None;
            return;
        }

        // 只在 HTTP 内容中触发补全
        if self.http_syntax.is_none() {
            self.completion = None;
            return;
        }

        let line = if self.cursor_row < self.content.len_lines() {
            self.content.line(self.cursor_row).to_string()
        } else {
            self.completion = None;
            return;
        };
        let _line_before_cursor: String = line.chars()
            .take(self.cursor_col)
            .collect();

        // 判断当前是否在 header 行
        // HTTP 格式：第一行是请求行，之后是 headers，空行后是 body
        let is_header_section = if self.cursor_row == 0 {
            false
        } else {
            // 检查是否已经到 body 部分（空行标志 headers 结束）
            let mut found_empty = false;
            for i in 1..self.cursor_row {
                let line_text = self.content.line(i).to_string();
                let line_trimmed = line_text.trim();
                if line_trimmed.is_empty() {
                    found_empty = true;
                    break;
                }
            }
            !found_empty
        };

        if !is_header_section {
            self.completion = None;
            return;
        }

        // 保存当前的 selected_index，如果补全列表仍然有效则保持
        let current_selected_index = self.completion.as_ref().map(|c| c.selected_index);

        // 解析当前行，判断是在 header name 还是 header value 位置
        let trimmed = line.trim_start();
        let colon_pos = trimmed.find(':');

        if let Some(colon_idx) = colon_pos {
            // 有冒号，说明在 header value 位置
            // 检查光标是否在冒号后的 value 部分
            let value_start = colon_idx + 1;
            let value_part: String = trimmed.chars()
                .skip(value_start)
                .take(self.cursor_col.saturating_sub(line.len() - trimmed.len() + value_start))
                .collect::<String>()
                .trim()
                .to_string();

            // 获取 header name（冒号前的部分）
            let header_name: String = trimmed.chars()
                .take(colon_idx)
                .collect();

            // 触发 value 补全
            if !value_part.is_empty() {
                if let Some(new_completion) = completion::CompletionState::trigger_header_value(
                    &header_name,
                    &value_part,
                    self.cursor_row,
                    self.cursor_col,
                ) {
                    // 保持之前的 selected_index（如果仍在有效范围内）
                    if let Some(old_idx) = current_selected_index {
                        if old_idx < new_completion.items.len() {
                            let mut adjusted_completion = new_completion;
                            adjusted_completion.selected_index = old_idx;
                            self.completion = Some(adjusted_completion);
                        } else {
                            self.completion = Some(new_completion);
                        }
                    } else {
                        self.completion = Some(new_completion);
                    }
                } else {
                    self.completion = None;
                }
            } else {
                // value 部分为空，不显示补全
                self.completion = None;
            }
        } else {
            // 没有冒号，说明在 header name 位置
            // 计算从行首到光标位置的文本作为前缀
            let name_part: String = line.chars()
                .take(self.cursor_col)
                .collect();

            if !name_part.is_empty() {
                if let Some(new_completion) = completion::CompletionState::trigger_header_name(
                    &name_part,
                    self.cursor_row,
                    self.cursor_col,
                ) {
                    // 保持之前的 selected_index（如果仍在有效范围内）
                    if let Some(old_idx) = current_selected_index {
                        if old_idx < new_completion.items.len() {
                            let mut adjusted_completion = new_completion;
                            adjusted_completion.selected_index = old_idx;
                            self.completion = Some(adjusted_completion);
                        } else {
                            self.completion = Some(new_completion);
                        }
                    } else {
                        self.completion = Some(new_completion);
                    }
                } else {
                    self.completion = None;
                }
            } else {
                self.completion = None;
            }
        }
    }

    /// 确认补全：插入当前选中的项
    fn confirm_completion(&mut self) {
        if let Some(ref completion) = self.completion {
            if let Some(item) = completion.selected_item() {
                // 先复制需要的数据
                let insert_text = item.insert_text.clone();
                let prefix_len = item.prefix_len;
                let cursor_row = self.cursor_row;
                let cursor_col = self.cursor_col;

                // 保存状态用于撤销
                self.save_old_state();

                // 执行替换（Rope 字符索引）
                let prefix_end = cursor_col.saturating_sub(prefix_len);
                let line_start = self.content.line_to_char(cursor_row);
                let before_end = line_start + prefix_end;
                let after_start = line_start + cursor_col;
                self.content.remove(before_end..after_start);
                self.content.insert(before_end, &insert_text);

                // 更新光标位置
                let inserted_chars: Vec<char> = insert_text.chars().collect();
                self.cursor_col = prefix_end + inserted_chars.len();

                // 关闭补全
                self.completion = None;

                // 提交修订
                self.commit_revision();

                // 更新 HTTP 语法
                let current = self.get_content();
                self.update_http_syntax(&current);
            }
        }
    }

    /// 取消补全
    fn cancel_completion(&mut self) {
        self.completion = None;
    }

    /// 选择补全列表的下一项
    fn select_next_completion(&mut self) {
        if let Some(ref mut completion) = self.completion {
            completion.select_next();
        }
    }

    /// 选择补全列表的上一项
    fn select_previous_completion(&mut self) {
        if let Some(ref mut completion) = self.completion {
            completion.select_previous();
        }
    }

    /// 更新 HTTP 语法对象（在内容修改后调用）
    fn update_http_syntax(&mut self, old_content: &str) {
        let new_content = self.get_content();
        if let Some(ref mut syntax) = self.http_syntax {
            let _ = syntax.update(old_content, &new_content);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers, KeyEvent};

    fn make_editor(line_count: usize) -> VimEditor {
        let lines: Vec<String> = (0..line_count)
            .map(|i| format!("line {:04}", i))
            .collect();
        let content = lines.join("\r\n");
        let mut editor = VimEditor::new();
        editor.load_content(&content);
        editor
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn key_shift(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::SHIFT)
    }

    fn press_goto(editor: &mut VimEditor, ch: char) {
        editor.handle_key_event(key(KeyCode::Char('g')));
        editor.handle_key_event(key(KeyCode::Char(ch)));
    }

    #[test]
    fn test_scroll_half_page_down_moves_forward() {
        let mut editor = make_editor(50);
        editor.set_viewport_height(12);
        for _ in 0..8 {
            editor.handle_key_event(key(KeyCode::Char('j')));
        }
        assert_eq!(editor.scroll_row(), 2, "scroll_row after initial j moves");
        assert_eq!(editor.cursor_row(), 8, "cursor_row after initial j moves");

        press_goto(&mut editor, 'j');
        assert_eq!(editor.scroll_row(), 7, "scroll_row after gj");
        assert_eq!(editor.cursor_row(), 13, "cursor_row after gj");
    }

    #[test]
    fn test_scroll_half_page_down_clamps_at_bottom() {
        let mut editor = make_editor(15);
        editor.set_viewport_height(12);
        for _ in 0..14 {
            editor.handle_key_event(key(KeyCode::Char('j')));
        }
        press_goto(&mut editor, 'j');
        let max_scroll = editor.content_lines().len().saturating_sub(10);
        assert!(editor.scroll_row() <= max_scroll);
        assert!(editor.cursor_row() < editor.content_lines().len());
    }

    #[test]
    fn test_scroll_half_page_up_moves_backward() {
        let mut editor = make_editor(50);
        editor.set_viewport_height(12);
        for _ in 0..20 {
            editor.handle_key_event(key(KeyCode::Char('j')));
        }
        let before_scroll = editor.scroll_row();
        let before_cursor = editor.cursor_row();
        assert!(before_cursor > 5);

        press_goto(&mut editor, 'k');
        assert!(editor.scroll_row() < before_scroll);
        assert!(editor.cursor_row() < before_cursor);
    }

    #[test]
    fn test_scroll_half_page_up_stays_at_top() {
        let mut editor = make_editor(50);
        editor.set_viewport_height(12);
        press_goto(&mut editor, 'k');
        assert_eq!(editor.scroll_row(), 0);
        assert_eq!(editor.cursor_row(), 0);
    }

    #[test]
    fn test_goto_last_edit_after_insert() {
        let mut editor = make_editor(10);
        editor.set_viewport_height(12);
        for _ in 0..3 {
            editor.handle_key_event(key(KeyCode::Char('j')));
        }
        editor.handle_key_event(key(KeyCode::Char('l')));
        editor.handle_key_event(key(KeyCode::Char('l')));

        let pre_row = editor.cursor_row();
        editor.handle_key_event(key(KeyCode::Char('i')));
        assert_eq!(editor.get_mode(), VimMode::Insert);
        editor.handle_key_event(key(KeyCode::Char('X')));
        editor.handle_key_event(key(KeyCode::Char('Y')));
        editor.handle_key_event(key(KeyCode::Char('Z')));
        editor.handle_key_event(key(KeyCode::Esc));
        assert_eq!(editor.get_mode(), VimMode::Normal);
        let post_col = editor.cursor_col();
        assert_eq!(post_col, 5);

        editor.handle_key_event(key(KeyCode::Char('j')));
        editor.handle_key_event(key(KeyCode::Char('j')));
        editor.handle_key_event(key(KeyCode::Char('0')));

        press_goto(&mut editor, '.');
        assert_eq!(editor.cursor_row(), pre_row);
        assert_eq!(editor.cursor_col(), post_col);
    }

    #[test]
    fn test_goto_last_edit_with_boundary_clamp() {
        let mut editor = make_editor(3);
        editor.set_viewport_height(12);
        for _ in 0..2 {
            editor.handle_key_event(key(KeyCode::Char('j')));
        }
        editor.handle_key_event(key(KeyCode::Char('i')));
        editor.handle_key_event(key(KeyCode::Char('A')));
        editor.handle_key_event(key(KeyCode::Esc));

        editor.handle_key_event(key(KeyCode::Char('j')));
        editor.handle_key_event(key(KeyCode::Char('d')));
        editor.handle_key_event(key(KeyCode::Char('d')));

        press_goto(&mut editor, '.');
        assert!(editor.cursor_row() < editor.content_lines().len());
    }

    #[test]
    fn test_half_page_scroll_minimal_viewport() {
        let mut editor = make_editor(10);
        editor.set_viewport_height(4);

        press_goto(&mut editor, 'j');
        assert_eq!(editor.scroll_row(), 1);
        assert_eq!(editor.cursor_row(), 1);

        press_goto(&mut editor, 'k');
        assert_eq!(editor.scroll_row(), 0);
        assert_eq!(editor.cursor_row(), 0);
    }

    #[test]
    fn test_goto_last_edit_no_position() {
        let mut editor = make_editor(5);
        editor.set_viewport_height(12);
        press_goto(&mut editor, '.');
        assert_eq!(editor.cursor_row(), 0);
        assert_eq!(editor.cursor_col(), 0);
    }

    #[test]
    fn test_goto_last_edit_after_dd() {
        let mut editor = make_editor(10);
        editor.set_viewport_height(12);
        for _ in 0..5 {
            editor.handle_key_event(key(KeyCode::Char('j')));
        }
        editor.handle_key_event(key(KeyCode::Char('d')));
        editor.handle_key_event(key(KeyCode::Char('d')));

        press_goto(&mut editor, '.');
        assert!(editor.cursor_row() <= editor.content_lines().len().saturating_sub(1));
    }

    #[test]
    fn test_multi_line_yank_paste_preserves_newlines() {
        let mut editor = make_editor(5);
        editor.set_viewport_height(20);

        editor.handle_key_event(key(KeyCode::Char('j')));
        editor.handle_key_event(key(KeyCode::Char('y')));

        let content = "aaa\nbbb\nccc\nddd\neee";
        editor.load_content(content);
        editor.set_viewport_height(20);

        editor.handle_key_event(key(KeyCode::Char('j')));
        editor.handle_key_event(key(KeyCode::Char('v')));
        editor.handle_key_event(key(KeyCode::Char('j')));
        editor.handle_key_event(key(KeyCode::Char('L')));
        editor.handle_key_event(key(KeyCode::Char('y')));
        editor.handle_key_event(key(KeyCode::Esc));

        editor.handle_key_event(key(KeyCode::Char('j')));
        editor.handle_key_event(key(KeyCode::Char('j')));
        press_goto(&mut editor, 'h');

        let pre_count = editor.content_lines().len();
        editor.handle_key_event(key(KeyCode::Char('p')));

        assert_eq!(editor.content_lines().len(), pre_count + 1);
        assert_eq!(editor.content_lines()[4], "ebbbee");
        assert_eq!(editor.content_lines()[5], "ccc");
    }

    #[test]
    fn test_undo_redo_insert_mode() {
        let mut editor = make_editor(3);
        editor.set_viewport_height(20);

        editor.handle_key_event(key_shift(KeyCode::Char('A')));
        editor.handle_key_event(key(KeyCode::Char('X')));
        editor.handle_key_event(key(KeyCode::Char('Y')));
        editor.handle_key_event(key(KeyCode::Char('Z')));
        editor.handle_key_event(key(KeyCode::Esc));
        let post_edit = editor.get_content();
        assert_eq!(post_edit, "line 0000XYZ\r\nline 0001\r\nline 0002");

        editor.handle_key_event(key(KeyCode::Char('u')));
        assert_eq!(editor.get_content(), "line 0000\r\nline 0001\r\nline 0002");

        editor.handle_key_event(key(KeyCode::Char('U')));
        assert_eq!(editor.get_content(), post_edit);
    }

    #[test]
    fn test_undo_redo_delete() {
        let mut editor = make_editor(3);
        editor.set_viewport_height(20);

        editor.handle_key_event(key(KeyCode::Char('d')));
        assert_eq!(editor.content_lines()[0], "ine 0000");

        editor.handle_key_event(key(KeyCode::Char('u')));
        assert_eq!(editor.content_lines()[0], "line 0000");

        editor.handle_key_event(key(KeyCode::Char('U')));
        assert_eq!(editor.content_lines()[0], "ine 0000");
    }

    #[test]
    fn test_undo_redo_multi_step() {
        let mut editor = make_editor(3);
        editor.set_viewport_height(20);

        editor.handle_key_event(key_shift(KeyCode::Char('A')));
        editor.handle_key_event(key(KeyCode::Char('A')));
        editor.handle_key_event(key(KeyCode::Char('B')));
        editor.handle_key_event(key(KeyCode::Char('C')));
        editor.handle_key_event(key(KeyCode::Esc));

        editor.handle_key_event(key(KeyCode::Char('j')));
        editor.handle_key_event(key(KeyCode::Char('d')));

        let after_two_edits = editor.get_content();

        editor.handle_key_event(key(KeyCode::Char('u')));
        assert_eq!(editor.content_lines()[1], "line 0001");

        editor.handle_key_event(key(KeyCode::Char('u')));
        assert_eq!(editor.content_lines()[0], "line 0000");

        editor.handle_key_event(key(KeyCode::Char('U')));
        assert_eq!(editor.content_lines()[0], "line 0000ABC");

        editor.handle_key_event(key(KeyCode::Char('U')));
        assert_eq!(editor.get_content(), after_two_edits);
    }
}

// === 公共导出 ===
pub use mode::VimMode;
pub use types::{Revision, FindCharState};

pub use renderer::EditorRenderer;
