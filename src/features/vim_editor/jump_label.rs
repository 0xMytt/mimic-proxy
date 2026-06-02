use super::VimEditor;
use crate::features::vim_editor::word_utils;
use std::collections::HashSet;

/// 跳转标签状态
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JumpLabelMode {
    /// 未激活
    Inactive,
    /// 等待第一个字符输入
    WaitingFirstChar {
        candidates: Vec<JumpLabel>,
    },
    /// 等待第二个字符输入
    WaitingSecondChar {
        first_char: char,
        word_indices: Vec<usize>,
        candidates: Vec<JumpLabel>,
    },
}

impl JumpLabelMode {
    pub fn is_active(&self) -> bool {
        !matches!(self, JumpLabelMode::Inactive)
    }

    pub fn get_candidates_cloned(&self) -> Vec<JumpLabel> {
        match self {
            JumpLabelMode::WaitingFirstChar { candidates } => candidates.clone(),
            JumpLabelMode::WaitingSecondChar { candidates, .. } => candidates.clone(),
            JumpLabelMode::Inactive => vec![],
        }
    }
}

/// 跳转标签
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JumpLabel {
    /// 行号
    pub row: usize,
    /// 列号
    pub col: usize,
    /// 标签文本（如 "a", "b"）
    pub label: String,
}

impl JumpLabel {
    pub fn new(row: usize, col: usize, label: String) -> Self {
        Self { row, col, label }
    }
}

impl VimEditor {
    /// 启动跳转单词标签模式
    /// 参照 Helix 的 jump_to_word 实现：
    /// 1. 从光标位置双向扫描可见区域
    /// 2. 使用 move_next_word_end / move_prev_word_start 推进位置
    /// 3. 检查单词是否至少 2 个 word char
    /// 4. 用 (row, col) 去重而非行号
    pub fn start_jump_word_labels(&mut self) {
        const ALPHABET: &str = "abcdefghijklmnopqrstuvwxyz";
        const MAX_LABELS: usize = 26 * 26;

        let mut words: Vec<(usize, usize)> = Vec::with_capacity(MAX_LABELS);
        let mut used_positions = HashSet::new();

        let visible_start = self.scroll_row;
        let visible_end = (self.scroll_row + self.viewport_height.load(std::sync::atomic::Ordering::Relaxed))
            .min(self.content.len_lines());

        let cursor_row = self.cursor_row;
        let cursor_col = self.cursor_col;

        let mut fwd_row = cursor_row;
        let mut fwd_col = cursor_col;
        let mut rev_row = cursor_row;
        let mut rev_col = cursor_col;

        if cursor_row < visible_end {
            let line = self.content.line(cursor_row);
            let chars: Vec<char> = line.chars().collect();
            if cursor_col < chars.len() && word_utils::is_short_word_char(chars[cursor_col]) {
                while fwd_col < chars.len() && word_utils::is_short_word_char(chars[fwd_col]) {
                    fwd_col += 1;
                }
            }
        }

        'outer: loop {
            let mut changed = false;

            // 向前扫描：参照 Helix 的 move_next_word_end 模式
            loop {
                if fwd_row >= visible_end {
                    break;
                }
                let word_end = word_utils::find_word_end(&self.content, fwd_row, fwd_col);
                let line_len = if fwd_row < self.content.len_lines() { self.content.line(fwd_row).chars().count() } else { 0 };

                if word_end > fwd_col && word_end <= line_len {
                    fwd_col = word_end;
                }

                if fwd_col >= line_len {
                    fwd_row += 1;
                    fwd_col = 0;
                    if fwd_row >= visible_end {
                        break;
                    }
                }

                // 现在从 fwd_row, fwd_col 找下一个单词开头
                match word_utils::find_next_word_start(&self.content, fwd_row, fwd_col, visible_end) {
                    Some((wr, wc)) => {
                        if !word_utils::is_valid_word_at_position(&self.content, wr, wc) {
                            fwd_row = wr;
                            fwd_col = word_utils::find_word_end(&self.content, wr, wc);
                            continue;
                        }

                        let key = (wr, wc);
                        if used_positions.contains(&key) {
                            fwd_row = wr;
                            fwd_col = word_utils::find_word_end(&self.content, wr, wc);
                            continue;
                        }

                        used_positions.insert(key);
                        words.push(key);
                        changed = true;

                        fwd_row = wr;
                        fwd_col = word_utils::find_word_end(&self.content, wr, wc);

                        if words.len() >= MAX_LABELS {
                            break 'outer;
                        }
                        break;
                    }
                    None => break,
                }
            }

            // 向后扫描：参照 Helix 的 move_prev_word_start 模式
            let mut has_more_rev = rev_row > visible_start
                || (rev_row == visible_start && rev_col > 0);

            while has_more_rev {
                match word_utils::find_prev_word_start(&self.content, rev_row, rev_col, visible_start) {
                    Some((wr, wc)) => {
                        // 推进 rev 位置到找到的单词之前
                        rev_row = wr;
                        if wc > 0 {
                            rev_col = wc - 1;
                        } else if wr > visible_start {
                            rev_row = wr - 1;
                            rev_col = if rev_row < self.content.len_lines() { self.content.line(rev_row).chars().count() } else { 0 };
                        } else {
                            has_more_rev = false;
                        }

                        if !word_utils::is_valid_word_at_position(&self.content, wr, wc) {
                            continue;
                        }

                        let key = (wr, wc);
                        if used_positions.contains(&key) {
                            continue;
                        }

                        used_positions.insert(key);
                        words.push(key);
                        changed = true;

                        if words.len() >= MAX_LABELS {
                            break 'outer;
                        }
                        break;
                    }
                    None => break,
                }
            }

            if !changed {
                break;
            }
        }

