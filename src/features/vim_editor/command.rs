use crossterm::event::KeyCode;
use crate::features::vim_editor::mode::VimMode;
use super::VimEditor;

impl VimEditor {
    pub(super) fn handle_command_mode(&mut self, key: KeyCode) {
        match key {
            KeyCode::Esc => {
                self.mode = VimMode::Normal;
                self.command_buffer.clear();
                self.history_index = None;
            }
            KeyCode::Enter => {
                if self.command_prefix == ':' {
                    if !self.command_buffer.is_empty() {
                        let cmd = self.command_buffer.clone();
                        self.add_to_history(&cmd);
                        self.execute_command(&cmd);
                    }
                } else {
                    if !self.command_buffer.is_empty() {
                        let query = self.command_buffer.clone();
                        self.execute_search(&query);
                    }
                }
                self.mode = VimMode::Normal;
                self.command_buffer.clear();
                self.history_index = None;
            }
            KeyCode::Char(':') => {}
            KeyCode::Backspace => {
                self.command_buffer.pop();
            }
            KeyCode::Char(c) => {
                self.command_buffer.push(c);
                self.history_index = None;
            }
            KeyCode::Up => {
                if self.command_history.is_empty() {
                    return;
                }
                let idx = match self.history_index {
                    Some(i) if i > 0 => i - 1,
                    Some(_) => 0,
                    None => self.command_history.len() - 1,
                };
                self.history_index = Some(idx);
                self.command_buffer = self.command_history[idx].clone();
            }
            KeyCode::Down => {
                if let Some(i) = self.history_index {
                    if i + 1 < self.command_history.len() {
                        let new_idx = i + 1;
                        self.history_index = Some(new_idx);
                        self.command_buffer = self.command_history[new_idx].clone();
                    } else {
                        self.history_index = None;
                        self.command_buffer.clear();
                    }
                }
            }
            KeyCode::Left => { self.command_buffer.clear(); self.mode = VimMode::Normal; self.move_left(); }
            KeyCode::Right => { self.command_buffer.clear(); self.mode = VimMode::Normal; self.move_right(); }
            _ => {}
        }
    }

    fn execute_command(&mut self, cmd: &str) {
        let cmd = cmd.trim();
        match cmd {
            "q" | "quit" => {
                self.mode = VimMode::Normal;
            }
            "q!" => {
                self.mode = VimMode::Normal;
            }
            "w" | "write" => {
                self.action_feedback = "Written.".to_string();
            }
            "wq" => {
                self.action_feedback = "Written.".to_string();
                self.mode = VimMode::Normal;
            }
            "history" => {
                let mut lines = Vec::new();
                for (i, h) in self.command_history.iter().enumerate() {
                    lines.push(format!("  {}. {}", i + 1, h));
                }
                if lines.is_empty() {
                    self.action_feedback = "No command history.".to_string();
                } else {
                    self.action_feedback = format!("Command history:\n{}", lines.join("\n"));
                }
            }
            _ => {
                self.action_feedback = format!("Unknown command: {}", cmd);
            }
        }
    }

    fn add_to_history(&mut self, cmd: &str) {
        let trimmed = cmd.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if self.command_history.last() == Some(&trimmed) {
            return;
        }
        self.command_history.push(trimmed);
        if self.command_history.len() > 50 {
            self.command_history.remove(0);
        }
    }

    fn execute_search(&mut self, query: &str) {
        self.search_matches.clear();
        self.current_match_index = None;

        if query.is_empty() {
            self.action_feedback = String::new();
            return;
        }

        let lower_query = query.to_lowercase();
        for (row, line) in self.content.iter().enumerate() {
            let lower_line = line.to_lowercase();
            let mut start = 0;
            while let Some(col) = lower_line[start..].find(&lower_query) {
                let abs_col = start + col;
                self.search_matches.push((row, abs_col, abs_col + query.len()));
                start = abs_col + query.len();
            }
        }

        if self.search_matches.is_empty() {
            self.action_feedback = "No matches.".to_string();
        } else {
            let count = self.search_matches.len();
            self.action_feedback = format!("{} match{}.", count, if count == 1 { "" } else { "es" });
            self.current_match_index = Some(0);
            let (row, col, _) = self.search_matches[0];
            self.cursor_row = row;
            self.cursor_col = col;
        }
    }

    pub(super) fn search_next(&mut self) {
        if let Some(idx) = self.current_match_index {
            let new_idx = (idx + 1) % self.search_matches.len();
            self.current_match_index = Some(new_idx);
            let (row, col, _) = self.search_matches[new_idx];
            self.cursor_row = row;
            self.cursor_col = col;
            self.action_feedback = format!("{}/{}", new_idx + 1, self.search_matches.len());
        }
    }

    pub(super) fn search_prev(&mut self) {
        if let Some(idx) = self.current_match_index {
            let new_idx = if idx == 0 {
                self.search_matches.len() - 1
            } else {
                idx - 1
            };
            self.current_match_index = Some(new_idx);
            let (row, col, _) = self.search_matches[new_idx];
            self.cursor_row = row;
            self.cursor_col = col;
            self.action_feedback = format!("{}/{}", new_idx + 1, self.search_matches.len());
        }
    }
}
