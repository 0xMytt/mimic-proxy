use std::collections::HashMap;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use crate::shared::infrastructure::theme::THEME;
use crate::features::vim_editor::VimEditor;
use crate::features::vim_editor::VimMode;
use crate::features::vim_editor::syntax::syntax_http::HttpSyntax;
use tracing;

type HighlightMap = HashMap<usize, Vec<Span<'static>>>;

pub struct EditorRenderer;

impl EditorRenderer {
    /// 使用 Helix 风格的 HttpSyntax 渲染编辑器（同步高亮，无需缓存）
    ///
    /// 性能优化：只渲染可见区域，避免大文件卡顿
    pub fn render_editor_with_syntax(editor: &VimEditor) -> Vec<Line<'static>> {
        tracing::debug!("EditorRenderer::render_editor_with_syntax enter");
        let mut lines = Vec::new();

        let vh = editor.viewport_height();
        let visible_text_height = vh.saturating_sub(2).max(1);
        let vw = editor.viewport_width();
        let visible_text_width = vw.saturating_sub(2).max(10); // 减去边框
        let content = editor.content_lines();
        let scroll_visual_row = editor.scroll_row(); // 现在是视觉行索引

        tracing::debug!("render_editor_with_syntax: viewport={}x{}, scroll_visual_row={}, visible_width={}",
            vw, vh, scroll_visual_row, visible_text_width);

        // 将视觉行索引转换为真实行索引
        let (start_real_row, _visual_offset) = editor.visual_to_real_row(scroll_visual_row);

        // 计算需要渲染的真实行范围（多渲染一些以确保填满可见区域）
        let mut current_visual_row = scroll_visual_row;
        let mut current_real_row = start_real_row;
        let mut rendered_visual_lines = 0;

        tracing::debug!("render_editor_with_syntax: start_real_row={}, total_visual_lines={}",
            start_real_row, editor.total_visual_line_count());

        // 获取 HTTP 语法对象
        let http_syntax = editor.http_syntax();
        let http_message = content.join("\r\n");  // HTTP 规范：使用 CRLF 换行

        // 计算需要渲染的真实行范围（从 start_real_row 开始，渲染足够多的视觉行）
        let mut real_lines_to_render = Vec::new();
        while rendered_visual_lines < visible_text_height && current_real_row < content.len() {
            real_lines_to_render.push(current_real_row);
            rendered_visual_lines += editor.visual_line_count_for_row(current_real_row);
            current_real_row += 1;
        }

        let visible_start = start_real_row;
        let visible_end = current_real_row;

        tracing::debug!("render_editor_with_syntax: visible real lines {}..{} (visual_lines: {})",
            visible_start, visible_end, rendered_visual_lines);

        // 如果有 HTTP 语法对象，使用它来生成高亮
        let highlight_map = if let Some(syntax) = http_syntax {
            tracing::debug!("render_editor_with_syntax: using HttpSyntax, valid={}", syntax.is_valid());
            Self::build_highlight_map_from_syntax(
                syntax,
                &http_message,
                content.len(),
                visible_start,
                visible_end
            )
        } else {
            tracing::debug!("render_editor_with_syntax: no HttpSyntax, using plain rendering");
            None
        };

