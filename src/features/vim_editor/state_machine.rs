use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use crate::features::vim_editor::mode::VimMode;
use crate::features::vim_editor::types::FindCharState;
use crate::features::vim_editor::changes::range::{Direction, pos_to_offset, offset_to_pos, Range};
use crate::features::vim_editor::changes::textobject::{TextObject, textobject_word, textobject_pair_surround, textobject_tag, textobject_paragraph};
use super::VimEditor;
use tracing;

impl VimEditor {
    /// 处理按键输入
    pub fn handle_key_event(&mut self, event: KeyEvent) {
        self.action_feedback.clear();
        tracing::info!(
            "=== handle_key_event: code={:?} mod={:?} mode={:?} ===",
            event.code, event.modifiers, self.mode
        );
        tracing::debug!("pending_goto={}, jump_label_mode={:?}", self.pending_goto, self.jump_label_mode);
        let ctrl_pressed = event.modifiers.contains(KeyModifiers::CONTROL);
        let shift_pressed = event.modifiers.contains(KeyModifiers::SHIFT);

        // 处理跳转标签模式
        if self.is_jump_label_active() {
            self.handle_jump_label_input(event.code);
            self.ensure_cursor_in_view();
            return;
        }

        if self.find_char_state.is_some() {
            self.execute_find_char(event.code);
            self.ensure_cursor_in_view();
            return;
        }

        if self.helix_select_prefix {
            match event.code {
                KeyCode::Char('i') => {
                    self.text_object_prefix = Some('i');
                    self.pending_keys = "mi".to_string();
                }
                KeyCode::Char('a') => {
                    self.text_object_prefix = Some('a');
                    self.pending_keys = "ma".to_string();
                }
                _ => {
                    self.helix_select_prefix = false;
                    self.pending_keys.clear();
                }
            }
            self.helix_select_prefix = false;
            self.ensure_cursor_in_view();
            return;
        }

        if self.pending_goto {
            tracing::info!("=== pending_goto is TRUE, calling execute_goto({:?}) ===", event.code);
            self.pending_goto = false;
            self.pending_keys.clear();
            self.execute_goto(event.code);
            self.ensure_cursor_in_view();
            return;
        }

        if self.text_object_prefix.is_some() && (self.mode == VimMode::Normal || self.mode == VimMode::Select) {
            self.execute_text_object_select(event.code);
            self.ensure_cursor_in_view();
            return;
        }

        match self.mode {
            VimMode::Normal => self.handle_normal_mode(event.code, ctrl_pressed, shift_pressed),
            VimMode::Insert => self.handle_insert_mode(event.code, ctrl_pressed, shift_pressed),
            VimMode::Select => self.handle_select_mode(event.code, ctrl_pressed, shift_pressed),
            VimMode::Command => self.handle_command_mode(event.code, ctrl_pressed, shift_pressed),
        }

        self.ensure_cursor_in_view();
    }

