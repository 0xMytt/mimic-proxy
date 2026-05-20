use crossterm::event::KeyCode;
use crate::features::vim_editor::mode::VimMode;
use crate::features::codec::{Codec, AsciiCodec, Base64Codec, HexCodec, HtmlCodec, Rot13Codec, UrlCodec, Utf16Codec, Utf8Codec};
use crate::shared::infrastructure::line_input::LineEditMode;
use super::VimEditor;

impl VimEditor {
    pub(super) fn handle_command_mode(&mut self, key: KeyCode, ctrl_pressed: bool, shift_pressed: bool) {
        let handled = self.line_input.handle_key(key, ctrl_pressed, shift_pressed);

        if !handled {
            // Let other handlers process unhandled keys
            return;
        }

        if key == KeyCode::Esc {
            self.mode = VimMode::Normal;
            return;
        }

        // Handle Enter key separately to check for submission
        if key == KeyCode::Enter {
            if self.line_input.mode == LineEditMode::Command {
                if !self.line_input.input_text().is_empty() {
                    let cmd = self.line_input.input_text().to_string();
                    self.line_input.add_to_history();
                    self.execute_command(&cmd);
                }
            } else if self.line_input.mode == LineEditMode::Search {
                if !self.line_input.input_text().is_empty() {
                    let query = self.line_input.input_text().to_string();
                    self.execute_search(&query);
                }
            }
            self.mode = VimMode::Normal;
            self.line_input.deactivate();
        }
    }

    fn execute_command(&mut self, cmd: &str) {
        let cmd = cmd.trim();
        if cmd.is_empty() {
            return;
        }

        // Parse command and arguments
        let parts: Vec<&str> = cmd.splitn(2, ' ').collect();
        let command = parts[0];
        let args = parts.get(1).map(|s| s.trim()).unwrap_or("");

        match command {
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
            "clear" => {
                self.visual_start = None;
                self.search_matches.clear();
                self.current_match_index = None;
                self.action_feedback = "Selection cleared.".to_string();
            }
            "history" => {
                let mut lines = Vec::new();
                for (i, h) in self.line_input.history.iter().enumerate() {
                    lines.push(format!("  {}. {}", i + 1, h));
                }
                if lines.is_empty() {
                    self.action_feedback = "No command history.".to_string();
                } else {
                    self.action_feedback = format!("Command history:\n{}", lines.join("\n"));
                }
            }
            "swt" => self.cmd_switch_method(args),
            "fmt" => self.cmd_format(args),
            "enc" => self.cmd_encode(args, false),
            "dec" => self.cmd_decode(args, false),
            "prt-e" => self.cmd_encode(args, true),
            "prt-d" => self.cmd_decode(args, true),
            "replace" => self.cmd_replace(args),
            "find" => self.cmd_find(args),
            "findr" => self.cmd_findr(args),
            "load" => self.cmd_load(args),
            "save" => self.cmd_save(args),
            "curl" => self.cmd_curl(args),
            "save-syntax-tree" => self.cmd_save_syntax_tree(args),
            _ => {
                self.action_feedback = format!("Unknown command: {}", command);
            }
        }
    }

