use crossterm::event::KeyCode;
use crate::features::vim_editor::mode::VimMode;
use crate::features::codec::{Codec, AsciiCodec, Base64Codec, HexCodec, HtmlCodec, Rot13Codec, UrlCodec, Utf16Codec, Utf8Codec};
use crate::shared::infrastructure::line_input::LineEditMode;
use super::line_utils::{line_content, lines_content};
use super::VimEditor;

impl VimEditor {
    pub(super) fn handle_command_mode(&mut self, key: KeyCode, ctrl_pressed: bool, shift_pressed: bool) {
        let handled = self.line_input.handle_key(key, ctrl_pressed, shift_pressed);

        if !handled {
            return;
        }

        if key == KeyCode::Esc {
            self.mode = VimMode::Normal;
            self.line_input.deactivate();
            return;
        }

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

    fn execute_search(&mut self, query: &str) {
        self.search_matches.clear();
        self.current_match_index = None;

        if query.is_empty() {
            self.action_feedback = String::new();
            return;
        }

        let lower_query = query.to_lowercase();
        for row in 0..self.content.len_lines() {
            let line = self.content.line(row).to_string();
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
                for row in 0..self.content.len_lines() {
                    let line = self.content.line(row).to_string();
                    for mat in re.find_iter(&line) {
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

        if self.content.len_lines() == 0 {
            self.action_feedback = "No content to modify".to_string();
            return;
        }

        let first_line = self.content.line(0).to_string();
        let parts: Vec<&str> = first_line.splitn(3, ' ').collect();

        if parts.len() < 2 {
            self.action_feedback = "Invalid HTTP request line".to_string();
            return;
        }

        // Save state for undo
        self.save_old_state();

                let new_line = format!("{} {}", method.to_uppercase(), &first_line[parts[0].len()..]);
        let end = self.content.line_to_char(1);
        let needs_newline = self.content.len_lines() > 1;
        let text = if needs_newline { format!("{}\n", new_line) } else { new_line };
        self.content.remove(0..end);
        self.content.insert(0, &text);
        self.modified = true;

        // Commit revision for undo/redo
        self.commit_revision();

        self.action_feedback = format!("Method changed to {}", method.to_uppercase());
    }

    /// Format body content (:fmt json/xml/html)
    pub(super) fn cmd_format(&mut self, format_type: &str) {
        let format_type = format_type.to_lowercase();

        match format_type.as_str() {
            "enable" => {
                self.fmt_enabled = true;
                self.action_feedback = "Auto-format enabled for Replay responses".to_string();
            }
            "disable" => {
                self.fmt_enabled = false;
                self.action_feedback = "Auto-format disabled".to_string();
            }
            "json" => self.format_json(),
            "xml" => self.format_xml(),
            "html" => self.format_html(),
            "" => match self.detect_format_type() {
                Some("json") => {
                    self.action_feedback = "Detected Content-Type: json".to_string();
                    self.format_json();
                }
                Some("xml") => {
                    self.action_feedback = "Detected Content-Type: xml".to_string();
                    self.format_xml();
                }
                Some("html") => {
                    self.action_feedback = "Detected Content-Type: html".to_string();
                    self.format_html();
                }
                _ => {
                    self.action_feedback =
                        "Could not detect format. Use :fmt <json|xml|html|enable|disable>".to_string();
                }
            },
            _ => {
                self.action_feedback =
                    "Usage: :fmt <json|xml|html|enable|disable>".to_string();
            }
        }
    }

    /// Detect format type from Content-Type header in the editor content
    fn detect_format_type(&self) -> Option<&'static str> {
        for i in 0..self.content.len_lines() {
            let line = line_content(&self.content, i);
            if line.is_empty() {
                break;
            }
            let lower = line.to_lowercase();
            if lower.starts_with("content-type:") {
                let value = line["content-type:".len()..].trim();
                let mime = value.split(';').next()?.trim().to_lowercase();
                return match mime.as_str() {
                    "application/json" => Some("json"),
                    "text/html" | "application/xhtml+xml" => Some("html"),
                    "application/xml" | "text/xml" => Some("xml"),
                    _ => None,
                };
            }
        }
        None
    }

    /// Format JSON body
    fn format_json(&mut self) {
        let body_start = self.find_body_start();
        if body_start.is_none() || body_start.unwrap() >= self.content.len_lines() {
            self.action_feedback = "No body found to format".to_string();
            return;
        }

        let start = body_start.unwrap();
        let body: String = lines_content(&self.content, start..self.content.len_lines());

        match serde_json::from_str::<serde_json::Value>(&body) {
            Ok(value) => {
                self.save_old_state();

                let formatted = serde_json::to_string_pretty(&value).unwrap_or_default();
                let formatted_lines: Vec<String> = formatted.lines().map(|s| s.to_string()).collect();

                let start_char = self.content.line_to_char(start);
                self.content.remove(start_char..);
                let new_text = formatted_lines.join("\n");
                if !new_text.is_empty() {
                    self.content.insert(start_char, &new_text);
                }
                self.modified = true;

                self.commit_revision();

                self.action_feedback = "JSON formatted".to_string();
            }
            Err(_) => {
                self.action_feedback = "Invalid JSON".to_string();
            }
        }
    }

    /// Format XML/HTML body using quick-xml
    fn format_markup(&self, input: &str, is_html: bool) -> Result<String, String> {
        use quick_xml::events::Event;
        use quick_xml::Reader;
        use quick_xml::Writer;

        const VOID_TAGS: &[&[u8]] = &[
            b"area", b"base", b"br", b"col", b"embed", b"hr", b"img", b"input",
            b"link", b"meta", b"param", b"source", b"track", b"wbr",
        ];

        // For HTML, self-close void elements so they produce Empty events
        let normalized = if is_html {
            Self::normalize_html_voids(input)
        } else {
            input.to_string()
        };

        let mut reader = Reader::from_str(&normalized);
        reader.config_mut().check_end_names = false;

        let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
        let mut prev_was_void = false;
        let mut buf = Vec::new();

        loop {
            let event = reader.read_event_into(&mut buf);
            match event {
                Ok(Event::Start(ref e)) => {
                    prev_was_void = false;
                    writer
                        .write_event(Event::Start(e.clone()))
                        .map_err(|e| format!("Write error: {}", e))?;
                }
                Ok(Event::End(ref e)) => {
                    prev_was_void = false;
                    writer
                        .write_event(Event::End(e.clone()))
                        .map_err(|e| format!("Write error: {}", e))?;
                }
                Ok(Event::Empty(ref e)) => {
                    writer
                        .write_event(Event::Empty(e.clone()))
                        .map_err(|e| format!("Write error: {}", e))?;
                    prev_was_void = is_html
                        && VOID_TAGS.iter().any(|&v| v.eq_ignore_ascii_case(e.name().as_ref()));
                }
                Ok(Event::Text(ref e)) => {
                    let text = String::from_utf8_lossy(e.as_ref()).to_string();
                    let text = if prev_was_void {
                        prev_was_void = false;
                        let trimmed = text.trim_start();
                        if trimmed.is_empty() {
                            None
                        } else if trimmed.starts_with('\n') {
                            Some(trimmed.to_string())
                        } else {
                            Some(format!("\n{}", trimmed))
                        }
                    } else if text.trim().is_empty() {
                        None
                    } else {
                        Some(text)
                    };
                    if let Some(ref text) = text {
                        writer
                            .write_event(Event::Text(quick_xml::events::BytesText::new(text.as_str())))
                            .map_err(|e| format!("Write error: {}", e))?;
                    }
                }
                Ok(Event::Comment(ref e)) => {
                    prev_was_void = false;
                    writer
                        .write_event(Event::Comment(e.clone()))
                        .map_err(|e| format!("Write error: {}", e))?;
                }
                Ok(Event::CData(ref e)) => {
                    prev_was_void = false;
                    writer
                        .write_event(Event::CData(e.clone()))
                        .map_err(|e| format!("Write error: {}", e))?;
                }
                Ok(Event::Decl(ref e)) => {
                    prev_was_void = false;
                    writer
                        .write_event(Event::Decl(e.clone()))
                        .map_err(|e| format!("Write error: {}", e))?;
                }
                Ok(Event::PI(ref e)) => {
                    prev_was_void = false;
                    writer
                        .write_event(Event::PI(e.clone()))
                        .map_err(|e| format!("Write error: {}", e))?;
                }
                Ok(Event::DocType(ref e)) => {
                    prev_was_void = false;
                    writer
                        .write_event(Event::DocType(e.clone()))
                        .map_err(|e| format!("Write error: {}", e))?;
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(format!("Parse error: {}", e)),
            }
            buf.clear();
        }

        let result = writer.into_inner();
        let output = String::from_utf8(result)
            .map_err(|e| format!("UTF-8 error: {}", e))?;

        Ok(output.trim_end().to_string())
    }

    /// Convert HTML void elements to self-closing form (e.g. `<br>` → `<br/>`)
    fn normalize_html_voids(html: &str) -> String {
        const VOID_TAGS: &[&[u8]] = &[
            b"area", b"base", b"br", b"col", b"embed", b"hr", b"img", b"input",
            b"link", b"meta", b"param", b"source", b"track", b"wbr",
        ];

        let bytes = html.as_bytes();
        let mut result = Vec::with_capacity(bytes.len());
        let mut i = 0;

        while i < bytes.len() {
            if bytes[i] == b'<' {
                // Peek ahead for tag name
                let tag_start = i + 1;
                let mut tag_end = tag_start;
                while tag_end < bytes.len() && !bytes[tag_end].is_ascii_whitespace() && bytes[tag_end] != b'>' && bytes[tag_end] != b'/' {
                    tag_end += 1;
                }
                let tag_name = &bytes[tag_start..tag_end];
                let is_void = tag_end > tag_start && VOID_TAGS.iter().any(|&v| {
                    v.len() == tag_name.len() && v.eq_ignore_ascii_case(tag_name)
                });

                if is_void {
                    // Find the end of this tag: look for `>`
                    let mut close = tag_end;
                    while close < bytes.len() && bytes[close] != b'>' {
                        close += 1;
                    }
                    if close < bytes.len() {
                        // Write < + tag name
                        result.extend_from_slice(&bytes[i..tag_end]);
                        // Copy attributes but strip trailing / and whitespace
                        let mut attr_end = close;
                        while attr_end > tag_end && (bytes[attr_end - 1] == b'/' || bytes[attr_end - 1].is_ascii_whitespace()) {
                            attr_end -= 1;
                        }
                        if attr_end > tag_end {
                            result.extend_from_slice(&bytes[tag_end..attr_end]);
                        }
                        result.push(b'/');
                        result.push(b'>');
                        i = close + 1;
                        continue;
                    }
                }
            }
            result.push(bytes[i]);
            i += 1;
        }

        String::from_utf8(result).unwrap_or_else(|_| html.to_string())
    }

    /// Format XML body using quick-xml
    fn format_xml(&mut self) {
        let body_start = self.find_body_start();
        if body_start.is_none() || body_start.unwrap() >= self.content.len_lines() {
            self.action_feedback = "No body found to format".to_string();
            return;
        }

        let start = body_start.unwrap();
        let body: String = lines_content(&self.content, start..self.content.len_lines());

        match self.format_markup(&body, false) {
            Ok(formatted) => {
                self.save_old_state();
                let start_char = self.content.line_to_char(start);
                self.content.remove(start_char..);
                self.content.insert(start_char, &formatted);
                self.modified = true;
                self.commit_revision();
                self.action_feedback = "XML formatted".to_string();
            }
            Err(e) => {
                self.action_feedback = format!("XML format error: {}", e);
            }
        }
    }

    /// Format HTML body using quick-xml (HTML mode)
    fn format_html(&mut self) {
        let body_start = self.find_body_start();
        if body_start.is_none() || body_start.unwrap() >= self.content.len_lines() {
            self.action_feedback = "No body found to format".to_string();
            return;
        }

        let start = body_start.unwrap();
        let body: String = lines_content(&self.content, start..self.content.len_lines());

        match self.format_markup(&body, true) {
            Ok(formatted) => {
                self.save_old_state();
                let start_char = self.content.line_to_char(start);
                self.content.remove(start_char..);
                self.content.insert(start_char, &formatted);
                self.modified = true;
                self.commit_revision();
                self.action_feedback = "HTML formatted".to_string();
            }
            Err(e) => {
                self.action_feedback = format!("HTML format error: {}", e);
            }
        }
    }

    /// Encode selection or body (:enc <codec1>,<codec2>,... / :enc base64,,;)
    fn cmd_encode(&mut self, codec_args: &str, print_only: bool) {
        let spec = codec_args.split(';').next().unwrap_or("");
        let raw_names: Vec<&str> = spec.split(',').map(|s| s.trim()).collect();
        let names = resolve_codec_names(&raw_names);

        let mut codecs: Vec<Box<dyn Codec>> = Vec::new();
        for name in &names {
            if let Some(c) = self.get_codec(name) {
                codecs.push(c);
            } else {
                self.action_feedback = "Available: ascii, utf-8, utf-16, base64, url, html, hex, rot13".to_string();
                return;
            }
        }

        let mut text = self.get_selection_or_body();
        let names_joined = names.join(", ");

        for codec in &codecs {
            match codec.encode(&text) {
                Ok(result) => text = result,
                Err(e) => {
                    self.action_feedback = format!("Encoding failed at {}: {}", codec.name(), e);
                    return;
                }
            }
        }

        if print_only {
            self.action_feedback = format!("Encoded: {}", text);
        } else {
            if self.visual_start.is_some() {
                let (start_row, start_col) = self.visual_start.unwrap();
                let cursor_at_end = if start_row < self.cursor_row {
                    true
                } else if start_row > self.cursor_row {
                    false
                } else {
                    start_col < self.cursor_col
                };
                self.replace_text_with_selection(&text, cursor_at_end);
            } else {
                self.replace_selection_or_body(&text);
            }
            self.action_feedback = format!("Encoded with {}", names_joined);
        }
    }

    /// Decode selection or body (:dec <codec1>,<codec2>,...)
    fn cmd_decode(&mut self, codec_args: &str, print_only: bool) {
        let spec = codec_args.split(';').next().unwrap_or("");
        let raw_names: Vec<&str> = spec.split(',').map(|s| s.trim()).collect();
        let names = resolve_codec_names(&raw_names);

        let mut codecs: Vec<Box<dyn Codec>> = Vec::new();
        for name in &names {
            if let Some(c) = self.get_codec(name) {
                codecs.push(c);
            } else {
                self.action_feedback = "Available: ascii, utf-8, utf-16, base64, url, html, hex, rot13".to_string();
                return;
            }
        }

        let mut text = self.get_selection_or_body();
        let names_joined = names.join(", ");

        for codec in &codecs {
            match codec.decode(&text) {
                Ok(result) => text = result,
                Err(e) => {
                    self.action_feedback = format!("Decoding failed at {}: {}", codec.name(), e);
                    return;
                }
            }
        }

        if print_only {
            self.action_feedback = format!("Decoded: {}", text);
        } else {
            if self.visual_start.is_some() {
                let (start_row, start_col) = self.visual_start.unwrap();
                let cursor_at_end = if start_row < self.cursor_row {
                    true
                } else if start_row > self.cursor_row {
                    false
                } else {
                    start_col < self.cursor_col
                };
                self.replace_text_with_selection(&text, cursor_at_end);
            } else {
                self.replace_selection_or_body(&text);
            }
            self.action_feedback = format!("Decoded with {}", names_joined);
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
                if start_row < self.content.len_lines() {
                    let line = self.content.line(start_row).to_string();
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
                    if row < self.content.len_lines() {
                        let line = self.content.line(row).to_string();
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
                            result.push_str(&line);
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
            if body_start < self.content.len_lines() {
                lines_content(&self.content, body_start..self.content.len_lines())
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
                let line = self.content.line(start_row).to_string();
                let (s, e) = if start_col <= end_col {
                    (start_col, end_col)
                } else {
                    (end_col, start_col)
                };
                // Include the character at cursor position (+1)
                let end = (e + 1).min(line.len());
                if s < end {
                    let new_line = format!("{}{}{}", &line[..s], new_text, &line[end..]);
                    let char_start = self.content.line_to_char(start_row);
                    let char_end = self.content.line_to_char(start_row + 1);
                    let needs_newline = start_row + 1 < self.content.len_lines();
                    let replacement = if needs_newline { format!("{}\n", new_line) } else { new_line };
                    self.content.remove(char_start..char_end);
                    self.content.insert(char_start, &replacement);
                }
            } else {
                let (first_row, last_row) = if start_row <= end_row { (start_row, end_row) } else { (end_row, start_row) };

                if first_row < self.content.len_lines() {
                    let first_line = self.content.line(first_row).to_string();
                    let col = if start_row <= end_row { start_col } else { end_col };
                    let prefix = if col <= first_line.len() { &first_line[..col] } else { "" };

                    let last_idx = last_row.min(self.content.len_lines() - 1);
                    let last_line = self.content.line(last_idx).to_string();
                    let col = if start_row <= end_row { end_col } else { start_col };
                    // Include the character at cursor position (+1)
                    let end = (col + 1).min(last_line.len());
                    let suffix = &last_line[end..];

                    let new_line = format!("{}{}{}", prefix, new_text, suffix);
                    let char_start = self.content.line_to_char(first_row);
                    let char_end = self.content.line_to_char(last_idx + 1);
                    let needs_newline = last_idx + 1 < self.content.len_lines();
                    let replacement = if needs_newline { format!("{}\n", new_line) } else { new_line };
                    self.content.remove(char_start..char_end);
                    self.content.insert(char_start, &replacement);
                }
            }

            self.visual_start = None;
        } else {
            let body_start = self.find_body_start().unwrap_or(0);
            if body_start < self.content.len_lines() {
                let start_char = self.content.line_to_char(body_start);
                self.content.remove(start_char..);
                let new_lines: Vec<String> = new_text.lines().map(|s| s.to_string()).collect();
                let new_text_joined = new_lines.join("\n");
                if !new_text_joined.is_empty() {
                    self.content.insert(start_char, &new_text_joined);
                }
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
            let r = *row;
            let sc = *start_col;
            let ec = *end_col;
            let line = self.content.line(r).to_string();
            let new_line = format!("{}{}{}", &line[..sc], text, &line[ec..]);
            let char_start = self.content.line_to_char(r);
            let char_end = self.content.line_to_char(r + 1);
            let needs_newline = r + 1 < self.content.len_lines();
            let replacement = if needs_newline { format!("{}\n", new_line) } else { new_line };
            self.content.remove(char_start..char_end);
            self.content.insert(char_start, &replacement);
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

                if self.cursor_row < self.content.len_lines() {
                    let lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
                    if lines.len() == 1 {
                        let line = self.content.line(self.cursor_row).to_string();
                        if self.cursor_col <= line.len() {
                            let mut new_line = line;
                            new_line.insert_str(self.cursor_col, &content);
                            let char_start = self.content.line_to_char(self.cursor_row);
                            let char_end = self.content.line_to_char(self.cursor_row + 1);
                            let needs_newline = self.cursor_row + 1 < self.content.len_lines();
                            let replacement = if needs_newline { format!("{}\n", new_line) } else { new_line };
                            self.content.remove(char_start..char_end);
                            self.content.insert(char_start, &replacement);
                        }
                    } else {
                        if self.cursor_row < self.content.len_lines() {
                            let (prefix_owned, suffix_owned) = {
                                let first_line = self.content.line(self.cursor_row);
                                if self.cursor_col <= first_line.len_bytes() {
                                    let p = first_line.slice(..self.cursor_col);
                                    let s = first_line.slice(self.cursor_col..);
                                    (p.to_string(), s.to_string())
                                } else {
                                    (first_line.to_string(), String::new())
                                }
                            };

                            let mut new_lines = vec![format!("{}{}", prefix_owned, lines.first().unwrap_or(&String::new()))];
                            new_lines.extend(lines.iter().skip(1).cloned());
                            let mut suffix = suffix_owned;
                            if suffix.ends_with('\n') {
                                suffix.pop();
                            }
                            new_lines.push(suffix);

                            let char_start = self.content.line_to_char(self.cursor_row);
                            let char_end = self.content.line_to_char(self.cursor_row + 1);
                            let needs_newline = self.cursor_row + 1 < self.content.len_lines();
                            let replacement = if needs_newline {
                                format!("{}\n", new_lines.join("\n"))
                            } else {
                                new_lines.join("\n")
                            };
                            self.content.remove(char_start..char_end);
                            self.content.insert(char_start, &replacement);
                        }
                    }
                } else {
                    let lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
                    let new_text = lines.join("\n");
                    let char_end = self.content.len_chars();
                    if char_end > 0 {
                        self.content.insert(char_end, &format!("\n{}", new_text));
                    } else {
                        self.content.insert(0, &new_text);
                    }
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
        if self.content.len_lines() == 0 {
            return String::from("# Empty request");
        }

        let first_line = self.content.line(0).to_string();
        let parts: Vec<&str> = first_line.splitn(3, ' ').collect();

        let method = if parts.len() >= 1 { parts[0] } else { "GET" };
        let path = if parts.len() >= 2 { parts[1] } else { "/" };

        let mut headers = Vec::new();
        let mut host = String::new();
        let mut has_accept_encoding = false;
        let mut body_start = 0;

        for i in 0..self.content.len_lines() {
            let line = line_content(&self.content, i);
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
                    headers.push((key.to_string(), value.to_string()));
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

        if body_start < self.content.len_lines() {
            let body: String = lines_content(&self.content, body_start..self.content.len_lines());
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

        let source = self.content.to_string();
        let sexp = match self.http_syntax.as_ref().and_then(|s| s.tree_sexp(&source)) {
            Some(s) => s,
            None => {
                self.action_feedback = "No syntax tree available.".to_string();
                return;
            }
        };

        match std::fs::write(&path, &sexp) {
            Ok(_) => self.action_feedback = format!("Syntax tree saved to {}", path),
            Err(e) => self.action_feedback = format!("Failed to save: {}", e),
        }
    }

    /// Find the start of body content (first line after empty header separator)
    fn find_body_start(&self) -> Option<usize> {
        for i in 0..self.content.len_lines() {
            let line = line_content(&self.content, i);
            if line.is_empty() && i > 0 {
                return Some(i + 1);
            }
        }
        None
    }
}

/// Fill empty positions in a codec name list by inheriting the last non-empty name.
/// e.g. `["base64", "", "", ""]` → `["base64", "base64", "base64", "base64"]`
fn resolve_codec_names(raw: &[&str]) -> Vec<String> {
    let mut result = Vec::with_capacity(raw.len());
    let mut last = String::new();
    for name in raw {
        if name.is_empty() {
            if last.is_empty() {
                result.push(String::new());
            } else {
                result.push(last.clone());
            }
        } else {
            last = name.to_string();
            result.push(last.clone());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::vim_editor::VimEditor;

    #[test]
    fn test_resolve_codec_names_empty_inherits_previous() {
        let result = resolve_codec_names(&["base64", "", "", ""]);
        assert_eq!(result, vec!["base64", "base64", "base64", "base64"]);
    }

    #[test]
    fn test_resolve_codec_names_no_empty() {
        let result = resolve_codec_names(&["rot13", "base64", "hex"]);
        assert_eq!(result, vec!["rot13", "base64", "hex"]);
    }

    #[test]
    fn test_resolve_codec_names_mixed() {
        let result = resolve_codec_names(&["rot13", "", "base64", ""]);
        assert_eq!(result, vec!["rot13", "rot13", "base64", "base64"]);
    }

    #[test]
    fn test_resolve_codec_names_first_empty() {
        let result = resolve_codec_names(&["", "base64"]);
        assert_eq!(result, vec!["", "base64"]);
    }

    #[test]
    fn test_resolve_codec_names_empty_only() {
        let result = resolve_codec_names(&["", ""]);
        assert_eq!(result, vec!["", ""]);
    }

    #[test]
    fn test_cmd_format_enable_disable() {
        let mut editor = VimEditor::new();
        assert!(!editor.fmt_enabled, "fmt_enabled should default to false");

        editor.cmd_format("enable");
        assert!(editor.fmt_enabled, "fmt_enabled should be true after :fmt enable");

        editor.cmd_format("disable");
        assert!(!editor.fmt_enabled, "fmt_enabled should be false after :fmt disable");
}

    #[test]
    fn test_detect_format_type_html() {
        let mut editor = VimEditor::new();
        let content = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<html></html>";
        editor.load_content(content);
        assert_eq!(editor.detect_format_type(), Some("html"));
    }

    #[test]
    fn test_detect_format_type_xml() {
        let mut editor = VimEditor::new();
        let content = "HTTP/1.1 200 OK\r\ncontent-type: application/xml\r\n\r\n<root></root>";
        editor.load_content(content);
        assert_eq!(editor.detect_format_type(), Some("xml"));
    }

    #[test]
    fn test_detect_format_type_no_content_type() {
        let mut editor = VimEditor::new();
        let content = "GET / HTTP/1.1\r\nHost: example.com\r\n\r\nplain text";
        editor.load_content(content);
        assert_eq!(editor.detect_format_type(), None);
    }

    #[test]
    fn test_cmd_format_auto_detect_json() {
        let mut editor = VimEditor::new();
        let content = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"key\":\"value\"}";
        editor.load_content(content);
        editor.cmd_format("");
        assert!(
            editor.action_feedback.to_lowercase().contains("json"),
            "auto-detect should recognize json, got: {}",
            editor.action_feedback
        );
        let body = editor.get_content();
        assert!(body.contains("\"key\""), "formatted json should contain key");
    }

    #[test]
    fn test_cmd_format_invalid() {
        let mut editor = VimEditor::new();
        editor.cmd_format("bogus");
        assert!(editor.action_feedback.contains("Usage"), "invalid format should show usage");
    }

    #[test]
    fn test_cmd_format_auto_detect_unknown() {
        let mut editor = VimEditor::new();
        let content = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nhello world";
        editor.load_content(content);
        editor.cmd_format("");
        assert!(
            editor.action_feedback.contains("Could not detect"),
            "unknown content-type should show error, got: {}",
            editor.action_feedback
        );
    }

    #[test]
    fn test_format_json_indentation() {
        let http_req = "GET /api/test HTTP/1.1\r\nHost: example.com\r\n\r\n{\"key\":\"value\",\"nested\":{\"inner\":123}}";
        let mut editor = VimEditor::new();
        editor.load_content(http_req);

        editor.format_json();

        let content = editor.get_content();
        let lines: Vec<&str> = content.split("\r\n").collect();

        let body_start = lines.iter().position(|l| l.is_empty()).map(|i| i + 1).unwrap();
        let body_lines: Vec<&str> = lines[body_start..].to_vec();

        assert!(body_lines[0] == "{", "First body line should be '{{', got {:?}", body_lines[0]);
        assert!(body_lines[1] == "  \"key\": \"value\",", "Line 1 should be indented with 2 spaces, got {:?}", body_lines[1]);
        assert!(body_lines[2] == "  \"nested\": {", "Line 2 should be indented with 2 spaces, got {:?}", body_lines[2]);
        assert!(body_lines[3] == "    \"inner\": 123", "Line 3 should be indented with 4 spaces, got {:?}", body_lines[3]);
        assert!(body_lines[4] == "  }", "Line 4 should be indented with 2 spaces, got {:?}", body_lines[4]);
        assert!(body_lines[5] == "}", "Last body line should be '}}', got {:?}", body_lines[5]);
    }

    #[test]
    fn test_format_xml_basic() {
        let editor = VimEditor::new();
        let xml = "<root><child>text</child></root>";
        let formatted = editor.format_markup(xml, false).unwrap();
        let lines: Vec<&str> = formatted.lines().collect();

        eprintln!("lines: {:#?}", lines);

        assert_eq!(lines[0], "<root>");
        assert_eq!(lines[1], "  <child>text</child>", "<child> should be indented 1 level");
        assert_eq!(lines[2], "</root>");
    }

    #[test]
    fn test_format_xml_nested() {
        let editor = VimEditor::new();
        let xml = "<root><parent><child>text</child></parent></root>";
        let formatted = editor.format_markup(xml, false).unwrap();
        let lines: Vec<&str> = formatted.lines().collect();

        eprintln!("lines: {:#?}", lines);

        assert_eq!(lines[0], "<root>");
        assert_eq!(lines[1], "  <parent>");
        assert_eq!(lines[2], "    <child>text</child>");
        assert_eq!(lines[3], "  </parent>");
        assert_eq!(lines[4], "</root>");
    }

    #[test]
    fn test_format_xml_self_closing() {
        let editor = VimEditor::new();
        let xml = "<root><item/><item/></root>";
        let formatted = editor.format_markup(xml, false).unwrap();
        let lines: Vec<&str> = formatted.lines().collect();

        eprintln!("lines: {:#?}", lines);

        assert_eq!(lines[0], "<root>");
        assert_eq!(lines[1], "  <item/>");
        assert_eq!(lines[2], "  <item/>");
        assert_eq!(lines[3], "</root>");
    }

    #[test]
    fn test_format_xml_comment_and_doctype() {
        let editor = VimEditor::new();
        let xml = "<root><item><!-- comment --><value/></item></root>";
        let formatted = editor.format_markup(xml, false).unwrap();
        let lines: Vec<&str> = formatted.lines().collect();

        eprintln!("lines: {:#?}", lines);

        assert_eq!(lines[0], "<root>");
        assert_eq!(lines[1], "  <item>");
        assert_eq!(lines[2], "    <!-- comment -->");
        assert_eq!(lines[3], "    <value/>");
        assert_eq!(lines[4], "  </item>");
        assert_eq!(lines[5], "</root>");
    }

    #[test]
    fn test_format_html_basic() {
        let editor = VimEditor::new();
        let html = "<html><body><p>Hello</p><br></body></html>";
        let formatted = editor.format_markup(html, true).unwrap();
        let lines: Vec<&str> = formatted.lines().collect();

        eprintln!("lines: {:#?}", lines);

        assert_eq!(lines[0], "<html>");
        assert_eq!(lines[1], "  <body>");
        assert_eq!(lines[2], "    <p>Hello</p>");
        assert_eq!(lines[3], "    <br/>");
        assert_eq!(lines[4], "  </body>");
        assert_eq!(lines[5], "</html>");
    }

    #[test]
    fn test_format_html_br_break_line() {
        let editor = VimEditor::new();
        let html = "hello<br />world";
        let formatted = editor.format_markup(html, true).unwrap();
        let lines: Vec<&str> = formatted.lines().collect();
        eprintln!("input: 'hello<br />world' -> lines: {:#?}", lines);
        assert_eq!(lines.len(), 2, "should be 2 lines, got: {:?}", lines);
        assert_eq!(lines[0], "hello<br/>");
        assert_eq!(lines[1], "world");
    }

    #[test]
    fn test_format_html_multiple_br() {
        let editor = VimEditor::new();
        let html = "hello<br />world<br />foo";
        let formatted = editor.format_markup(html, true).unwrap();
        let lines: Vec<&str> = formatted.lines().collect();
        eprintln!("input: 'hello<br />world<br />foo' -> lines: {:#?}", lines);
        assert_eq!(lines.len(), 3, "should be 3 lines, got: {:?}", lines);
        assert_eq!(lines[0], "hello<br/>");
        assert_eq!(lines[1], "world<br/>");
        assert_eq!(lines[2], "foo");
    }

    #[test]
    fn test_format_html_br_in_div() {
        let editor = VimEditor::new();
        let html = "<div>hello<br />world</div>";
        let formatted = editor.format_markup(html, true).unwrap();
        let lines: Vec<&str> = formatted.lines().collect();
        eprintln!("input: '<div>hello<br />world</div>' -> lines: {:#?}", lines);
        assert_eq!(lines[0], "<div>hello<br/>");
        assert_eq!(lines[1], "world</div>");
    }

    #[test]
    fn test_format_html_br_leading_space() {
        let editor = VimEditor::new();
        let html = "EMP ID:1 <br />\n EMP NAME : ramses";
        let formatted = editor.format_markup(html, true).unwrap();
        eprintln!("input with leading space -> lines: {:#?}", formatted.lines().collect::<Vec<_>>());
        for line in formatted.lines() {
            eprintln!("  line: {:?}", line);
        }
    }
}
