use crate::features::vim_editor::changes::range::{pos_to_offset, offset_to_pos, total_chars_with_newlines, Range};
use crate::features::vim_editor::changes::textobject::{content_char, textobject_word, TextObject};
use crate::features::vim_editor::changes::chars::{categorize_char, CharCategory, is_word_boundary};
use super::line_utils;
use super::html_tag_utils;
use super::VimEditor;

impl VimEditor {
    pub(super) fn move_left(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.get_line_len(self.cursor_row);
        }
    }

    pub(super) fn move_right(&mut self) {
        let max_col = self.get_line_len(self.cursor_row);
        if self.cursor_col < max_col {
            self.cursor_col += 1;
        } else if self.cursor_row + 1 < self.content.len() {
            self.cursor_row += 1;
            self.cursor_col = 0;
        }
    }

    pub(super) fn move_up(&mut self) {
        if self.cursor_row > 0 {
            self.cursor_row -= 1;
            self.cursor_col = self.cursor_col.min(self.get_line_len(self.cursor_row));
        }
    }

    pub(super) fn move_down(&mut self) {
        if self.cursor_row + 1 < self.content.len() {
            self.cursor_row += 1;
            self.cursor_col = self.cursor_col.min(self.get_line_len(self.cursor_row));
        }
    }

    /// 在视觉行之间向上移动（用于自动换行的情况）
    pub(super) fn move_up_visual(&mut self) {
        let display_width = self.content_display_width();
        if display_width == 0 {
            self.move_up();
            return;
        }

        // 计算当前光标在当前视觉行中的偏移量（0 到 display_width-1）
        let current_visual_line_offset = self.cursor_col % display_width;

        // 计算当前行是否需要换行，以及当前在第几个视觉行
        let current_line_len = self.get_line_len(self.cursor_row);
        if current_line_len > display_width {
            // 当前行需要换行，在当前行的视觉行之间移动
            let current_visual_line = self.cursor_col / display_width;

            if current_visual_line > 0 {
                // 在当前内容行的上一个视觉行，保持视觉列偏移
                let target_col = (current_visual_line - 1) * display_width + current_visual_line_offset;
                self.cursor_col = target_col.min(current_line_len);
                return;
            }
            // current_visual_line == 0，在当前行的第一个视觉行，需要跨到上一行
        }

        // 需要跨到上一行（无论当前行是否需要换行）
        if self.cursor_row > 0 {
            self.cursor_row -= 1;
            let prev_line_len = self.get_line_len(self.cursor_row);

            if prev_line_len > display_width {
                // 上一行需要换行，移动到其最后一个视觉行的相同偏移位置
                let last_visual_line_index = (prev_line_len - 1) / display_width;
                let last_visual_start = last_visual_line_index * display_width;
                let target_col = last_visual_start + current_visual_line_offset;
                self.cursor_col = target_col.min(prev_line_len);
            } else {
                // 上一行不需要换行，保持视觉列偏移
                self.cursor_col = current_visual_line_offset.min(prev_line_len);
            }
        }
    }

    /// 在视觉行之间向下移动（用于自动换行的情况）
    pub(super) fn move_down_visual(&mut self) {
        let display_width = self.content_display_width();
        if display_width == 0 {
            self.move_down();
            return;
        }

        // 计算当前光标在当前视觉行中的偏移量（0 到 display_width-1）
        let current_visual_line_offset = self.cursor_col % display_width;

        // 计算当前行是否需要换行，以及当前在第几个视觉行
        let current_line_len = self.get_line_len(self.cursor_row);
        if current_line_len > display_width {
            // 当前行需要换行，在当前行的视觉行之间移动
            let current_visual_line = self.cursor_col / display_width;
            let max_visual_line = (current_line_len - 1) / display_width;

            if current_visual_line < max_visual_line {
                // 在当前内容行的下一个视觉行，保持视觉列偏移
                let target_col = (current_visual_line + 1) * display_width + current_visual_line_offset;
                self.cursor_col = target_col.min(current_line_len);
                return;
            }
            // current_visual_line == max_visual_line，在当前行的最后一个视觉行，需要跨到下一行
        }

        // 需要跨到下一行
        if self.cursor_row + 1 < self.content.len() {
            self.cursor_row += 1;
            let next_line_len = self.get_line_len(self.cursor_row);
            // 移动到下一行的第一个视觉行的相同偏移位置
            self.cursor_col = current_visual_line_offset.min(next_line_len);
        }
    }

    pub(super) fn move_line_start(&mut self) {
        self.cursor_col = 0;
    }

    pub(super) fn move_line_first_non_blank(&mut self) {
        let line = &self.content[self.cursor_row];
        let chars: Vec<char> = line.chars().collect();
        self.cursor_col = 0;
        while self.cursor_col < chars.len() && chars[self.cursor_col].is_whitespace() {
            self.cursor_col += 1;
        }
    }

    pub(super) fn move_line_end(&mut self) {
        self.cursor_col = self.get_line_len(self.cursor_row);
    }

    pub(super) fn move_next_long_word(&mut self) {
        let line = &self.content[self.cursor_row];
        let chars: Vec<char> = line.chars().collect();
        if self.cursor_col >= chars.len() {
            if self.cursor_row + 1 < self.content.len() {
                self.cursor_row += 1;
                self.cursor_col = 0;
            }
            return;
        }
        while self.cursor_col < chars.len() && !chars[self.cursor_col].is_whitespace() {
            self.cursor_col += 1;
        }
        while self.cursor_col < chars.len() && chars[self.cursor_col].is_whitespace() {
            self.cursor_col += 1;
        }
    }

    pub(super) fn move_next_short_word(&mut self) {
        let line = &self.content[self.cursor_row];
        let chars: Vec<char> = line.chars().collect();
        if self.cursor_col >= chars.len() {
            if self.cursor_row + 1 < self.content.len() {
                self.cursor_row += 1;
                self.cursor_col = 0;
            }
            return;
        }

        let current_char = chars[self.cursor_col];
        let current_category = categorize_char(current_char);

        match current_category {
            CharCategory::Whitespace | CharCategory::Eol => {
                // 在空白上：跳过空白，移动到下一个单词开头
                while self.cursor_col < chars.len() {
                    let c = chars[self.cursor_col];
                    if !c.is_whitespace() {
                        break;
                    }
                    self.cursor_col += 1;
                }
            }
            _ => {
                // 在单词或标点上：移动到当前类别结束
                while self.cursor_col + 1 < chars.len() {
                    let next_char = chars[self.cursor_col + 1];
                    if is_word_boundary(current_char, next_char) {
                        break;
                    }
                    self.cursor_col += 1;
                }
                // 移动到下一个单词开头
                if self.cursor_col + 1 < chars.len() {
                    self.cursor_col += 1;
                    while self.cursor_col < chars.len() {
                        let c = chars[self.cursor_col];
                        if !c.is_whitespace() {
                            break;
                        }
                        self.cursor_col += 1;
                    }
                }
            }
        }
    }

    pub fn move_prev_long_word(&mut self) {
        // 跨行支持：在行首时移动到上一行
        if self.cursor_col == 0 {
            if self.cursor_row > 0 {
                self.cursor_row -= 1;
                self.cursor_col = self.content[self.cursor_row].chars().count();
            } else {
                return;
            }
        }

        // 跳过当前单词
        loop {
            let line = &self.content[self.cursor_row];
            let chars: Vec<char> = line.chars().collect();

            // 在当前行向前跳过空白
            while self.cursor_col > 0 && chars[self.cursor_col - 1].is_whitespace() {
                self.cursor_col -= 1;
            }

            // 如果到达行首且还有上一行，继续到上一行
            if self.cursor_col == 0 && self.cursor_row > 0 {
                self.cursor_row -= 1;
                self.cursor_col = self.content[self.cursor_row].chars().count();
                continue;
            }

            break;
        }

        // 移动到上一个单词开头
        let line = &self.content[self.cursor_row];
        let chars: Vec<char> = line.chars().collect();
        while self.cursor_col > 0 && !chars[self.cursor_col - 1].is_whitespace() {
            self.cursor_col -= 1;
        }
    }

    pub fn move_prev_short_word(&mut self) {
        // 跨行支持：在行首时移动到上一行
        if self.cursor_col == 0 {
            if self.cursor_row > 0 {
                self.cursor_row -= 1;
                self.cursor_col = self.content[self.cursor_row].chars().count();
            } else {
                return;
            }
        }

        // 先向前移动一步（因为 b 是移动到上一个单词开头）
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        }

        // 跳过空白（可能跨行）
        loop {
            let line = &self.content[self.cursor_row];
            let chars: Vec<char> = line.chars().collect();

            // 边界检查：如果是空行，直接去上一行
            if chars.is_empty() {
                if self.cursor_row > 0 {
                    self.cursor_row -= 1;
                    self.cursor_col = self.content[self.cursor_row].chars().count();
                    // 先向前移动一步
                    if self.cursor_col > 0 {
                        self.cursor_col -= 1;
                    }
                    continue;
                } else {
                    break;
                }
            }

            // 确保 cursor_col 在有效范围内
            if self.cursor_col >= chars.len() {
                self.cursor_col = chars.len().saturating_sub(1);
            }

            while self.cursor_col > 0 && chars[self.cursor_col].is_whitespace() {
                self.cursor_col -= 1;
            }

            // 如果到达行首且还有上一行，继续到上一行
            if self.cursor_col == 0 && self.cursor_row > 0 {
                self.cursor_row -= 1;
                self.cursor_col = self.content[self.cursor_row].chars().count();
                // 先向前移动一步
                if self.cursor_col > 0 {
                    self.cursor_col -= 1;
                }
                continue;
            }

            break;
        }

        // 移动到上一个单词开头（使用 word_boundary 判断）
        let line = &self.content[self.cursor_row];
        let chars: Vec<char> = line.chars().collect();

        if !chars.is_empty() && self.cursor_col < chars.len() && !chars[self.cursor_col].is_whitespace() {
            let current_char = chars[self.cursor_col];
            while self.cursor_col > 0 {
                let prev_char = chars[self.cursor_col - 1];
                if is_word_boundary(prev_char, current_char) {
                    break;
                }
                self.cursor_col -= 1;
            }
        }
    }

    pub(super) fn move_next_long_word_end(&mut self) {
        let line = &self.content[self.cursor_row];
        let chars: Vec<char> = line.chars().collect();
        let mut pos = self.cursor_col;
        while pos < chars.len() && chars[pos].is_whitespace() {
            pos += 1;
        }
        while pos < chars.len() && !chars[pos].is_whitespace() {
            pos += 1;
        }
        self.cursor_col = if pos > 0 { pos.saturating_sub(1) } else { pos };
    }

    pub(super) fn move_next_short_word_end(&mut self) {
        let line = &self.content[self.cursor_row];
        let chars: Vec<char> = line.chars().collect();
        let mut pos = self.cursor_col;

        while pos < chars.len() && chars[pos].is_whitespace() {
            pos += 1;
        }
        if pos >= chars.len() { return; }

        if pos == self.cursor_col {
            // 光标在单词上，检查是否已经在单词结尾
            let current_char = chars[pos];
            let mut end = pos;
            while end + 1 < chars.len() && !is_word_boundary(chars[end], chars[end + 1]) {
                end += 1;
            }
            if end == pos {
                // 已经在单词结尾，移动到下一个单词
                while pos + 1 < chars.len() && chars[pos + 1].is_whitespace() {
                    pos += 1;
                }
                if pos + 1 < chars.len() {
                    pos += 1;
                } else {
                    return;
                }
            }
        }

        // 移动到单词结尾
        let current_char = chars[pos];
        while pos + 1 < chars.len() && !is_word_boundary(chars[pos], chars[pos + 1]) {
            pos += 1;
        }
        self.cursor_col = pos;
    }

    pub(super) fn move_first_line(&mut self) {
        self.cursor_row = 0;
        self.cursor_col = 0;
    }

    pub(super) fn move_last_line(&mut self) {
        if !self.content.is_empty() {
            self.cursor_row = self.content.len() - 1;
        }
        self.cursor_col = 0;
    }

    pub(super) fn move_prev_paragraph(&mut self) {
        if let Some((row, col)) = line_utils::move_to_prev_paragraph(&self.content, self.cursor_row, self.cursor_col) {
            self.cursor_row = row;
            self.cursor_col = col;
        }
    }

    pub(super) fn move_next_paragraph(&mut self) {
        if let Some((row, col)) = line_utils::move_to_next_paragraph(&self.content, self.cursor_row, self.cursor_col) {
            self.cursor_row = row;
            self.cursor_col = col;
        }
    }

    pub(super) fn select_next_tag(&mut self) {
        let total_rows = self.content.len();
        if total_rows == 0 {
            return;
        }

        // 设置当前光标位置为选区起点
        self.visual_start = Some((self.cursor_row, self.cursor_col));

        // 从当前位置查找下一个标签
        let end_row = total_rows.saturating_sub(1);
        if let Some((row, col)) = html_tag_utils::find_next_tag_start(
            &self.content,
            self.cursor_row,
            self.cursor_col,
            end_row
        ) {
            self.cursor_row = row;
            self.cursor_col = col;
        } else {
            // 没有找到下一个标签，取消选区
            self.visual_start = None;
        }
    }

    pub(super) fn select_prev_tag(&mut self) {
        let total_rows = self.content.len();
        if total_rows == 0 {
            return;
        }

        // 设置当前光标位置为选区起点
        self.visual_start = Some((self.cursor_row, self.cursor_col));

        // 从当前位置查找上一个标签
        if let Some((row, col)) = html_tag_utils::find_prev_tag_start(
            &self.content,
            self.cursor_row,
            self.cursor_col,
            total_rows.saturating_sub(1)
        ) {
            self.cursor_row = row;
            self.cursor_col = col;
        } else {
            // 没有找到上一个标签，取消选区
            self.visual_start = None;
        }
    }

    pub(super) fn goto_window_top(&mut self) {
        let vh = self.viewport_height.load(std::sync::atomic::Ordering::Relaxed);
        let visible_text_height = vh.saturating_sub(2).max(1);
        const SCROLLOFF: usize = 3;
        let scrolloff = SCROLLOFF.min(visible_text_height.saturating_sub(1) / 2);
        self.cursor_row = self.scroll_row + scrolloff;
        self.cursor_col = 0;
    }

    pub(super) fn goto_window_center(&mut self) {
        let vh = self.viewport_height.load(std::sync::atomic::Ordering::Relaxed);
        let visible_text_height = vh.saturating_sub(2).max(1);
        let target = self.scroll_row + visible_text_height / 2;
        self.cursor_row = target.min(self.content.len().saturating_sub(1));
        self.cursor_col = 0;
    }

    pub(super) fn goto_window_bottom(&mut self) {
        let vh = self.viewport_height.load(std::sync::atomic::Ordering::Relaxed);
        let visible_text_height = vh.saturating_sub(2).max(1);
        const SCROLLOFF: usize = 3;
        let scrolloff = SCROLLOFF.min(visible_text_height.saturating_sub(1) / 2);
        let target = self.scroll_row + visible_text_height.saturating_sub(1).saturating_sub(scrolloff);
        self.cursor_row = target.min(self.content.len().saturating_sub(1));
        self.cursor_col = 0;
    }

    pub(super) fn scroll_half_page_down(&mut self) {
        let vh = self.viewport_height.load(std::sync::atomic::Ordering::Relaxed);
        let visible_text_height = vh.saturating_sub(2).max(1);
        let delta = visible_text_height / 2;
        let max_scroll = self.content.len().saturating_sub(visible_text_height);
        let new_scroll = (self.scroll_row + delta).min(max_scroll);
        let actual_delta = new_scroll.saturating_sub(self.scroll_row);
        self.scroll_row = new_scroll;
        let max_row = self.content.len().saturating_sub(1);
        self.cursor_row = (self.cursor_row + actual_delta).min(max_row);
        self.cursor_col = self.cursor_col.min(self.get_line_len(self.cursor_row));
    }

    pub(super) fn scroll_half_page_up(&mut self) {
        let vh = self.viewport_height.load(std::sync::atomic::Ordering::Relaxed);
        let visible_text_height = vh.saturating_sub(2).max(1);
        let delta = visible_text_height / 2;
        let new_scroll = self.scroll_row.saturating_sub(delta);
        let actual_delta = self.scroll_row.saturating_sub(new_scroll);
        self.scroll_row = new_scroll;
        self.cursor_row = self.cursor_row.saturating_sub(actual_delta);
        self.cursor_col = self.cursor_col.min(self.get_line_len(self.cursor_row));
    }

    pub(super) fn scroll_line_down(&mut self) {
        let vh = self.viewport_height.load(std::sync::atomic::Ordering::Relaxed);
        let visible_text_height = vh.saturating_sub(2).max(1);
        let max_scroll = self.content.len().saturating_sub(visible_text_height);
        let new_scroll = (self.scroll_row + 1).min(max_scroll);
        if new_scroll == self.scroll_row {
            return;
        }
        self.scroll_row = new_scroll;
        let max_row = self.content.len().saturating_sub(1);
        self.cursor_row = (self.cursor_row + 1).min(max_row);
        self.cursor_col = self.cursor_col.min(self.get_line_len(self.cursor_row));
    }

    pub(super) fn scroll_line_up(&mut self) {
        if self.scroll_row == 0 {
            return;
        }
        self.scroll_row -= 1;
        self.cursor_row = self.cursor_row.saturating_sub(1);
        self.cursor_col = self.cursor_col.min(self.get_line_len(self.cursor_row));
    }

    pub(super) fn goto_last_edit(&mut self) {
        if let Some((row, col)) = self.last_edit_position {
            self.cursor_row = row.min(self.content.len().saturating_sub(1));
            self.cursor_col = col.min(self.get_line_len(self.cursor_row));
        }
    }

    pub(super) fn find_paragraph_start(&self) -> usize {
        line_utils::find_paragraph_start(&self.content, self.cursor_row)
    }

    pub(super) fn find_paragraph_end(&self) -> usize {
        line_utils::find_paragraph_end(&self.content, self.cursor_row)
    }

    pub(super) fn select_textobject_at(&mut self, short: bool) {
        let total = total_chars_with_newlines(&self.content);
        if total == 0 { return; }
        let pos = pos_to_offset(&self.content, self.cursor_row, self.cursor_col);
        if pos >= total { return; }

        let cur_range = textobject_word(&self.content, Range::point(pos), TextObject::Inside, !short);
        let (sr, sc) = offset_to_pos(&self.content, cur_range.from());
        let (er, ec) = offset_to_pos(&self.content, cur_range.cursor());
        self.visual_start = Some((sr, sc));
        self.cursor_row = er;
        self.cursor_col = ec;
    }

    pub(super) fn select_word_forward(&mut self, short: bool) {
        let total = total_chars_with_newlines(&self.content);
        if total == 0 { return; }
        let pos = pos_to_offset(&self.content, self.cursor_row, self.cursor_col);
        if pos >= total { return; }

        let cur_range = textobject_word(&self.content, Range::point(pos), TextObject::Inside, !short);
        let from = cur_range.from();
        let cur = cur_range.cursor();

        if pos >= cur {
            let next_start = cur_range.to();
            if next_start >= total { return; }
            let next_range = textobject_word(&self.content, Range::point(next_start), TextObject::Inside, !short);
            let (sr, sc) = offset_to_pos(&self.content, next_range.from());
            let (er, ec) = offset_to_pos(&self.content, next_range.cursor());
            self.visual_start = Some((sr, sc));
            self.cursor_row = er;
            self.cursor_col = ec;
        } else {
            let start_pos = if pos == from { from } else { pos };
            let (sr, sc) = offset_to_pos(&self.content, start_pos);
            let (er, ec) = offset_to_pos(&self.content, cur);
            self.visual_start = Some((sr, sc));
            self.cursor_row = er;
            self.cursor_col = ec;
        }
    }

    pub(super) fn select_word_backward(&mut self, short: bool) {
        let total = total_chars_with_newlines(&self.content);
        if total == 0 { return; }
        let pos = pos_to_offset(&self.content, self.cursor_row, self.cursor_col);
        if pos >= total { return; }

        let cur_range = textobject_word(&self.content, Range::point(pos), TextObject::Inside, !short);
        let from = cur_range.from();
        let cur = cur_range.cursor();

        let (left, right) = if pos <= from {
            if pos == 0 { return; }
            // 找到前一个单词：跳过空白/换行，寻找真正的单词
            let prev_end = from.saturating_sub(1);
            let mut search_pos = prev_end;
            match content_char(&self.content, search_pos).map(categorize_char) {
                Some(CharCategory::Whitespace | CharCategory::Eol) | None => {
                    let ws_range = textobject_word(&self.content, Range::point(search_pos), TextObject::Inside, !short);
                    if ws_range.from() == 0 { return; }
                    search_pos = ws_range.from().saturating_sub(1);
                }
                _ => {}
            }
            let prev_range = textobject_word(&self.content, Range::point(search_pos), TextObject::Inside, !short);
            if prev_range.from() == prev_range.to() {
                return;
            }
            (prev_range.from(), prev_range.cursor())
        } else if pos >= cur {
            (from, cur)
        } else {
            (from, pos)
        };

        let (lr, lc) = offset_to_pos(&self.content, left);
        let (rr, rc) = offset_to_pos(&self.content, right);
        self.visual_start = Some((rr, rc));
        self.cursor_row = lr;
        self.cursor_col = lc;
    }

    pub(super) fn select_word_end_forward(&mut self, short: bool) {
        let total = total_chars_with_newlines(&self.content);
        if total == 0 { return; }
        let pos = pos_to_offset(&self.content, self.cursor_row, self.cursor_col);
        if pos >= total { return; }

        let cur_range = textobject_word(&self.content, Range::point(pos), TextObject::Inside, !short);
        let from = cur_range.from();
        let cur = cur_range.cursor();
        let to = cur_range.to();

        if pos >= cur && pos < to {
            if to >= total { return; }
            let next_range = textobject_word(&self.content, Range::point(to), TextObject::Inside, !short);
            let (sr, sc) = offset_to_pos(&self.content, next_range.from());
            let (er, ec) = offset_to_pos(&self.content, next_range.cursor());
            self.visual_start = Some((sr, sc));
            self.cursor_row = er;
            self.cursor_col = ec;
        } else if pos == from {
            let (sr, sc) = offset_to_pos(&self.content, from);
            let (er, ec) = offset_to_pos(&self.content, cur);
            self.visual_start = Some((sr, sc));
            self.cursor_row = er;
            self.cursor_col = ec;
        } else {
            if pos >= to {
                if to >= total { return; }
                let next_range = textobject_word(&self.content, Range::point(to), TextObject::Inside, !short);
                let (sr, sc) = offset_to_pos(&self.content, next_range.from());
                let (er, ec) = offset_to_pos(&self.content, next_range.cursor());
                self.visual_start = Some((sr, sc));
                self.cursor_row = er;
                self.cursor_col = ec;
            } else {
                let (sr, sc) = offset_to_pos(&self.content, pos);
                let (er, ec) = offset_to_pos(&self.content, cur);
                self.visual_start = Some((sr, sc));
                self.cursor_row = er;
                self.cursor_col = ec;
            }
        }
    }
}