    fn handle_normal_mode(&mut self, key: KeyCode, ctrl: bool, shift: bool) {
        match (key, ctrl, shift) {
            (KeyCode::Char('i'), false, false) => {
                tracing::debug!("normal: i -> Insert");
                self.save_old_state();
                self.set_insert_mode();
            }
            (KeyCode::Char('I'), false, true) => {
                tracing::debug!("normal: I -> Insert");
                self.save_old_state();
                self.cursor_col = 0;
                self.set_insert_mode();
            }
            (KeyCode::Char('a'), false, false) => {
                tracing::debug!("normal: a -> Insert");
                self.save_old_state();
                self.cursor_col = (self.cursor_col + 1).min(self.get_line_len(self.cursor_row));
                self.set_insert_mode();
            }
            (KeyCode::Char('A'), false, true) => {
                tracing::debug!("normal: A -> Insert");
                self.save_old_state();
                self.cursor_col = self.get_line_len(self.cursor_row);
                self.set_insert_mode();
            }

            (KeyCode::Char('h'), false, false) => { self.visual_start = None; self.move_left(); }
            (KeyCode::Left, false, false) => { self.visual_start = None; self.move_left(); }
            (KeyCode::Char('j'), false, false) => {
                self.visual_start = None;
                // 检查是否有任何相邻行需要换行（包括当前行、上一行、下一行）
                let has_wrapping = self.line_needs_wrapping_at_row(self.cursor_row)
                    || (self.cursor_row > 0 && self.line_needs_wrapping_at_row(self.cursor_row - 1))
                    || (self.cursor_row + 1 < self.content.len_lines() && self.line_needs_wrapping_at_row(self.cursor_row + 1));
                if has_wrapping {
                    self.move_down_visual();
                } else {
                    self.move_down();
                }
            }
            (KeyCode::Down, false, false) => {
                self.visual_start = None;
                // 检查是否有任何相邻行需要换行（包括当前行、上一行、下一行）
                let has_wrapping = self.line_needs_wrapping_at_row(self.cursor_row)
                    || (self.cursor_row > 0 && self.line_needs_wrapping_at_row(self.cursor_row - 1))
                    || (self.cursor_row + 1 < self.content.len_lines() && self.line_needs_wrapping_at_row(self.cursor_row + 1));
                if has_wrapping {
                    self.move_down_visual();
                } else {
                    self.move_down();
                }
            }
            (KeyCode::Char('k'), false, false) => {
                self.visual_start = None;
                // 检查是否有任何相邻行需要换行（包括当前行、上一行、下一行）
                let has_wrapping = self.line_needs_wrapping_at_row(self.cursor_row)
                    || (self.cursor_row > 0 && self.line_needs_wrapping_at_row(self.cursor_row - 1))
                    || (self.cursor_row + 1 < self.content.len_lines() && self.line_needs_wrapping_at_row(self.cursor_row + 1));
                if has_wrapping {
                    self.move_up_visual();
                } else {
                    self.move_up();
                }
            }
            (KeyCode::Up, false, false) => {
                self.visual_start = None;
                // 检查是否有任何相邻行需要换行（包括当前行、上一行、下一行）
                let has_wrapping = self.line_needs_wrapping_at_row(self.cursor_row)
                    || (self.cursor_row > 0 && self.line_needs_wrapping_at_row(self.cursor_row - 1))
                    || (self.cursor_row + 1 < self.content.len_lines() && self.line_needs_wrapping_at_row(self.cursor_row + 1));
                if has_wrapping {
                    self.move_up_visual();
                } else {
                    self.move_up();
                }
            }
            (KeyCode::Char('J'), _, _) => self.scroll_line_down(),
            (KeyCode::Char('K'), _, _) => self.scroll_line_up(),
            (KeyCode::Char('l'), false, false) => { self.visual_start = None; self.move_right(); }
            (KeyCode::Right, false, false) => { self.visual_start = None; self.move_right(); }
            (KeyCode::Char('w'), false, false) => { self.select_word_forward(true); }
            (KeyCode::Char('W'), _, _) => { self.select_word_forward(false); }
            (KeyCode::Char('b'), false, false) => { self.select_word_backward(true); }
            (KeyCode::Char('B'), _, _) => { self.select_word_backward(false); }
            (KeyCode::Char('e'), false, false) => { self.select_word_end_forward(true); }
            (KeyCode::Char('E'), _, _) => { self.select_word_end_forward(false); }

            (KeyCode::Char('<'), false, false) => { self.select_prev_tag(); }
            (KeyCode::Char('>'), false, false) => { self.select_next_tag(); }

            (KeyCode::Char('['), false, false) => { self.visual_start = None; self.move_prev_paragraph(); }
            (KeyCode::Char(']'), false, false) => { self.visual_start = None; self.move_next_paragraph(); }

            (KeyCode::Char('g'), false, false) => {
                self.pending_goto = true;
                self.pending_keys = "g".to_string();
            }

            (KeyCode::Char('m'), false, false) => {
                self.helix_select_prefix = true;
                self.pending_keys = "m".to_string();
            }

            (KeyCode::Char('H'), false, _) => {
                tracing::debug!("normal: H -> select to line start");
                self.visual_start = Some((self.cursor_row, self.cursor_col));
                self.move_line_start();
            }
            (KeyCode::Char('L'), false, _) => {
                tracing::debug!("normal: L -> select to line end");
                self.visual_start = Some((self.cursor_row, self.cursor_col));
                self.move_line_end();
            }

            (KeyCode::Char('?'), _, _) => {
                tracing::debug!("normal: ? -> first non-blank");
                self.visual_start = None;
                self.move_line_first_non_blank();
            }

            (KeyCode::Char('f'), false, false) => {
                self.visual_start = Some((self.cursor_row, self.cursor_col));
                self.find_char_state = Some(FindCharState {
                    direction: Direction::Forward,
                    inclusive: true,
                    extend: false,
                });
                self.pending_keys = "f".to_string();
            }
            (KeyCode::Char('F'), false, true) => {
                self.visual_start = Some((self.cursor_row, self.cursor_col));
                self.find_char_state = Some(FindCharState {
                    direction: Direction::Backward,
                    inclusive: true,
                    extend: false,
                });
                self.pending_keys = "F".to_string();
            }
            (KeyCode::Char('t'), false, false) => {
                self.visual_start = Some((self.cursor_row, self.cursor_col));
                self.find_char_state = Some(FindCharState {
                    direction: Direction::Forward,
                    inclusive: false,
                    extend: false,
                });
                self.pending_keys = "t".to_string();
            }
            (KeyCode::Char('T'), false, true) => {
                self.visual_start = Some((self.cursor_row, self.cursor_col));
                self.find_char_state = Some(FindCharState {
                    direction: Direction::Backward,
                    inclusive: false,
                    extend: false,
                });
                self.pending_keys = "T".to_string();
            }

            (KeyCode::Char('d'), false, _) if !self.read_only => {
                tracing::debug!("normal: d");
                self.save_old_state();
                if self.visual_start.is_some() {
                    if let Some(text) = self.get_visual_text() {
                        self.set_feedback("DELETE", &text);
                    }
                    self.delete_visual_no_yank();
                    self.visual_start = None;
                } else {
                    let line = self.content.line(self.cursor_row);
                    let chars: Vec<char> = line.chars().collect();
                    if self.cursor_col < chars.len() {
                        self.set_feedback("DELETE", &chars[self.cursor_col].to_string());
                    }
                    self.delete_char();
                }
                self.commit_revision();
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
            }
            (KeyCode::Char('D'), _, _) if !self.read_only => {
                tracing::debug!("normal: D");
                self.save_old_state();
                if self.visual_start.is_some() {
                    if let Some(text) = self.get_visual_text() {
                        self.set_feedback("CUT", &text);
                    }
                    self.yank_visual();
                    self.delete_visual_no_yank();
                    self.visual_start = None;
                } else {
                    let line = self.content.line(self.cursor_row).to_string();
                    let chars: Vec<char> = line.chars().collect();
                    if self.cursor_col < chars.len() {
                        let c = chars[self.cursor_col].to_string();
                        self.save_to_clipboard(c.clone());
                        self.set_feedback("CUT", &c);
                    }
                    self.delete_char();
                }
                self.commit_revision();
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
            }
            (KeyCode::Char('c'), false, _) if !self.read_only => {
                tracing::debug!("normal: c");
                self.save_old_state();
                if self.visual_start.is_some() {
                    self.delete_visual_no_yank();
                    self.visual_start = None;
                } else {
                    self.substitute_char();
                }
            }
            (KeyCode::Char('C'), _, _) if !self.read_only => {
                tracing::debug!("normal: C");
                self.save_old_state();
                if self.visual_start.is_some() {
                    self.delete_visual_no_yank();
                    self.visual_start = None;
                }
                let line = self.content.line(self.cursor_row);
                let chars: Vec<char> = line.chars().collect();
                let before: String = chars[..self.cursor_col].iter().collect();
                let char_start = self.content.line_to_char(self.cursor_row);
                let char_end = self.content.line_to_char(self.cursor_row + 1);
                let needs_newline = self.cursor_row + 1 < self.content.len_lines();
                let replacement = if needs_newline { format!("{}\n", before) } else { before };
                self.content.remove(char_start..char_end);
                self.content.insert(char_start, &replacement);
                self.set_insert_mode();
            }
            (KeyCode::Char('y'), false, false) => {
                tracing::debug!("normal: y");
                if self.visual_start.is_some() {
                    if let Some(text) = self.get_visual_text() {
                        self.set_feedback("YANK", &text);
                    }
                    self.yank_visual();
                } else {
                    let line = self.content.line(self.cursor_row);
                    let chars: Vec<char> = line.chars().collect();
                    if self.cursor_col < chars.len() {
                        let c = chars[self.cursor_col].to_string();
                        self.save_to_clipboard(c.clone());
                        self.set_feedback("YANK", &c);
                    }
                }
            }
            (KeyCode::Char('p'), false, false) if !self.read_only => {
                tracing::debug!("normal: p (paste after)");
                self.save_old_state();
                let content = self.clipboard_content();
                self.paste(false);
                self.commit_revision();
                self.set_feedback("PASTE", &content);
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
            }
            (KeyCode::Char('p'), false, true) | (KeyCode::Char('P'), false, _) if !self.read_only => {
                tracing::debug!("normal: P (paste before)");
                self.save_old_state();
                let content = self.clipboard_content();
                self.paste(true);
                self.commit_revision();
                self.set_feedback("PASTE", &content);
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
            }

            (KeyCode::Char('o'), false, false) | (KeyCode::Char('o'), false, true) if !self.read_only => {
                tracing::debug!("normal: o (open below)");
                self.save_old_state();
                self.open_line_below();
            }
            (KeyCode::Char('O'), false, false) | (KeyCode::Char('O'), false, true) if !self.read_only => {
                tracing::debug!("normal: O (open above)");
                self.save_old_state();
                self.open_line_above();
            }

            (KeyCode::Char('u'), false, false) => {
                tracing::debug!("normal: u (undo)");
                self.undo();
            }
            (KeyCode::Char('u'), false, true) | (KeyCode::Char('U'), _, _) => {
                tracing::debug!("normal: U (redo)");
                self.redo();
            }

            (KeyCode::Char('v'), false, false) => {
                tracing::debug!("normal: v -> Select");
                self.mode = VimMode::Select;
                if self.visual_start.is_none() {
                    self.visual_start = Some((self.cursor_row, self.cursor_col));
                }
            }

            (KeyCode::Char(':'), false, _) => {
                self.line_input.mode = crate::shared::infrastructure::line_input::LineEditMode::Command;
                self.line_input.activate();
                self.mode = VimMode::Command;
            }

            (KeyCode::Char('/'), false, _) => {
                self.line_input.mode = crate::shared::infrastructure::line_input::LineEditMode::Search;
                self.line_input.activate();
                self.mode = VimMode::Command;
            }

            (KeyCode::Char('n'), false, false) => {
                if !self.search_matches.is_empty() {
                    self.search_next();
                }
            }
            (KeyCode::Char('N'), _, _) => {
                if !self.search_matches.is_empty() {
                    self.search_prev();
                }
            }

            (KeyCode::Esc, false, false) => {
                if !self.action_feedback.is_empty() {
                    self.action_feedback.clear();
                } else if self.visual_start.is_some() {
                    self.visual_start = None;
                }
            }

            _ => {}
        }
    }