    // Note: add_to_history is now handled by line_input.add_to_history()
    // This method is kept for compatibility but delegates to line_input
    fn add_to_history(&mut self, _cmd: &str) {
        self.line_input.add_to_history();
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

    fn execute_search_regex(&mut self, pattern: &str) {
        self.search_matches.clear();
        self.current_match_index = None;

        if pattern.is_empty() {
            self.action_feedback = String::new();
            return;
        }

        match regex::RegexBuilder::new(pattern).case_insensitive(true).build() {
            Ok(re) => {
                for (row, line) in self.content.iter().enumerate() {
                    for mat in re.find_iter(line) {
                        self.search_matches.push((row, mat.start(), mat.end()));
                    }
                }
            }
            Err(e) => {
                self.action_feedback = format!("Invalid regex: {}", e);
                return;
            }
        }

        if self.search_matches.is_empty() {
            self.action_feedback = "No matches.".to_string();
        } else {
            let count = self.search_matches.len();
            self.action_feedback = format!("{} regex match{}.", count, if count == 1 { "" } else { "es" });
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

    // ========== Extended Commands ==========

    /// Switch HTTP method (:swt GET/POST/...)
    fn cmd_switch_method(&mut self, method: &str) {
        if method.is_empty() {
            self.action_feedback = "Usage: :swt <GET/POST/PUT/DELETE/...>".to_string();
            return;
        }

        if self.content.is_empty() {
            self.action_feedback = "No content to modify".to_string();
            return;
        }

        let first_line = self.content[0].clone();
        let parts: Vec<&str> = first_line.splitn(3, ' ').collect();

        if parts.len() < 2 {
            self.action_feedback = "Invalid HTTP request line".to_string();
            return;
        }

        // Save state for undo
        self.save_old_state();

        let new_line = format!("{} {}", method.to_uppercase(), &first_line[parts[0].len()..]);
        self.content[0] = new_line;
        self.modified = true;

        // Commit revision for undo/redo
        self.commit_revision();

        self.action_feedback = format!("Method changed to {}", method.to_uppercase());
    }

    /// Format body content (:fmt json/xml)
    fn cmd_format(&mut self, format_type: &str) {
        let format_type = format_type.to_lowercase();

        match format_type.as_str() {
            "json" => self.format_json(),
            "xml" => self.format_xml(),
            _ => {
                self.action_feedback = "Usage: :fmt <json|xml>".to_string();
            }
        }
    }

    /// Format JSON body
    fn format_json(&mut self) {
        let body_start = self.find_body_start();
        if body_start.is_none() || body_start.unwrap() >= self.content.len() {
            self.action_feedback = "No body found to format".to_string();
            return;
        }

        let start = body_start.unwrap();
        let body: String = self.content[start..].join("\n");

        match serde_json::from_str::<serde_json::Value>(&body) {
            Ok(value) => {
                // Save state for undo
                self.save_old_state();

                let formatted = serde_json::to_string_pretty(&value).unwrap_or_default();
                let formatted_lines: Vec<String> = formatted.lines().map(|s| s.to_string()).collect();

                self.content.truncate(start);
                self.content.extend(formatted_lines);
                self.modified = true;

                // Commit revision for undo/redo
                self.commit_revision();

                self.action_feedback = "JSON formatted".to_string();
            }
            Err(_) => {
                self.action_feedback = "Invalid JSON".to_string();
            }
        }
    }

    /// Format XML body (basic indentation)
    fn format_xml(&mut self) {
        let body_start = self.find_body_start();
        if body_start.is_none() || body_start.unwrap() >= self.content.len() {
            self.action_feedback = "No body found to format".to_string();
            return;
        }

        let start = body_start.unwrap();
        let body: String = self.content[start..].join("\n");

        // Save state for undo
        self.save_old_state();

        // Basic XML formatting
        let formatted = self.format_xml_indent(&body);
        let formatted_lines: Vec<String> = formatted.lines().map(|s| s.to_string()).collect();

        self.content.truncate(start);
        self.content.extend(formatted_lines);
        self.modified = true;

        // Commit revision for undo/redo
        self.commit_revision();

        self.action_feedback = "XML formatted (basic)".to_string();
    }

    /// Basic XML formatting with indentation
    fn format_xml_indent(&self, xml: &str) -> String {
        let mut result = String::new();
        let mut indent: usize = 0;

        for line in xml.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            // Decrease indent for closing tags
            if trimmed.starts_with("</") {
                indent = indent.saturating_sub(1);
            }

            result.push_str("  ".repeat(indent).as_str());
            result.push_str(trimmed);
            result.push('\n');

            // Increase indent for opening tags (not self-closing)
            if trimmed.starts_with('<') && !trimmed.starts_with("</") && !trimmed.ends_with("/>") && !trimmed.starts_with("<?") {
                indent += 1;
            }
        }

        result.trim_end().to_string()
    }

    /// Encode selection or body (:enc <codec>)
    fn cmd_encode(&mut self, codec_name: &str, print_only: bool) {
        let codec = self.get_codec(codec_name);
        if codec.is_none() {
            self.action_feedback = "Available: ascii, utf-8, utf-16, base64, url, html, hex, rot13".to_string();
            return;
        }

        let codec = codec.unwrap();
        let text = self.get_selection_or_body();

        match codec.encode(&text) {
            Ok(encoded) => {
                if print_only {
                    self.action_feedback = format!("Encoded: {}", encoded);
                } else {
                    // Check if we have a selection
                    if self.visual_start.is_some() {
                        // Determine if cursor is at start or end of selection
                        let (start_row, start_col) = self.visual_start.unwrap();
                        let cursor_at_end = if start_row < self.cursor_row {
                            true
                        } else if start_row > self.cursor_row {
                            false
                        } else {
                            start_col < self.cursor_col
                        };

                        self.replace_text_with_selection(&encoded, cursor_at_end);
                    } else {
                        // No selection, replace body
                        self.replace_selection_or_body(&encoded);
                    }
                    self.action_feedback = format!("Encoded with {}", codec.name());
                }
            }
            Err(e) => {
                self.action_feedback = format!("Encoding failed: {}", e);
            }
        }
    }

    /// Decode selection or body (:dec <codec>)
    fn cmd_decode(&mut self, codec_name: &str, print_only: bool) {
        let codec = self.get_codec(codec_name);
        if codec.is_none() {
            self.action_feedback = "Available: ascii, utf-8, utf-16, base64, url, html, hex, rot13".to_string();
            return;
        }

        let codec = codec.unwrap();
        let text = self.get_selection_or_body();

        match codec.decode(&text) {
            Ok(decoded) => {
                if print_only {
                    self.action_feedback = format!("Decoded: {}", decoded);
                } else {
                    // Check if we have a selection
                    if self.visual_start.is_some() {
                        // Determine if cursor is at start or end of selection
                        let (start_row, start_col) = self.visual_start.unwrap();
                        let cursor_at_end = if start_row < self.cursor_row {
                            true
                        } else if start_row > self.cursor_row {
                            false
                        } else {
                            start_col < self.cursor_col
                        };

                        self.replace_text_with_selection(&decoded, cursor_at_end);
                    } else {
                        // No selection, replace body
                        self.replace_selection_or_body(&decoded);
                    }
                    self.action_feedback = format!("Decoded with {}", codec.name());
                }
            }
            Err(e) => {
                self.action_feedback = format!("Decoding failed: {}", e);
            }
        }
    }

    /// Get codec by name
    fn get_codec(&self, name: &str) -> Option<Box<dyn Codec>> {
        match name.to_lowercase().as_str() {
            "ascii" => Some(Box::new(AsciiCodec)),
            "utf-8" | "utf8" => Some(Box::new(Utf8Codec)),
            "utf-16" | "utf16" => Some(Box::new(Utf16Codec)),
            "base64" => Some(Box::new(Base64Codec)),
            "url" => Some(Box::new(UrlCodec)),
            "html" => Some(Box::new(HtmlCodec)),
            "hex" => Some(Box::new(HexCodec)),
            "rot13" => Some(Box::new(Rot13Codec)),
            _ => None,
        }
    }

    /// Get selection text or body content
    fn get_selection_or_body(&self) -> String {
        if let Some((start_row, start_col)) = self.visual_start {
            let (end_row, end_col) = (self.cursor_row, self.cursor_col);

            let mut result = String::new();
            if start_row == end_row {
                if let Some(line) = self.content.get(start_row) {
                    let (s, e) = if start_col <= end_col {
                        (start_col, end_col)
                    } else {
                        (end_col, start_col)
                    };
                    // Include the character at cursor position (+1)
                    let end = (e + 1).min(line.len());
                    if s < end {
                        result.push_str(&line[s..end]);
                    }
                }
            } else {
                let (first_row, last_row) = if start_row <= end_row { (start_row, end_row) } else { (end_row, start_row) };
                for row in first_row..=last_row {
                    if let Some(line) = self.content.get(row) {
                        if row == first_row {
                            let col = if start_row <= end_row { start_col } else { end_col };
                            if col <= line.len() {
                                result.push_str(&line[col..]);
                            }
                        } else if row == last_row {
                            let col = if start_row <= end_row { end_col } else { start_col };
                            // Include the character at cursor position (+1)
                            let end = (col + 1).min(line.len());
                            result.push_str(&line[..end]);
                        } else {
                            result.push_str(line);
                        }
                        if row < last_row {
                            result.push('\n');
                        }
                    }
                }
            }
            result
        } else {
            let body_start = self.find_body_start().unwrap_or(0);
            if body_start < self.content.len() {
                self.content[body_start..].join("\n")
            } else {
                String::new()
            }
        }
    }

    /// Replace selection or body with new text
    fn replace_selection_or_body(&mut self, new_text: &str) {
        // Save state for undo
        self.save_old_state();

        if let Some((start_row, start_col)) = self.visual_start {
            let (end_row, end_col) = (self.cursor_row, self.cursor_col);

            if start_row == end_row {
                if let Some(line) = self.content.get_mut(start_row) {
                    let (s, e) = if start_col <= end_col {
                        (start_col, end_col)
                    } else {
                        (end_col, start_col)
                    };
                    // Include the character at cursor position (+1)
                    let end = (e + 1).min(line.len());
                    if s < end {
                        *line = format!("{}{}{}", &line[..s], new_text, &line[end..]);
                    }
                }
            } else {
                let (first_row, last_row) = if start_row <= end_row { (start_row, end_row) } else { (end_row, start_row) };

                if first_row < self.content.len() {
                    if let Some(first_line) = self.content.get(first_row) {
                        let col = if start_row <= end_row { start_col } else { end_col };
                        let prefix = if col <= first_line.len() { &first_line[..col] } else { "" };

                        if let Some(last_line) = self.content.get(last_row.min(self.content.len() - 1)) {
                            let col = if start_row <= end_row { end_col } else { start_col };
                            // Include the character at cursor position (+1)
                            let end = (col + 1).min(last_line.len());
                            let suffix = &last_line[end..];

                            let new_line = format!("{}{}{}", prefix, new_text, suffix);
                            self.content[first_row] = new_line;

                            if last_row > first_row && last_row < self.content.len() {
                                self.content.drain(first_row + 1..=last_row.min(self.content.len() - 1));
                            }
                        }
                    }
                }
            }

            self.visual_start = None;
        } else {
            let body_start = self.find_body_start().unwrap_or(0);
            if body_start < self.content.len() {
                self.content.truncate(body_start);
                let new_lines: Vec<String> = new_text.lines().map(|s| s.to_string()).collect();
                self.content.extend(new_lines);
            }
        }

        self.modified = true;

        // Commit revision for undo/redo
        self.commit_revision();
    }

    /// Replace all search matches with text (:replace <string>)
    fn cmd_replace(&mut self, text: &str) {
        if text.is_empty() {
            self.action_feedback = "Usage: :replace <string>".to_string();
            return;
        }

        if self.current_match_index.is_none() || self.search_matches.is_empty() {
            self.action_feedback = "No active search match. Use :find or :findr first.".to_string();
            return;
        }

        let matches: Vec<_> = self.search_matches.clone();

        // Process replacements in reverse order so earlier positions stay valid
        let mut reverse_order = matches.clone();
        reverse_order.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));

        self.save_old_state();
        for (row, start_col, end_col) in &reverse_order {
            if let Some(line) = self.content.get_mut(*row) {
                *line = format!("{}{}{}", &line[..*start_col], text, &line[*end_col..]);
            }
        }

        // Recalculate final positions: for each row, accumulate delta left-to-right
        let text_len = text.len();
        let mut new_matches = Vec::new();
        let mut prev_row: Option<usize> = None;
        let mut cum_delta: isize = 0;

        for (row, start, end) in &matches {
            if Some(*row) != prev_row {
                prev_row = Some(*row);
                cum_delta = 0;
            }
            let new_start = (*start as isize + cum_delta) as usize;
            new_matches.push((*row, new_start, new_start + text_len));
            cum_delta += text_len as isize - (*end - *start) as isize;
        }

        self.search_matches = new_matches;
        self.current_match_index = Some(0);
        self.modified = true;
        self.commit_revision();

        let count = self.search_matches.len();
        self.action_feedback = format!("Replaced {} match{}.", count, if count == 1 { "" } else { "es" });
    }