        let candidates: Vec<JumpLabel> = words
            .iter()
            .enumerate()
            .flat_map(|(i, &(row, col))| {
                let c1 = ALPHABET.chars().nth(i / 26).unwrap();
                let c2 = ALPHABET.chars().nth(i % 26).unwrap();
                vec![
                    JumpLabel::new(row, col, c1.to_string()),
                    JumpLabel::new(row, col + 1, c2.to_string()),
                ]
            })
            .collect();

        tracing::info!("gw: found {} words, {} labels", words.len(), candidates.len());
        self.jump_label_mode = JumpLabelMode::WaitingFirstChar { candidates };
    }

    pub fn handle_jump_label_input(&mut self, key: crossterm::event::KeyCode) {
        let current_mode = self.jump_label_mode.clone();
        
        match current_mode {
            JumpLabelMode::WaitingFirstChar { candidates } => {
                if let crossterm::event::KeyCode::Char(ch) = key {
                    if ch.is_ascii_lowercase() {
                    let filtered: Vec<JumpLabel> = candidates
                        .iter()
                        .filter(|label| {
                            let label_idx_in_word = candidates.iter().position(|l| *l == **label).unwrap_or(0);
                            label_idx_in_word % 2 == 0 && label.label == ch.to_string()
                        })
                        .cloned()
                        .collect();

                    if !filtered.is_empty() {
                        let word_indices: Vec<usize> = filtered
                            .iter()
                            .map(|label| candidates.iter().position(|l| *l == *label).unwrap_or(0) / 2)
                            .collect();

                        self.jump_label_mode = JumpLabelMode::WaitingSecondChar {
                            first_char: ch,
                            word_indices,
                            candidates: candidates.clone(),
                        };
                    } else {
                        self.jump_label_mode = JumpLabelMode::Inactive;
                    }
                } else {
                    self.jump_label_mode = JumpLabelMode::Inactive;
                }
            } else {
                self.jump_label_mode = JumpLabelMode::Inactive;
            }
            }

            JumpLabelMode::WaitingSecondChar { first_char, word_indices, candidates } => {
                if let crossterm::event::KeyCode::Char(ch) = key {
                    if ch.is_ascii_lowercase() {
                    for word_idx in word_indices {
                        let second_label_idx = word_idx * 2 + 1;
                        if let Some(second_label) = candidates.get(second_label_idx) {
                            if second_label.label == ch.to_string() {
                                let first_label = &candidates[word_idx * 2];
                                self.cursor_row = first_label.row;
                                self.cursor_col = first_label.col;
                                self.jump_label_mode = JumpLabelMode::Inactive;
                                self.set_feedback("JUMP", &format!("to {}{}", first_char, ch));
                                return;
                            }
                        }
                    }
                    self.jump_label_mode = JumpLabelMode::Inactive;
                } else {
                    self.jump_label_mode = JumpLabelMode::Inactive;
                }
            } else {
                self.jump_label_mode = JumpLabelMode::Inactive;
            }
            }

            JumpLabelMode::Inactive => {}
        }
    }

}