    fn handle_insert_mode(&mut self, key: KeyCode, ctrl: bool, _shift: bool) {
        // 如果补全处于激活状态，优先处理补全相关按键
        let completion_active = self.completion.is_some();

        match (key, ctrl) {
            (KeyCode::Esc, false) => {
                if completion_active {
                    // Esc 关闭补全
                    self.cancel_completion();
                } else {
                    tracing::debug!("insert: Esc -> Normal");
                    self.commit_revision();
                    self.old_state = None;
                    self.last_edit_position = Some((self.cursor_row, self.cursor_col));
                    self.mode = VimMode::Normal;
                }
            }
            (KeyCode::Char('c'), true) => {
                tracing::debug!("insert: Ctrl+C -> Normal");
                self.cancel_completion();
                self.commit_revision();
                self.old_state = None;
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
                self.mode = VimMode::Normal;
            }

            (KeyCode::Enter, false) => {
                if completion_active {
                    // Enter 确认补全
                    self.confirm_completion();
                } else {
                    self.insert_newline();
                }
            }
            (KeyCode::Tab, false) => {
                if completion_active {
                    // Tab 选择下一项
                    self.select_next_completion();
                } else {
                    self.insert_tab();
                }
            }
            (KeyCode::Up, _) => {
                if completion_active {
                    // Up 选择上一项
                    self.select_previous_completion();
                } else {
                    self.move_up();
                }
            }
            (KeyCode::Down, _) => {
                if completion_active {
                    // Down 选择下一项
                    self.select_next_completion();
                } else {
                    self.move_down();
                }
            }

            (KeyCode::Char(c), false) => {
                self.insert_char(c);
            }
            (KeyCode::Backspace, false) => {
                self.backspace();
            }
            (KeyCode::Delete, false) => {
                self.delete_forward();
            }

            (KeyCode::Left, _) => self.move_left(),
            (KeyCode::Right, _) => self.move_right(),

            _ => {}
        }

        // 在按键处理后更新补全状态
        // 但 Esc 不触发更新（因为已经关闭了）
        if key != KeyCode::Esc {
            self.update_completion();
        }
    }