    /// Find text (:find <pattern>)
    fn cmd_find(&mut self, pattern: &str) {
        if pattern.is_empty() {
            self.action_feedback = "Usage: :find <pattern>".to_string();
            return;
        }

        self.execute_search(pattern);
    }

    fn cmd_findr(&mut self, pattern: &str) {
        if pattern.is_empty() {
            self.action_feedback = "Usage: :findr <regex>".to_string();
            return;
        }

        self.execute_search_regex(pattern);
    }

    /// Load file content at cursor (:load <file_path>)
    fn cmd_load(&mut self, file_path: &str) {
        if file_path.is_empty() {
            self.action_feedback = "Usage: :load <file_path>".to_string();
            return;
        }

        match std::fs::read_to_string(file_path) {
            Ok(content) => {
                // Save state for undo
                self.save_old_state();

                if self.cursor_row < self.content.len() {
                    let lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
                    if lines.len() == 1 {
                        if let Some(line) = self.content.get_mut(self.cursor_row) {
                            if self.cursor_col <= line.len() {
                                line.insert_str(self.cursor_col, &content);
                            }
                        }
                    } else {
                        if let Some(first_line) = self.content.get(self.cursor_row) {
                            let (prefix, suffix) = if self.cursor_col <= first_line.len() {
                                first_line.split_at(self.cursor_col)
                            } else {
                                (first_line.as_str(), "")
                            };

                            let mut new_lines = vec![format!("{}{}", prefix, lines.first().unwrap_or(&String::new()))];
                            new_lines.extend(lines.iter().skip(1).cloned());
                            new_lines.push(suffix.to_string());

                            self.content.splice(self.cursor_row..=self.cursor_row, new_lines);
                        }
                    }
                } else {
                    let lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
                    self.content.extend(lines);
                }

                self.modified = true;

                // Commit revision for undo/redo
                self.commit_revision();

                self.action_feedback = format!("Loaded from {}", file_path);
            }
            Err(e) => {
                self.action_feedback = format!("Failed to load: {}", e);
            }
        }
    }

