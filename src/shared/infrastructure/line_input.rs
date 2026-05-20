//! Unified single-line input module
//!
//! Provides different line input modes for various editor scenarios:
//! - Command: `:` prompt with history navigation
//! - Search: `/` prompt with history navigation
//! - Terminal: Direct input without history
//! - Filter: Real-time filtering without history navigation

use crossterm::event::KeyCode;

/// Line input mode type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEditMode {
    /// Command mode (`:` prompt) - with history navigation
    Command,
    /// Search mode (`/` prompt) - with history navigation
    Search,
    /// Terminal mode - direct input, no history
    Terminal,
    /// Filter mode - real-time filtering, no history navigation
    Filter,
}

impl LineEditMode {
    /// Get the prompt character for this mode
    pub fn prompt(&self) -> char {
        match self {
            LineEditMode::Command => ':',
            LineEditMode::Search => '/',
            LineEditMode::Terminal => '$',
            LineEditMode::Filter => '>',
        }
    }

    /// Whether this mode supports history navigation
    pub fn supports_history(&self) -> bool {
        match self {
            LineEditMode::Command | LineEditMode::Search | LineEditMode::Terminal => true,
            LineEditMode::Filter => false,
        }
    }

    /// Whether this mode shows the prompt character in the buffer
    pub fn show_prompt_in_buffer(&self) -> bool {
        match self {
            LineEditMode::Command | LineEditMode::Search => true,
            LineEditMode::Terminal | LineEditMode::Filter => false,
        }
    }
}

/// Unified line input state and behavior
pub struct LineInput {
    /// Current mode
    pub mode: LineEditMode,
    /// Input buffer
    pub buffer: String,
    /// Cursor position in buffer
    pub cursor: usize,
    /// Command history (for Command and Search modes)
    pub history: Vec<String>,
    /// Current history navigation index
    pub history_index: Option<usize>,
    /// Whether the prompt character should be displayed
    pub show_prompt: bool,
}

impl LineInput {
    /// Create a new line input state
    pub fn new(mode: LineEditMode) -> Self {
        Self {
            mode,
            buffer: String::new(),
            cursor: 0,
            history: Vec::new(),
            history_index: None,
            show_prompt: mode.show_prompt_in_buffer(),
        }
    }

    /// Create a command mode input
    pub fn command() -> Self {
        Self::new(LineEditMode::Command)
    }

    /// Create a search mode input
    pub fn search() -> Self {
        Self::new(LineEditMode::Search)
    }

    /// Create a terminal mode input
    pub fn terminal() -> Self {
        Self::new(LineEditMode::Terminal)
    }

    /// Create a filter mode input
    pub fn filter() -> Self {
        Self::new(LineEditMode::Filter)
    }

    /// Activate the input (show prompt in buffer)
    pub fn activate(&mut self) {
        self.show_prompt = true;
        if self.mode.show_prompt_in_buffer() {
            self.buffer = self.mode.prompt().to_string();
            self.cursor = 1;
        } else {
            self.buffer.clear();
            self.cursor = 0;
        }
    }

    /// Deactivate the input
    pub fn deactivate(&mut self) {
        self.show_prompt = false;
        self.buffer.clear();
        self.cursor = 0;
        self.history_index = None;
    }

    /// Get the full display text (prompt + buffer)
    /// Note: buffer already contains the prompt for Command/Search modes
    pub fn display_text(&self) -> String {
        self.buffer.clone()
    }

    /// Get the actual input text (without prompt)
    pub fn input_text(&self) -> &str {
        if self.mode.show_prompt_in_buffer() && self.buffer.len() > 1 {
            &self.buffer[1..]
        } else {
            &self.buffer
        }
    }