    fn handle_select_mode(&mut self, key: KeyCode, ctrl: bool, shift: bool) {
        match (key, ctrl, shift) {
            (KeyCode::Esc, _, _) => {
                tracing::debug!("select: Esc -> Normal");
                self.mode = VimMode::Normal;
                self.visual_start = None;
            }
            (KeyCode::Char('v'), false, _) => {
                tracing::debug!("select: v -> Normal");
                self.mode = VimMode::Normal;
                self.visual_start = None;
            }

            (KeyCode::Char('h'), false, _) | (KeyCode::Left, false, _) => self.move_left(),
            (KeyCode::Char('j'), false, _) | (KeyCode::Down, false, _) => {
                // 检查是否有任何相邻行需要换行
                let has_wrapping = self.line_needs_wrapping_at_row(self.cursor_row)
                    || (self.cursor_row > 0 && self.line_needs_wrapping_at_row(self.cursor_row - 1))
                    || (self.cursor_row + 1 < self.content.len_lines() && self.line_needs_wrapping_at_row(self.cursor_row + 1));
                if has_wrapping {
                    self.move_down_visual();
                } else {
                    self.move_down();
                }
            }
            (KeyCode::Char('k'), false, _) | (KeyCode::Up, false, _) => {
                // 检查是否有任何相邻行需要换行
                let has_wrapping = self.line_needs_wrapping_at_row(self.cursor_row)
                    || (self.cursor_row > 0 && self.line_needs_wrapping_at_row(self.cursor_row - 1))
                    || (self.cursor_row + 1 < self.content.len_lines() && self.line_needs_wrapping_at_row(self.cursor_row + 1));
                if has_wrapping {
                    self.move_up_visual();
                } else {
                    self.move_up();
                }
            }
            (KeyCode::Char('l'), false, _) | (KeyCode::Right, false, _) => self.move_right(),
            (KeyCode::Char('?'), _, _) => self.move_line_first_non_blank(),
            (KeyCode::Char('H'), false, _) => self.move_line_start(),
            (KeyCode::Char('L'), false, _) => self.move_line_end(),

            (KeyCode::Char('w'), false, false) => self.move_next_short_word(),
            (KeyCode::Char('W'), _, _) => self.move_next_long_word(),
            (KeyCode::Char('b'), false, false) => self.move_prev_short_word(),
            (KeyCode::Char('B'), _, _) => self.move_prev_long_word(),
            (KeyCode::Char('e'), false, false) => self.move_next_short_word_end(),
            (KeyCode::Char('E'), _, _) => self.move_next_long_word_end(),

            (KeyCode::Char('<'), false, _) => self.select_prev_tag(),
            (KeyCode::Char('>'), false, _) => self.select_next_tag(),

            (KeyCode::Char('['), false, _) => self.move_prev_paragraph(),
            (KeyCode::Char(']'), false, _) => self.move_next_paragraph(),

            (KeyCode::Char('g'), false, _) => {
                self.pending_goto = true;
                self.pending_keys = "g".to_string();
            }

            (KeyCode::Char('m'), false, _) => {
                self.helix_select_prefix = true;
                self.pending_keys = "m".to_string();
            }

            (KeyCode::Char('f'), false, false) => {
                self.find_char_state = Some(FindCharState {
                    direction: Direction::Forward,
                    inclusive: true,
                    extend: false,
                });
                self.pending_keys = "f".to_string();
            }
            (KeyCode::Char('F'), false, _) => {
                self.find_char_state = Some(FindCharState {
                    direction: Direction::Backward,
                    inclusive: true,
                    extend: false,
                });
                self.pending_keys = "F".to_string();
            }
            (KeyCode::Char('t'), false, false) => {
                self.find_char_state = Some(FindCharState {
                    direction: Direction::Forward,
                    inclusive: false,
                    extend: false,
                });
                self.pending_keys = "t".to_string();
            }
            (KeyCode::Char('T'), false, _) => {
                self.find_char_state = Some(FindCharState {
                    direction: Direction::Backward,
                    inclusive: false,
                    extend: false,
                });
                self.pending_keys = "T".to_string();
            }

            (KeyCode::Char('y'), false, _) => {
                tracing::debug!("select: y");
                if let Some(text) = self.get_visual_text() {
                    self.set_feedback("YANK", &text);
                }
                self.yank_visual();
            }

            (KeyCode::Char('p'), false, _) if !self.read_only => {
                tracing::debug!("select: p");
                self.save_old_state();
                let content = self.clipboard_content();
                self.paste(false);
                self.commit_revision();
                self.set_feedback("PASTE", &content);
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
            }
            (KeyCode::Char('P'), false, _) if !self.read_only => {
                tracing::debug!("select: P");
                self.save_old_state();
                let content = self.clipboard_content();
                self.paste(true);
                self.commit_revision();
                self.set_feedback("PASTE", &content);
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
            }

            (KeyCode::Char('o'), false, _) if !self.read_only => {
                tracing::debug!("select: o");
                self.open_line_below();
            }
            (KeyCode::Char('O'), false, _) if !self.read_only => {
                tracing::debug!("select: O");
                self.open_line_above();
            }

            (KeyCode::Char('d'), false, _) if !self.read_only => {
                tracing::debug!("select: d");
                self.save_old_state();
                if let Some(text) = self.get_visual_text() {
                    self.set_feedback("DELETE", &text);
                }
                self.delete_visual_no_yank();
                self.commit_revision();
                self.mode = VimMode::Normal;
                self.visual_start = None;
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
            }

            (KeyCode::Char('D'), false, _) if !self.read_only => {
                tracing::debug!("select: D");
                self.save_old_state();
                if let Some(text) = self.get_visual_text() {
                    self.set_feedback("CUT", &text);
                }
                self.yank_visual();
                self.delete_visual_no_yank();
                self.commit_revision();
                self.mode = VimMode::Normal;
                self.visual_start = None;
                self.last_edit_position = Some((self.cursor_row, self.cursor_col));
            }

            (KeyCode::Char('c'), false, _) if !self.read_only => {
                tracing::debug!("select: c");
                self.save_old_state();
                self.delete_visual_no_yank();
                self.set_insert_mode();
                self.visual_start = None;
            }

            (KeyCode::Char(':'), false, _) => {
                self.line_input.mode = crate::shared::infrastructure::line_input::LineEditMode::Command;
                self.line_input.activate();
                self.mode = VimMode::Command;
            }

            _ => {}
        }
    }