    /// Save selection to file (:save <file_path>)
    fn cmd_save(&mut self, file_path: &str) {
        if file_path.is_empty() {
            self.action_feedback = "Usage: :save <file_path>".to_string();
            return;
        }

        let text = self.get_selection_or_body();

        match std::fs::write(file_path, &text) {
            Ok(_) => {
                self.action_feedback = format!("Saved to {}", file_path);
            }
            Err(e) => {
                self.action_feedback = format!("Failed to save: {}", e);
            }
        }
    }

    /// Generate curl command (:curl <file_path>)
    fn cmd_curl(&mut self, file_path: &str) {
        if file_path.is_empty() {
            self.action_feedback = "Usage: :curl <file_path>".to_string();
            return;
        }

        let curl_cmd = self.generate_curl_command();

        match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file_path)
        {
            Ok(mut file) => {
                use std::io::Write;

                match writeln!(file, "{}", curl_cmd) {
                    Ok(_) => {
                        self.action_feedback = format!("Curl appended to {}", file_path);
                    }
                    Err(e) => {
                        self.action_feedback = format!("Failed to write: {}", e);
                    }
                }
            }
            Err(e) => {
                self.action_feedback = format!("Failed to open file: {}", e);
            }
        }
    }

    /// Generate curl command from current HTTP request
    fn generate_curl_command(&self) -> String {
        if self.content.is_empty() {
            return String::from("# Empty request");
        }

        let first_line = &self.content[0];
        let parts: Vec<&str> = first_line.splitn(3, ' ').collect();

        let method = if parts.len() >= 1 { parts[0] } else { "GET" };
        let path = if parts.len() >= 2 { parts[1] } else { "/" };

        let mut headers = Vec::new();
        let mut host = String::new();
        let mut has_accept_encoding = false;
        let mut body_start = 0;

        for (i, line) in self.content.iter().enumerate() {
            if i == 0 {
                continue;
            }

            if line.is_empty() {
                body_start = i + 1;
                break;
            }

            if let Some((key, value)) = line.split_once(':') {
                let key = key.trim();
                let value = value.trim();

                if key.to_lowercase() == "host" {
                    host = value.to_string();
                } else if key.to_lowercase() == "content-length" {
                    // skip, curl handles this
                } else if key.to_lowercase() == "accept-encoding" {
                    has_accept_encoding = true;
                } else {
                    headers.push((key, value));
                }
            }
        }

        let url = if !host.is_empty() {
            format!("http://{}", host)
        } else {
            "http://localhost".to_string()
        };
        let full_url = format!("{}{}", url, path);

        let mut cmd = format!("curl -X {} {}", method.to_uppercase(), full_url);

        if has_accept_encoding {
            cmd.push_str(" --compressed");
        }

        for (key, value) in &headers {
            cmd.push_str(&format!(" -H '{}: {}'", key, value));
        }

        if body_start < self.content.len() {
            let body: String = self.content[body_start..].join("\n");
            if !body.is_empty() {
                let escaped_body = body.replace('\'', "'\\''");
                cmd.push_str(&format!(" -d '{}'", escaped_body));
            }
        }

        cmd
    }

    /// Save the parsed syntax tree S-expression to a file
    fn cmd_save_syntax_tree(&mut self, file_path: &str) {
        let path = if file_path.is_empty() { "syntax_tree.txt" } else { file_path };

        let source = self.content.join("\r\n");
        let sexp = match self.http_syntax.as_ref().and_then(|s| s.tree_sexp(&source)) {
            Some(s) => s,
            None => {
                self.action_feedback = "No syntax tree available.".to_string();
                return;
            }
            };

        match std::fs::write(path, &sexp) {
            Ok(_) => {
                self.action_feedback = format!("Syntax tree saved to {}", path);
            }
            Err(e) => {
                self.action_feedback = format!("Failed to save: {}", e);
            }
        }
    }

    /// Find the start of body content
    fn find_body_start(&self) -> Option<usize> {
        for (i, line) in self.content.iter().enumerate() {
            if line.is_empty() && i > 0 {
                return Some(i + 1);
            }
        }
        None
    }
}