    /// Handle a key event in line input mode
    ///
    /// Returns `true` if the key was handled, `false` otherwise
    pub fn handle_key(&mut self, key: KeyCode, ctrl_pressed: bool, _shift_pressed: bool) -> bool {
        match key {
            KeyCode::Esc => {
                self.deactivate();
                return true;
            }
            KeyCode::Enter => {
                // Return true to signal submission, but don't deactivate here
                // (caller should call deactivate after getting the input)
                return true;
            }
            KeyCode::Char('u') if ctrl_pressed => {
                // Ctrl+U: Clear to beginning of line
                if self.mode.show_prompt_in_buffer() {
                    self.buffer = self.mode.prompt().to_string();
                    self.cursor = 1;
                } else {
                    self.buffer.clear();
                    self.cursor = 0;
                }
                self.history_index = None;
                return true;
            }
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    self.buffer.remove(self.cursor - 1);
                    self.cursor -= 1;
                }
                self.history_index = None;
                return true;
            }
            KeyCode::Delete => {
                if self.cursor < self.buffer.len() {
                    self.buffer.remove(self.cursor);
                }
                self.history_index = None;
                return true;
            }
            KeyCode::Char(c) => {
                self.buffer.insert(self.cursor, c);
                self.cursor += 1;
                self.history_index = None;
                return true;
            }
            KeyCode::Up => {
                if !self.mode.supports_history() {
                    return false; // Let caller handle it
                }
                if self.history.is_empty() {
                    return true;
                }
                let idx = match self.history_index {
                    Some(i) if i > 0 => i - 1,
                    Some(_) => 0,
                    None => self.history.len() - 1,
                };
                self.history_index = Some(idx);
                self.buffer = self.history[idx].clone();
                if self.mode.show_prompt_in_buffer() {
                    self.buffer = format!("{}{}", self.mode.prompt(), self.history[idx]);
                }
                self.cursor = self.buffer.len();
                return true;
            }
            KeyCode::Down => {
                if !self.mode.supports_history() {
                    return false; // Let caller handle it
                }
                if let Some(i) = self.history_index {
                    if i + 1 < self.history.len() {
                        let new_idx = i + 1;
                        self.history_index = Some(new_idx);
                        self.buffer = self.history[new_idx].clone();
                        if self.mode.show_prompt_in_buffer() {
                            self.buffer = format!("{}{}", self.mode.prompt(), self.history[new_idx]);
                        }
                        self.cursor = self.buffer.len();
                    } else {
                        self.history_index = None;
                        self.buffer.clear();
                        if self.mode.show_prompt_in_buffer() {
                            self.buffer = self.mode.prompt().to_string();
                        }
                        self.cursor = 1;
                    }
                }
                return true;
            }
            KeyCode::Left => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                }
                return true;
            }
            KeyCode::Right => {
                if self.cursor < self.buffer.len() {
                    self.cursor += 1;
                }
                return true;
            }
            _ => false,
        }
    }

    /// Add current input to history
    pub fn add_to_history(&mut self) {
        let input = self.input_text().to_string();
        if input.is_empty() {
            return;
        }
        if self.history.last() == Some(&input) {
            return;
        }
        self.history.push(input);
        if self.history.len() > 50 {
            self.history.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_line_edit_mode_prompts() {
        assert_eq!(LineEditMode::Command.prompt(), ':');
        assert_eq!(LineEditMode::Search.prompt(), '/');
        assert_eq!(LineEditMode::Terminal.prompt(), '$');
        assert_eq!(LineEditMode::Filter.prompt(), '>');
    }

    #[test]
    fn test_line_edit_mode_history_support() {
        assert!(LineEditMode::Command.supports_history());
        assert!(LineEditMode::Search.supports_history());
        assert!(LineEditMode::Terminal.supports_history()); // Terminal 支持历史记录
        assert!(!LineEditMode::Filter.supports_history());
    }

    #[test]
    fn test_line_input_activate() {
        let mut input = LineInput::command();
        input.activate();
        assert_eq!(input.buffer, ":");
        assert_eq!(input.cursor, 1);
    }

    #[test]
    fn test_line_input_text_extraction() {
        let mut input = LineInput::command();
        input.buffer = ":test".to_string();
        assert_eq!(input.input_text(), "test");

        input.mode = LineEditMode::Terminal;
        input.buffer = "test".to_string();
        assert_eq!(input.input_text(), "test");
    }
}