    fn execute_find_char(&mut self, key: KeyCode) {
        let state = match self.find_char_state.take() {
            Some(s) => s,
            None => return,
        };

        let ch = match key {
            KeyCode::Char(c) => c,
            KeyCode::Tab => '\t',
            _ => {
                self.pending_keys.clear();
                return;
            }
        };

        self.pending_keys.push(ch);

        let line = self.content.line(self.cursor_row);
        let line_len = line.chars().count();
        let cursor_pos = self.cursor_col.min(line_len);

        let search_start = match (state.inclusive, state.direction) {
            (true, Direction::Forward) => cursor_pos.saturating_add(1),
            (true, Direction::Backward) => cursor_pos,
            (false, Direction::Forward) => cursor_pos.saturating_add(1),
            (false, Direction::Backward) => cursor_pos,
        };

        let found_pos = if state.direction == Direction::Forward {
            let chars: Vec<char> = line.chars().collect();
            let start = if chars.is_empty() { 0 } else { search_start.min(line_len) };
            (start..line_len).find(|&i| chars[i] == ch)
        } else {
            let chars: Vec<char> = line.chars().collect();
            let end = search_start.min(line_len);
            (0..end).rev().find(|&i| chars[i] == ch)
        };

        match found_pos {
            Some(pos) => {
                let target = if state.inclusive {
                    pos
                } else {
                    match state.direction {
                        Direction::Forward => pos.saturating_sub(1),
                        Direction::Backward => pos.saturating_add(1),
                    }
                };

                let target = target.min(line_len);

                if state.extend && self.visual_start.is_some() {
                    self.cursor_col = target;
                } else if state.extend {
                    self.visual_start = Some((self.cursor_row, self.cursor_col));
                    self.cursor_col = target;
                } else if self.visual_start.is_some() {
                    self.cursor_col = target;
                } else {
                    self.cursor_col = target;
                }
            }
            None => {
                let len = self.pending_keys.len();
                if len > 0 {
                    self.pending_keys.truncate(len - 1);
                }
            }
        }
    }