        // 渲染真实行（每个真实行可能产生多个视觉行）
        for (i, line) in content.iter().enumerate() {
            if i >= visible_start && i < visible_end {
                let mut line_spans: Vec<Span<'static>> = if let Some(ref map) = highlight_map {
                    let mut spans = map.get(&i).cloned().unwrap_or_else(|| {
                        Self::render_plain_line_chars(line)
                    });
                    Self::apply_span_modifiers(editor, i, &mut spans);
                    spans
                } else {
                    Self::render_line_with_modifiers(editor, i, line, THEME.value)
                };

                // 渲染时展开 tab → 空格，原生内容不变
                for span in &mut line_spans {
                    if span.content.contains('\t') {
                        let expanded: String = span.content.replace('\t', "    ");
                        span.content = std::borrow::Cow::Owned(expanded);
                    }
                }

                // 对长行进行字符级截断换行
                // 注意：使用 content_display_width() 来计算换行，而不是 visible_text_width
                // 因为渲染时会添加 " ↩" 标记，占 2 个字符
                let content_width = editor.content_display_width();
                let wrapped_lines = Self::wrap_long_line_by_chars(line_spans, content_width);
                let wrapped_lines_count = wrapped_lines.len();

                // 为每个视觉行添加换行符标记
                for (line_idx, mut wrapped_spans) in wrapped_lines.into_iter().enumerate() {
                    let is_last_visual_line = line_idx == wrapped_lines_count - 1;

                    // 只在最后一个视觉行添加换行符标记
                    if is_last_visual_line {
                        if line.is_empty() {
                            wrapped_spans.push(Span::styled("↩↩", THEME.marker));
                        } else {
                            wrapped_spans.push(Span::styled(" ↩", THEME.marker));
                        }
                    }

                    // 应用光标：计算光标在哪个视觉行
                    if i == editor.cursor_row() {
                        let cursor_col = editor.cursor_col();
                        let visual_line_for_cursor = cursor_col / content_width.max(1);
                        if line_idx == visual_line_for_cursor {
                            // 光标在当前视觉行，需要调整列位置
                            let col_in_visual_line = cursor_col % content_width;
                            Self::apply_cursor_to_line_at_col(&mut wrapped_spans, col_in_visual_line, editor);
                        }
                    }

                    lines.push(Line::from(wrapped_spans));
                }
            }
        }

        if lines.is_empty() {
            let mut spans = Vec::new();
            spans.push(Span::styled("↩", THEME.marker));
            if editor.cursor_row() == 0 {
                Self::apply_cursor_to_line(editor, &mut spans);
            }
            lines.push(Line::from(spans));
        }

        tracing::debug!("EditorRenderer::render_editor_with_syntax exit: lines={}", lines.len());
        lines
    }

    /// 从 HttpSyntax 构建按行索引的高亮映射（包含 headers 和 body 高亮）
    ///
    /// 性能优化：只初始化可见行，避免大文件卡顿（Helix 风格）
    fn build_highlight_map_from_syntax(
        syntax: &HttpSyntax,
        source: &str,
        total_line_count: usize,
        visible_start: usize,
        visible_end: usize,
    ) -> Option<HighlightMap> {
        if !syntax.is_valid() {
            return None;
        }

        let mut map: HighlightMap = HashMap::new();

        // 手动按 \r\n 分割，保留完整的字节位置对应关系
        let lines: Vec<&str> = source.split("\r\n").collect();

        // Helix 风格优化：只初始化可见行的基本 spans
        //
        // 之前的问题：for i in 0..line_count 会初始化所有行（如 3000 行）
        // 现在的优化：只初始化可见行（如 30 行），性能提升 100 倍！
        //
        // 性能对比：
        //   - 旧方案：3000 行 × 50 字符 = 150,000 个 Span 对象
        //   - 新方案：30 行 × 50 字符 = 1,500 个 Span 对象
        //   - 性能提升：100 倍

        let visible_start = visible_start.min(total_line_count);
        let visible_end = visible_end.min(total_line_count);

        tracing::debug!("build_highlight_map: initializing visible lines {}..{} (total: {})",
            visible_start, visible_end, total_line_count);

        for i in visible_start..visible_end {
            let line = lines.get(i).copied().unwrap_or("");
            map.insert(i, Self::render_plain_line_chars(line));
        }

        // 第二步：高亮 headers 部分（使用 HttpSyntax）
        // 只处理可见行范围内的高亮事件
        let mut line_highlights: HashMap<usize, Vec<(usize, usize, Style)>> = HashMap::new();
        for event in syntax.highlight_iter(source).iter() {
            let start = event.start;
            let end = event.end;
            let highlight_idx = event.highlight;

            let start_line = Self::byte_to_line_crlf(source, start);
            let end_line = Self::byte_to_line_crlf(source, end.saturating_sub(1));

            // Helix 风格优化：只处理可见行的高亮事件
            if start_line >= visible_start && start_line < visible_end && start_line == end_line {
                let start_col = Self::byte_to_col_in_line_crlf(source, start, start_line);
                let end_col = Self::byte_to_col_in_line_crlf(source, end, start_line);
                let style = Self::highlight_index_to_style(highlight_idx);

                line_highlights.entry(start_line).or_insert_with(Vec::new).push((start_col, end_col, style));
            }
        }

        // 第三步：对每行应用 headers 高亮样式
        for (line_idx, highlights) in line_highlights.iter() {
            if let Some(spans) = map.get_mut(line_idx) {
                for (start_col, end_col, style) in highlights {
                    // 特殊处理 HTTP/1.1 版本号
                    let is_http_version = *line_idx == 0 && Self::is_http_version_span(spans, *start_col, *end_col);
                    let final_style = if is_http_version && Self::is_http_11_version(spans, *start_col, *end_col) {
                        THEME.http_version_11
                    } else {
                        style.clone()
                    };

                    for c_idx in *start_col..(*end_col).min(spans.len()) {
                        spans[c_idx] = Span::styled(spans[c_idx].content.clone(), final_style.clone());
                    }
                }
            }
        }

        // 第四步：对第一行（请求行）的 URL 进行参数高亮
        tracing::debug!("build_highlight_map: checking if line 0 needs URL param highlight, visible_start={}, visible_end={}", visible_start, visible_end);
        if visible_start <= 0 && visible_end > 0 {
            tracing::debug!("build_highlight_map: line 0 is visible, trying to get spans");
            if let Some(spans) = map.get_mut(&0) {
                tracing::debug!("build_highlight_map: got spans for line 0, calling highlight_url_params");
                Self::highlight_url_params(spans);
            } else {
                tracing::debug!("build_highlight_map: no spans found for line 0");
            }
        } else {
            tracing::debug!("build_highlight_map: line 0 is not visible");
        }

        // 第四步：对 body 部分进行增量式子高亮（Helix 风格）
        // 只处理可见范围内的 body 行
        if let Some(mut body_highlighter) = syntax.body_highlighter(source) {
            let body_start_line = Self::find_body_start_line(source);
            if let Some(start_line) = body_start_line {
                tracing::debug!("build_highlight_map: body found, start_line={}", start_line);

                // 只计算可见范围内的 body 行高亮
                for body_line_idx in 0..body_highlighter.line_count() {
                    let actual_line = start_line + body_line_idx;

                    // Helix 风格优化：只处理可见行
                    if actual_line >= visible_start && actual_line < visible_end {
                        if let Some(body_spans) = body_highlighter.next_line(body_line_idx) {
                            if let Some(target_spans) = map.get_mut(&actual_line) {
                                // 应用 body 高亮样式（逐字符替换）
                                for (col_idx, span) in body_spans.iter().enumerate() {
                                    if col_idx < target_spans.len() {
                                        target_spans[col_idx] = Span::styled(
                                            target_spans[col_idx].content.clone(),
                                            span.style
                                        );
                                    }
                                }
                            }
                        }
                    }

                    // 早期退出：如果已经超出可见范围，停止处理
                    if actual_line >= visible_end {
                        break;
                    }
                }
            }
        }

        Some(map)
    }

    /// 查找 body 起始行号
    fn find_body_start_line(http_message: &str) -> Option<usize> {
        for (i, line) in http_message.split("\r\n").enumerate() {
            if i > 0 && line.trim().is_empty() {
                // 返回空行之后的行号
                return Some(i + 1);
            }
        }
        None
    }

    /// 字节位置转行号（使用 \r\n 分割）
    fn byte_to_line_crlf(source: &str, byte_pos: usize) -> usize {
        let mut line = 0;
        let mut current_pos = 0;

        // 手动按 \r\n 分割
        for line_str in source.split("\r\n") {
            // 当前行占用的字节数 = 行内容字节数 + \r\n (2 字节)
            let line_bytes = line_str.len() + 2;

            if current_pos + line_bytes > byte_pos {
                return line;
            }

            current_pos += line_bytes;
            line += 1;
        }

        line
    }

    /// 计算行在整个字符串中的起始字节位置（使用 \r\n 分割）
    fn line_start_byte_crlf(source: &str, line: usize) -> usize {
        let mut current_pos = 0;

        for (i, line_str) in source.split("\r\n").enumerate() {
            if i >= line {
                break;
            }
            // 当前行占用的字节数 = 行内容字节数 + \r\n (2 字节)
            current_pos += line_str.len() + 2;
        }

        current_pos
    }

    /// 字节位置转行内列号（使用 \r\n 分割）
    fn byte_to_col_in_line_crlf(source: &str, byte_pos: usize, line: usize) -> usize {
        let line_str = source.split("\r\n").nth(line).unwrap_or("");
        let line_start = Self::line_start_byte_crlf(source, line);
        let relative_pos = byte_pos.saturating_sub(line_start);

        let mut col = 0;
        for (byte_offset, _) in line_str.char_indices() {
            if byte_offset >= relative_pos {
                break;
            }
            col += 1;
        }
        col
    }

    /// 高亮索引转样式
    fn highlight_index_to_style(idx: u32) -> Style {
        // 根据 tree-sitter query 的 capture index 映射到样式
        // 新的 query 顺序：
        // 0: @function.method (method)
        // 1: @constant (header name)
        // 2: @punctuation.delimiter (":")
        // 3: @string (header value)
        // 4: @variable (variable name)
        // 5: @operator ("=")
        // 6: @keyword ("@")
        // 7: @string.special.url (URL)
        // 8: @constant (http_version)
        // 9: @number (status_code)
        // 10: @string (status_text)
        // 11: @punctuation.bracket ("{{"/"}}")
        // 12: @string.special.path (external body path)
        // 13: @comment (comment/request_separator)
        match idx {
            0 => THEME.vim_method,                           // @method
            1 => THEME.http_header,                          // header name
            2 => THEME.value,                                // ":"
            3 => THEME.string,                               // header value
            4 => THEME.value,                                // variable
            5 => THEME.value,                                // "=" operator
            6 => THEME.constant,                             // "@" keyword
            7 => THEME.http_url,                             // URL
            8 => THEME.constant,                             // http_version
            9 => THEME.number,                               // status_code
            10 => THEME.string,                              // status_text
            11 => THEME.value,                               // "{{"/"}}"
            12 => THEME.string,                              // external body path
            13 => THEME.comment,                             // comment
            _ => style_default(),
        }
    }

    /// 渲染编辑器内容（带 Tree-sitter HTTP 语法高亮 + Body 高亮）
    pub fn render_editor(editor: &VimEditor) -> Vec<Line<'static>> {
        // 使用 Helix 风格的同步高亮渲染
        Self::render_editor_with_syntax(editor)
    }

    /// 渲染Helix风格状态行
    pub fn render_status_line(editor: &VimEditor) -> Line<'static> {
        let mode_indicator = format!(" {} ", editor.mode_indicator());
        let mut mode_style = Self::get_cursor_style(editor).add_modifier(Modifier::BOLD);
        if editor.get_mode() == VimMode::Command {
            mode_style = mode_style.bg(THEME.vim_command_bg);
        }

        let cmd = editor.get_command_line();
        if editor.get_mode() == VimMode::Command && !cmd.is_empty() {
                let prefix = editor.command_prefix();
                // cmd 已经包含了提示符，buffer 的格式是 ":text"
                // cursor 是相对于 buffer 的位置
                let cursor_pos = editor.command_cursor();

                // 检查 buffer 是否以提示符开头
                let (prompt_len, text_start) = if cmd.starts_with(prefix) {
                    (1, 1)
                } else {
                    (0, 0)
                };

                // 获取提示符后的文本内容（转为拥有的字符串）
                let cmd_text = if text_start < cmd.len() {
                    cmd[text_start..].to_string()
                } else {
                    String::new()
                };

                // 调整光标位置：buffer 中的光标位置需要转换为 cmd_text 中的位置
                let text_cursor_pos = cursor_pos.saturating_sub(prompt_len);

                // Split text at cursor position
                // 注意：text_cursor_pos 是字符位置，可能是 cmd_text.len()（在末尾）
                let (before_cursor, cursor_char, after_cursor) = {
                    let before: String = cmd_text.chars()
                        .take(text_cursor_pos)
                        .collect();
                    let cursor_ch: String = cmd_text.chars()
                        .skip(text_cursor_pos)
                        .next()
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| " ".to_string());
                    let after: String = cmd_text.chars()
                        .skip(text_cursor_pos + 1)
                        .collect();
                    (before, cursor_ch, after)
                };

            Line::from(vec![
                Span::styled(mode_indicator, mode_style),
                Span::raw(" "),
                Span::styled(prefix.to_string(), THEME.highlight),
                Span::styled(before_cursor, THEME.value),
                // Show cursor as inverted character
                Span::styled(cursor_char, Style::default().bg(ratatui::style::Color::White).fg(ratatui::style::Color::Black)),
                Span::styled(after_cursor, THEME.value),
            ])
        } else {
            Line::from(vec![
                Span::styled(mode_indicator, mode_style),
                Span::raw(" "),
                if cmd.is_empty() {
                    Span::raw("")
                } else {
                    Span::styled(cmd, THEME.highlight)
                },
            ])
        }
    }

    /// 获取当前模式下的光标样式
    fn get_cursor_style(editor: &VimEditor) -> Style {
        match editor.get_mode() {
            VimMode::Normal => Style::default().fg(Color::Black).bg(THEME.vim_cursor_normal),
            VimMode::Insert => Style::default().fg(Color::Black).bg(THEME.vim_cursor_insert),
            VimMode::Select => Style::default().fg(Color::Black).bg(THEME.vim_cursor_select),
            VimMode::Command => Style::default().fg(Color::Black).bg(THEME.vim_cursor_command),
        }
    }

    /// 渲染补全弹窗
    pub fn render_completion_popup(editor: &VimEditor) -> Option<(ratatui::layout::Rect, Vec<Line<'static>>)> {

        let completion = editor.completion()?;
        let (start, end) = completion.visible_range();
        let items = &completion.items[start..end];

        // 计算弹窗位置（使用视觉行号）
        let scroll_row = editor.scroll_row();  // 视觉行号
        let viewport_height = editor.viewport_height();

        // 获取光标的视觉行号
        let cursor_visual_row = {
            let visual_before = editor.total_visual_lines_before(editor.cursor_row());
            visual_before + editor.visual_line_count_for_row(editor.cursor_row())
        };

        // 弹窗显示在光标下方，最多8行
        let popup_height = items.len().min(8);

        // 动态计算宽度（基于所有候选项的最大长度）
        let max_text_width = items.iter()
            .map(|item| item.text.chars().count())
            .max()
            .unwrap_or(0);
        let popup_width = max_text_width.min(60).max(20); // 无额外padding，限制在20-60之间

        // 计算光标在视口中的相对位置（视觉行）
        let editor_row = if cursor_visual_row >= scroll_row {
            cursor_visual_row - scroll_row
        } else {
            0
        };

        // 弹窗紧贴光标行下方显示
        let popup_top = editor_row + 4;

        // 确保弹窗在视口内，同时检测是否在上方显示
        let (popup_top, is_popup_above) = if popup_top + popup_height > viewport_height {
            // 弹窗超出下方，显示在光标上方
            ((editor_row + 3).saturating_sub(popup_height).max(1), true)
        } else {
            (popup_top, false)
        };

        // 弹窗的列位置（跳过左边框）
        let popup_left = 1;

        let popup_rect = ratatui::layout::Rect::new(
            popup_left as u16,
            popup_top as u16,
            popup_width as u16,
            popup_height as u16,
        );

        // 构建弹窗内容
        let mut lines = Vec::new();

        // 如果弹窗在上方显示，反转候选项顺序（第一项在最下面）
        let display_items: Vec<_> = if is_popup_above {
            items.iter().rev().collect()
        } else {
            items.iter().collect()
        };

        // 候选项列表（无标题，无边框）
        for (idx, item) in display_items.iter().enumerate() {
            let actual_idx = if is_popup_above {
                // 反向时，需要计算原始索引
                start + (items.len() - 1 - idx)
            } else {
                start + idx
            };
            let is_selected = actual_idx == completion.selected_index;

            // 高亮匹配的前缀（黄色加粗）
            let prefix_chars: Vec<char> = item.text.chars().take(item.prefix_len).collect();
            let rest_chars: Vec<char> = item.text.chars().skip(item.prefix_len).collect();

            let prefix_span = Span::styled(
                prefix_chars.iter().collect::<String>(),
                THEME.highlight  // 黄色高亮（保持不变）
            );
            let rest_span = Span::styled(
                rest_chars.iter().collect::<String>(),
                if is_selected {
                    THEME.value  // 选中项：白色字体
                } else {
                    THEME.secondary  // 非选中项：灰色字体
                }
            );

            lines.push(Line::from(vec![
                prefix_span,
                rest_span,
            ]));
        }

        // 滚动提示
        if completion.items.len() > 8 {
            if start > 0 {
                lines.push(Line::from(vec![
                    Span::raw(" ↑"),
                    Span::styled(format!("{}/{}", start + 1, completion.items.len()), THEME.secondary),
                ]));
            } else if end < completion.items.len() {
                lines.push(Line::from(vec![
                    Span::raw(" ↓"),
                    Span::styled(format!("{}/{}", end, completion.items.len()), THEME.secondary),
                ]));
            }
        }

        Some((popup_rect, lines))
    }

    /// 将行列坐标转换为字符索引
    fn row_col_to_char_index(editor: &VimEditor, row: usize, col: usize) -> usize {
        let content = editor.content_lines();
        let mut char_idx = 0;
        for r in 0..row {
            if r < content.len() {
                char_idx += content[r].chars().count() + 1;
            }
        }
        char_idx + col.min(if row < content.len() { content[row].chars().count() } else { 0 })
    }

    /// 检查字符索引是否在选择范围内
    fn is_in_selection_range(editor: &VimEditor, row: usize, col: usize) -> bool {
        if let Some((start_row, start_col)) = editor.visual_start() {
            let (end_row, end_col) = (editor.cursor_row(), editor.cursor_col());

            let start_idx = Self::row_col_to_char_index(editor, start_row, start_col);
            let end_idx = Self::row_col_to_char_index(editor, end_row, end_col);
            let current_idx = Self::row_col_to_char_index(editor, row, col);

            let (from, to) = if start_idx <= end_idx {
                (start_idx, end_idx)
            } else {
                (end_idx, start_idx)
            };

            current_idx >= from && current_idx <= to
        } else {
            false
        }
    }

    /// 渲染普通行（无语法高亮）
    fn render_plain_line(editor: &VimEditor, row: usize, line: &str) -> Vec<Span<'static>> {
        Self::render_line_with_modifiers(editor, row, line, THEME.value)
    }

    /// 对字符级 spans 应用跳转标签 / 选择 / 搜索高亮修饰
    fn apply_span_modifiers(editor: &VimEditor, row: usize, spans: &mut Vec<Span<'static>>) {
        let candidates = editor.get_jump_label_candidates();
        let row_labels: Vec<_> = candidates.iter().filter(|l| l.row == row).collect();

        for (col, span) in spans.iter_mut().enumerate() {
            if let Some(label) = row_labels.iter().find(|l| l.col == col) {
                *span = Span::styled(label.label.clone(), THEME.jump_label);
                continue;
            }
            let is_cursor = row == editor.cursor_row() && col == editor.cursor_col();
            if is_cursor {
                continue; // 光标由 apply_cursor_to_line 单独处理
            }
            let is_selected = Self::is_in_selection_range(editor, row, col);
            let is_search = editor.is_search_match(row, col);

            if is_selected {
                if editor.get_mode() == VimMode::Select {
                    let original_fg = span.style.fg.unwrap_or(Color::White);
                    span.style = style_default().fg(THEME.bg).bg(original_fg);
                } else {
                    span.style = span.style.bg(THEME.selection_bg);
                }
            } else if is_search {
                span.style = span.style.bg(THEME.selection_bg);
            }
        }
    }

    /// 渲染带修饰的行（用于非 HTTP 内容的字符级基础渲染）
    fn render_line_with_modifiers(editor: &VimEditor, row: usize, line: &str, base_style: Style) -> Vec<Span<'static>> {
        let mut spans: Vec<Span<'static>> = line.chars()
            .map(|c| Span::styled(c.to_string(), base_style))
            .collect();

        let candidates = editor.get_jump_label_candidates();
        let row_labels: Vec<_> = candidates.iter().filter(|l| l.row == row).collect();

        for (col, span) in spans.iter_mut().enumerate() {
            if let Some(label) = row_labels.iter().find(|l| l.col == col) {
                *span = Span::styled(label.label.clone(), THEME.jump_label);
                continue;
            }
            let is_cursor = row == editor.cursor_row() && col == editor.cursor_col();
            if is_cursor {
                continue;
            }
            let is_selected = Self::is_in_selection_range(editor, row, col);
            let is_search = editor.is_search_match(row, col);

            if is_selected {
                if editor.get_mode() == VimMode::Select {
                    let original_fg = base_style.fg.unwrap_or(Color::White);
                    span.style = style_default().fg(THEME.bg).bg(original_fg);
                } else {
                    span.style = span.style.bg(THEME.selection_bg);
                }
            } else if is_search {
                span.style = span.style.bg(THEME.selection_bg);
            }
        }

        spans
    }

    /// 渲染不带修饰的字符级 spans（用于 Tree-sitter 缓存行）
    fn render_plain_line_chars(line: &str) -> Vec<Span<'static>> {
        line.chars().map(|c| Span::styled(c.to_string(), style_default())).collect()
    }

    /// 将长行按字符宽度分割成多个视觉行
    ///
    /// 策略：在可用宽度内尽可能多地放入字符
    /// 如果必须在单词中间断开，就在该处断开（避免信息丢失）
    ///
    /// 返回多个 Vec<Span>，每个代表一个视觉行
    fn wrap_long_line_by_chars(spans: Vec<Span<'static>>, visible_width: usize) -> Vec<Vec<Span<'static>>> {
        let line_len = spans.len();

        // 如果行长度小于等于可见宽度，不需要分割
        if line_len <= visible_width {
            return vec![spans];
        }

        let mut wrapped_lines = Vec::new();
        let mut current_start = 0;

        while current_start < line_len {
            let remaining = line_len - current_start;
            let chunk_size = remaining.min(visible_width);
            let chunk_end = current_start + chunk_size;

            // 提取当前片段
            let chunk: Vec<Span<'static>> = spans[current_start..chunk_end]
                .iter()
                .map(|s| s.clone())
                .collect();

            wrapped_lines.push(chunk);
            current_start = chunk_end;
        }

        wrapped_lines
    }

    /// 将长行分割成多个子行，每行最多 visible_width 个字符
    ///
    /// 返回多个 Line，每个 Line 包含一部分字符
    fn truncate_line_spans(spans: Vec<Span<'static>>, visible_width: usize) -> Vec<Span<'static>> {
        let line_len = spans.len();

        // 如果行长度小于等于可见宽度，不需要分割
        if line_len <= visible_width {
            return spans;
        }

        // 创建新的 spans 数组，包含所有字符（不截断）
        // ratatui 会自动处理换行
        spans
    }

    /// 在已有的字符片段序列上应用光标样式
    fn apply_cursor_to_line(editor: &VimEditor, spans: &mut Vec<Span<'static>>) {
        let col = editor.cursor_col();
        if col < spans.len() {
            let cursor_style = Self::get_cursor_style(editor);
            spans[col] = Span::styled(
                spans[col].content.clone(),
                spans[col].style.patch(cursor_style),
            );
        } else {
            for _ in spans.len()..col {
                spans.push(Span::raw(" "));
            }
            spans.push(Span::styled(" ", Self::get_cursor_style(editor)));
        }
    }

    /// 在指定列位置应用光标样式（用于视觉行中的光标）
    fn apply_cursor_to_line_at_col(spans: &mut Vec<Span<'static>>, col: usize, editor: &VimEditor) {
        if col < spans.len() {
            let cursor_style = Self::get_cursor_style(editor);
            spans[col] = Span::styled(
                spans[col].content.clone(),
                spans[col].style.patch(cursor_style),
            );
        } else {
            for _ in spans.len()..col {
                spans.push(Span::raw(" "));
            }
            spans.push(Span::styled(" ", Self::get_cursor_style(editor)));
        }
    }

    fn get_method_style(method: &str) -> Style {
        THEME.get_method_style(method)
    }

    /// 高亮 URL 中的参数部分
    ///
    /// URL 格式: METHOD /path?param1=value1&param2=value2 HTTP/1.1
    /// 我们需要：
    /// 1. 找到 URL 部分（在方法之后，HTTP 版本之前）
    /// 2. 解析 URL，找到 ? 开始的参数部分
    /// 3. 对参数名和值应用黄色，对 & 应用灰色
    fn highlight_url_params(spans: &mut [Span<'static>]) {
        // 重新构建行内容，便于解析
        let line: String = spans.iter().map(|s| s.content.clone()).collect();

        tracing::debug!("highlight_url_params: line='{}', spans.len={}", line, spans.len());

        // 转换为字符数组，使用字符索引而不是字节索引
        let chars: Vec<char> = line.chars().collect();
        let chars_len = chars.len();

        // 找到第一个空格（方法结束）
        let method_end = match chars.iter().position(|&c| c == ' ') {
            Some(pos) => pos,
            None => {
                tracing::debug!("highlight_url_params: no space found, not a valid request line");
                return;
            }
        };

        // 跳过方法后的空格
        let url_start = match chars[method_end..].iter().position(|&c| c != ' ') {
            Some(offset) => method_end + offset,
            None => {
                tracing::debug!("highlight_url_params: no URL start found");
                return;
            }
        };

        // 找到 URL 结束（HTTP 版本开始）
        let url_end = match chars[url_start..].iter().position(|&c| c == ' ') {
            Some(pos) => url_start + pos,
            None => {
                tracing::debug!("highlight_url_params: no HTTP version found, using line end");
                chars_len
            }
        };

        // 提取 URL
        let url: String = chars[url_start..url_end].iter().collect();
        tracing::debug!("highlight_url_params: url='{}', url_start={}, url_end={}", url, url_start, url_end);

        // 查找参数起始位置
        let (params_start, has_params) = match url.find('?') {
            Some(pos) => {
                tracing::debug!("highlight_url_params: found params at pos {}", pos);
                (url_start + pos + 1, true) // +1 跳过 '?'
            }
            None => {
                tracing::debug!("highlight_url_params: no params found");
                (url_start, false)
            }
        };

        // 高亮 Path 部分（URL 的 ? 之前的部分）为白色
        for j in url_start..params_start.min(spans.len()) {
            spans[j] = Span::styled(spans[j].content.clone(), THEME.http_url_path);
        }
        tracing::debug!("highlight_url_params: highlighted path {}..{}", url_start, params_start);

        if !has_params {
            tracing::debug!("highlight_url_params: no params, done");
            return;
        }

        tracing::debug!("highlight_url_params: params_start={}", params_start);

        // 从参数起始位置开始，逐字符应用高亮
        let mut i = params_start;

        while i < chars_len && i < url_end {
            let c = chars[i];

            // 跳过空白字符
            if c.is_whitespace() {
                i += 1;
                continue;
            }

            // 处理 & 分隔符
            if c == '&' {
                if i < spans.len() {
                    spans[i] = Span::styled(spans[i].content.clone(), THEME.http_url_sep);
                    tracing::debug!("highlight_url_params: highlighted & at {}", i);
                }
                i += 1;
                continue;
            }

            // 处理参数名 (从 & 或 ? 后到 =)
            let param_name_start = i;
            while i < chars_len && i < url_end && chars[i] != '=' && chars[i] != '&' {
                i += 1;
            }

            // 高亮参数名（CYAN）
            for j in param_name_start..i.min(spans.len()) {
                spans[j] = Span::styled(spans[j].content.clone(), THEME.http_url_param_name);
            }
            tracing::debug!("highlight_url_params: highlighted param name {}..{}", param_name_start, i);

            // 如果是 =，跳过
            if i < chars_len && chars[i] == '=' {
                i += 1;
            }

            // 处理参数值（从 = 后到 & 或 URL 结束）
            let param_value_start = i;
            while i < chars_len && i < url_end && chars[i] != '&' {
                i += 1;
            }

            // 高亮参数值（YELLOW）
            for j in param_value_start..i.min(spans.len()) {
                spans[j] = Span::styled(spans[j].content.clone(), THEME.http_url_param_value);
            }
            tracing::debug!("highlight_url_params: highlighted param value {}..{}", param_value_start, i);
        }

        tracing::debug!("highlight_url_params: done");
    }

    /// 检查指定的 span 范围是否是 HTTP 版本号
    fn is_http_version_span(spans: &[Span<'static>], start_col: usize, end_col: usize) -> bool {
        if start_col >= spans.len() || end_col > spans.len() || start_col >= end_col {
            return false;
        }

        // 提取范围内的文本
        let text: String = spans[start_col..end_col.min(spans.len())]
            .iter()
            .map(|s| s.content.clone())
            .collect();

        // 检查是否以 "HTTP/" 开头
        text.starts_with("HTTP/")
    }

    /// 检查指定的 span 范围是否是 HTTP/1.1 版本号
    fn is_http_11_version(spans: &[Span<'static>], start_col: usize, end_col: usize) -> bool {
        if start_col >= spans.len() || end_col > spans.len() || start_col >= end_col {
            return false;
        }

        // 提取范围内的文本
        let text: String = spans[start_col..end_col.min(spans.len())]
            .iter()
            .map(|s| s.content.clone())
            .collect();

        // 检查是否是 "HTTP/1.1"（不区分大小写）
        text.to_uppercase() == "HTTP/1.1"
    }
}

fn style_default() -> Style {
    Style::default().fg(THEME.ansi_white)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::vim_editor::VimEditor;

    fn create_test_editor() -> VimEditor {
        let content = "line 0\nline 1\nline 2\nline 3";
        let mut editor = VimEditor::new();
        editor.load_content(content);
        editor
    }

    #[test]
    fn test_row_col_to_char_index() {
        let editor = create_test_editor();

        assert_eq!(EditorRenderer::row_col_to_char_index(&editor, 0, 0), 0);
        assert_eq!(EditorRenderer::row_col_to_char_index(&editor, 0, 5), 5);
        assert_eq!(EditorRenderer::row_col_to_char_index(&editor, 1, 0), 7);
        assert_eq!(EditorRenderer::row_col_to_char_index(&editor, 1, 3), 10);
        assert_eq!(EditorRenderer::row_col_to_char_index(&editor, 2, 0), 14);
    }
}
