use crate::features::vim_editor::mode::VimMode;
use super::VimEditor;

impl VimEditor {
    pub fn mode_indicator(&self) -> &str {
        self.mode.indicator()
    }

    pub fn get_pending_keys(&self) -> &str {
        &self.pending_keys
    }

    pub(super) fn set_feedback(&mut self, prefix: &str, content: &str) {
        let max_len = 80;
        if content.len() > max_len {
            self.action_feedback = format!("{}: {}… ({} chars)", prefix, &content[..max_len], content.len());
        } else {
            self.action_feedback = format!("{}: {}", prefix, content);
        }
    }

    pub fn get_command_line(&self) -> String {
        if self.mode == VimMode::Command {
            return format!("{}{}", self.command_prefix, self.command_buffer);
        }
        if !self.pending_keys.is_empty() {
            return self.pending_keys.clone();
        }
        if !self.action_feedback.is_empty() {
            return self.action_feedback.clone();
        }
        if self.visual_start.is_some() {
            if let Some(text) = self.get_visual_text() {
                let max_len = 100;
                if text.chars().count() > max_len {
                    let truncated: String = text.chars().take(max_len).collect();
                    return format!("SELECT: {}… ({} total)", truncated, text.len());
                }
                return format!("SELECT: {}", text);
            }
        }
        String::new()
    }
}