    fn execute_text_object_select(&mut self, key: KeyCode) {
        let inside = self.text_object_prefix == Some('i');
        let around = self.text_object_prefix == Some('a');

        if !inside && !around {
            self.text_object_prefix = None;
            self.pending_keys.clear();
            return;
        }

        let textobject = if inside { TextObject::Inside } else { TextObject::Around };

        let pos = pos_to_offset(&self.content, self.cursor_row, self.cursor_col);
        let range = Range::point(pos);

        let result_range = match key {
            KeyCode::Char('w') => textobject_word(&self.content, range, textobject, false),
            KeyCode::Char('W') => textobject_word(&self.content, range, textobject, true),
            KeyCode::Char('t') => textobject_tag(&self.content, range, textobject),
            KeyCode::Char('b') | KeyCode::Char('(') | KeyCode::Char(')') => {
                textobject_pair_surround(&self.content, range, textobject, '(', 1)
            }
            KeyCode::Char('B') | KeyCode::Char('{') | KeyCode::Char('}') => {
                textobject_pair_surround(&self.content, range, textobject, '{', 1)
            }
            KeyCode::Char('[') | KeyCode::Char(']') => {
                textobject_pair_surround(&self.content, range, textobject, '[', 1)
            }
            KeyCode::Char('\'') => {
                textobject_pair_surround(&self.content, range, textobject, '\'', 1)
            }
            KeyCode::Char('"') => {
                textobject_pair_surround(&self.content, range, textobject, '"', 1)
            }
            KeyCode::Char('p') => {
                textobject_paragraph(&self.content, range, textobject)
            }
            _ => {
                self.text_object_prefix = None;
                self.pending_keys.clear();
                return;
            }
        };

        let (anchor_row, anchor_col) = offset_to_pos(&self.content, result_range.from());
        let (head_row, head_col) = offset_to_pos(&self.content, result_range.cursor());

        self.visual_start = Some((anchor_row, anchor_col));
        self.cursor_row = head_row;
        self.cursor_col = head_col;

        self.text_object_prefix = None;
        self.pending_keys.clear();

        if let Some(text) = self.get_visual_text() {
            self.set_feedback("SELECT", &text);
        }
    }

    fn execute_goto(&mut self, key: KeyCode) {
        tracing::info!("=== execute_goto called with key={:?} ===", key);
        let clear_visual = self.mode == VimMode::Normal;
        if clear_visual {
            self.visual_start = None;
        }
        match key {
            KeyCode::Char('w') => {
                tracing::info!("Calling start_jump_word_labels()...");
                self.start_jump_word_labels();
                tracing::info!("start_jump_word_labels() returned");
            }
            KeyCode::Char('h') => self.move_line_start(),
            KeyCode::Char('l') => self.move_line_end(),
            KeyCode::Char('s') => self.move_line_first_non_blank(),
            KeyCode::Char('f') => self.move_first_line(),
            KeyCode::Char('e') => self.move_last_line(),
            KeyCode::Char('t') => self.goto_window_top(),
            KeyCode::Char('c') => self.goto_window_center(),
            KeyCode::Char('b') => self.goto_window_bottom(),
            KeyCode::Char('j') => self.scroll_half_page_down(),
            KeyCode::Char('k') => self.scroll_half_page_up(),
            KeyCode::Char('.') => self.goto_last_edit(),
            _ => {}
        }
    }
}
