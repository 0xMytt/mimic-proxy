use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;
use crate::shared::infrastructure::theme::THEME;
use crate::features::vim_editor::VimEditor;
use crate::features::vim_editor::VimMode;
use crate::features::vim_editor::syntax::syntax_http::HttpSyntax;
use tracing;

/// 语义节点：tree-sitter 捕获的 header 区域内节点，保留 byte 空间坐标
struct HeaderHighlightNode {
    start_byte: usize,
    end_byte: usize,
    style: Style,
}

/// 高亮索引转样式（基于 inline query 的实际捕获顺序）
///
/// 对应 syntax_http.rs:241-291 中的 inline query：
///   0: @function.method       → vim_method       (GET/POST)
///   1: @constant              → http_header       (header name + http_version)
///   2: @punctuation.delimiter → value             (":")
///   3: @string                → string            (header value + status_text)
///   4: @variable              → value             (variable name)
///   5: @operator              → value             ("=")
///   6: @keyword               → constant          ("@")
///   7: @string.special.url    → http_url          (URL)
///   8: @number                → number            (status_code)
///   9: @punctuation.bracket   → value             ("{{"/"}}")
///   10: @string.special.path  → string            (external body path)
///   11: @comment              → comment           (comment/separator)
///   rest:                     → style_default()
fn capture_index_to_style(idx: u32) -> Style {
    match idx {
        0 => THEME.vim_method,
        1 => THEME.http_header,
        2 => THEME.value,
        3 => THEME.string,
        4 => THEME.value,
        5 => THEME.value,
        6 => THEME.constant,
        7 => THEME.http_url,
        8 => THEME.number,
        9 => THEME.value,
        10 => THEME.string,
        11 => THEME.comment,
        _ => style_default(),
    }
}

/// 从 tree-sitter 捕获中收集 header 区域的语义节点（byte 空间）
///
/// 替代旧的 `GraphemeStyleProvider::build_header_events`，不再做 byte→char_idx 转换。
/// 复用 `HttpSyntax::highlight_iter` 的匹配结果，避免直接访问私有字段。
fn collect_header_highlight_nodes(syntax: &HttpSyntax, source: &str) -> Vec<HeaderHighlightNode> {
    let raw_events = syntax.highlight_iter(source);
    let mut nodes = Vec::with_capacity(raw_events.len());

    for e in &raw_events {
        // 跳过跨行 node（HTTP header 不允许 folding，RFC 7230）
        if e.start < source.len() && e.end <= source.len() && source[e.start..e.end].contains("\r\n") {
            continue;
        }

        let mut style = capture_index_to_style(e.highlight);

        // 特殊处理 HTTP/1.1
        if e.start < source.len() && e.end <= source.len() && &source[e.start..e.end] == "HTTP/1.1" {
            style = THEME.http_version_11;
        }

        nodes.push(HeaderHighlightNode { start_byte: e.start, end_byte: e.end, style });
    }

    nodes.sort_by_key(|n| n.start_byte);
    merge_adjacent_nodes(&mut nodes);
    nodes
}

/// 合并相邻且样式相同的节点
fn merge_adjacent_nodes(nodes: &mut Vec<HeaderHighlightNode>) {
    if nodes.is_empty() { return; }
    let mut i = 0;
    while i + 1 < nodes.len() {
        if nodes[i].end_byte == nodes[i + 1].start_byte && nodes[i].style == nodes[i + 1].style {
            nodes[i].end_byte = nodes[i + 1].end_byte;
            nodes.remove(i + 1);
        } else {
            i += 1;
        }
    }
}

/// 计算 \r\n 空间下每行的 byte 起始偏移
fn compute_line_byte_offsets(source: &str) -> Vec<usize> {
    let mut offsets = Vec::new();
    let mut offset = 0usize;
    for line in source.split("\r\n") {
        offsets.push(offset);
        offset += line.len() + 2; // +2 for \r\n
    }
    offsets
}

/// 为一行 header 文本构建逐字符样式数组（从语义节点直接填充，无坐标转换）
fn build_header_line_styles(
    line_text: &str,
    line_byte_start: usize,
    nodes: &[HeaderHighlightNode],
) -> Vec<Style> {
    let char_count = line_text.chars().count();
    let mut styles = vec![style_default(); char_count];

    for node in nodes {
        let col_start = node.start_byte.saturating_sub(line_byte_start);
        let col_end = node.end_byte.saturating_sub(line_byte_start);
        if col_start < char_count {
            let end = col_end.min(char_count);
            for col in col_start..end {
                styles[col] = node.style;
            }
        }
    }

    styles
}

pub struct EditorRenderer;

impl EditorRenderer {
    /// 语义节点渲染循环：从 tree-sitter 节点直接切片原文，消除坐标转换
    pub fn render_grapheme_editor(editor: &VimEditor) -> Vec<Line<'static>> {
        tracing::debug!("EditorRenderer::render_grapheme_editor enter");
        let mut lines = Vec::new();

        let vh = editor.viewport_height();
        let visible_text_height = vh.saturating_sub(2).max(1);
        let vw = editor.viewport_width();
        let visible_text_width = vw.saturating_sub(2).max(10);
        let scroll_visual_row = editor.scroll_row();

        tracing::debug!("render_grapheme_editor: viewport={}x{}, scroll_visual_row={}, visible_width={}",
            vw, vh, scroll_visual_row, visible_text_width);

        let (start_real_row, _visual_offset) = editor.visual_to_real_row(scroll_visual_row);

        let mut current_real_row = start_real_row;
        let mut rendered_visual_lines = 0;
        let mut real_lines_to_render = Vec::new();
        while rendered_visual_lines < visible_text_height && current_real_row < editor.content.len_lines() {
            real_lines_to_render.push(current_real_row);
            rendered_visual_lines += editor.visual_line_count_for_row(current_real_row);
            current_real_row += 1;
        }

        let visible_start = start_real_row;
        let visible_end = current_real_row;

        tracing::debug!("render_grapheme_editor: visible real lines {}..{} (visual_lines: {})",
            visible_start, visible_end, rendered_visual_lines);

        let source = editor.get_content();
        let split_lines: Vec<&str> = source.split("\r\n").collect();
        let line_byte_offsets = compute_line_byte_offsets(&source);
        let content_width = editor.content_display_width();

        // Semantic: collect header highlight nodes from tree-sitter (byte space, no coordinate conversion)
        let header_nodes = editor.http_syntax()
            .filter(|s| s.is_valid())
            .map(|s| collect_header_highlight_nodes(s, &source))
            .unwrap_or_default();

        // Render each visible real line
        for &row in &real_lines_to_render {
            if row >= split_lines.len() { break; }
            let line_text = split_lines[row];
            let line_byte_start = line_byte_offsets[row];

            // Build per-character styles using semantic node approach
            let line_styles = build_header_line_styles(line_text, line_byte_start, &header_nodes);

            let mut spans: Vec<Span<'static>> = line_text.chars().enumerate()
                .map(|(col, ch)| Span::styled(ch.to_string(), line_styles[col]))
                .collect();

            // URL param highlighting on line 0
            if row == 0 {
                Self::highlight_url_params(&mut spans);
            }

            // Apply modifiers (jump labels, selection, search) — skips cursor
            Self::apply_span_modifiers(editor, row, &mut spans);

            // Expand tabs
            for span in &mut spans {
                if span.content.contains('\t') {
                    let expanded: String = span.content.replace('\t', "    ");
                    span.content = std::borrow::Cow::Owned(expanded);
                }
            }

            // Wrap long lines
            let wrapped_lines = Self::wrap_long_line_by_chars(spans, content_width);
            let wrapped_lines_count = wrapped_lines.len();

            // Add line break markers + cursor
            for (line_idx, mut wrapped_spans) in wrapped_lines.into_iter().enumerate() {
                let is_last_visual_line = line_idx == wrapped_lines_count - 1;

                if is_last_visual_line {
                    if line_text.is_empty() {
                        wrapped_spans.push(Span::styled("↩↩", THEME.marker));
                    } else {
                        wrapped_spans.push(Span::styled(" ↩", THEME.marker));
                    }
                }

                if row == editor.cursor_row() {
                    let cursor_col = editor.cursor_col();
                    let visual_line_for_cursor = cursor_col / content_width.max(1);
                    if line_idx == visual_line_for_cursor {
                        let col_in_visual_line = cursor_col % content_width;
                        Self::apply_cursor_to_line_at_col(&mut wrapped_spans, col_in_visual_line, editor);
                    }
                }

                lines.push(Line::from(wrapped_spans));
            }
        }

        // Handle empty viewport
        if lines.is_empty() {
            let mut spans = Vec::new();
            spans.push(Span::styled("↩", THEME.marker));
            if editor.cursor_row() == 0 {
                Self::apply_cursor_to_line(editor, &mut spans);
            }
            lines.push(Line::from(spans));
        }

        tracing::debug!("EditorRenderer::render_grapheme_editor exit: lines={}", lines.len());
        lines
    }

    /// 渲染编辑器内容（带 Tree-sitter HTTP 语法高亮 + Body 高亮）
    pub fn render_editor(editor: &VimEditor) -> Vec<Line<'static>> {
        // 使用 grapheme 坐标系统的渲染
        Self::render_grapheme_editor(editor)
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



    /// 渲染编辑器面板（set_viewport_size → render_editor → Paragraph → render_widget）
    pub fn render_panel(
        f: &mut Frame<'_>,
        editor: &VimEditor,
        area: Rect,
        title: Line<'static>,
        title_style: Style,
        border_style: Style,
    ) {
        editor.set_viewport_size(area.width as usize, area.height as usize);
        let lines = Self::render_editor(editor);
        let paragraph = Paragraph::new(lines)
            .block(
                Block::default()
                    .title(title)
                    .title_style(title_style)
                    .border_style(border_style)
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: false });
        f.render_widget(paragraph, area);
    }

    /// 渲染自定义文本面板（不经过编辑器，直接显示提供的行内容）
    pub fn render_panel_lines(
        f: &mut Frame<'_>,
        lines: Vec<Line<'static>>,
        area: Rect,
        title: Line<'static>,
        title_style: Style,
        border_style: Style,
    ) {
        let paragraph = Paragraph::new(lines)
            .block(
                Block::default()
                    .title(title)
                    .title_style(title_style)
                    .border_style(border_style)
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: false });
        f.render_widget(paragraph, area);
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

    /// 将行列坐标转换为字符索引（基于 Rope 行内字符数）
    fn row_col_to_char_index(editor: &VimEditor, row: usize, col: usize) -> usize {
        let mut char_idx = 0;
        for r in 0..row.min(editor.content.len_lines()) {
            char_idx += editor.get_line_len(r) + 1; // +1 换行分隔符
        }
        if row < editor.content.len_lines() {
            char_idx += col.min(editor.get_line_len(row));
        }
        char_idx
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

    /// 在已有的字符片段序列上应用光标样式
    fn apply_cursor_to_line(editor: &VimEditor, spans: &mut Vec<Span<'static>>) {
        let col = editor.cursor_col();
        let cursor_style = Self::get_cursor_style(editor);
        if col < spans.len() {
            spans[col] = Span::styled(
                spans[col].content.clone(),
                spans[col].style.patch(cursor_style),
            );
        } else {
            for _ in spans.len()..col {
                spans.push(Span::raw(" "));
            }
            spans.push(Span::styled(" ", cursor_style));
        }
    }

    /// 在指定列位置应用光标样式（用于视觉行中的光标）
    fn apply_cursor_to_line_at_col(spans: &mut Vec<Span<'static>>, col: usize, editor: &VimEditor) {
        let cursor_style = Self::get_cursor_style(editor);
        if col < spans.len() {
            spans[col] = Span::styled(
                spans[col].content.clone(),
                spans[col].style.patch(cursor_style),
            );
        } else {
            for _ in spans.len()..col {
                spans.push(Span::raw(" "));
            }
            spans.push(Span::styled(" ", cursor_style));
        }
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

    /// 测试 HTTP 语法高亮的完整渲染管线
    #[test]
    fn test_http_highlight_rendering() {
        let http_req = "GET /api/test HTTP/1.1\r\nHost: example.com\r\nUser-Agent: test\r\n\r\n";
        let mut editor = VimEditor::new();
        editor.load_content(http_req);
        editor.set_viewport_size(120, 40);
        editor.set_cursor_position(3, 0); // 移开光标，避免覆盖 (0,0) 的样式

        // 验证 http_syntax 已成功创建
        let syntax = editor.http_syntax();
        assert!(syntax.is_some(), "HttpSyntax should be created");
        assert!(syntax.unwrap().is_valid(), "HttpSyntax should be valid");

        // 验证 highlight_iter 产生事件
        let content = editor.get_content();
        let events = syntax.unwrap().highlight_iter(&content);
        assert!(!events.is_empty(), "Should have highlight events");

        // 打印事件详情
        for e in &events {
            let text = if e.start < content.len() && e.end <= content.len() {
                &content[e.start..e.end]
            } else {
                "[OOB]"
            };
            eprintln!("  idx={}, byte_range={:?}, text={:?}", e.highlight, (e.start, e.end), text);
        }

        // 验证渲染输出
        let lines = EditorRenderer::render_editor(&editor);
        assert!(!lines.is_empty(), "Should render at least one line");

        // 第一行应该是 "GET /api/test HTTP/1.1"
        let first_line: Vec<String> = lines[0].spans.iter()
            .map(|s| s.content.to_string())
            .collect();
        let first_text: String = first_line.concat();
        eprintln!("first line text: {:?}", first_text);
        assert!(first_text.contains("GET"), "First line should contain method");

        // 验证样式：GET 应该是绿色（THEME.vim_method）
        if let Some(get_span) = lines[0].spans.first() {
            let fg = get_span.style.fg;
            eprintln!("GET span style: fg={:?}, content={:?}", fg, get_span.content);
            assert_eq!(fg, THEME.vim_method.fg, "GET should use THEME.vim_method color");
        }

        // 验证 HTTP/1.1 有自定义样式（THEME.http_version_11 = RED）
        let first_line_text: String = lines[0].spans.iter()
            .map(|s| s.content.as_ref())
            .collect();
        let http_version_start = first_line_text.find("HTTP/").unwrap_or(0);
        if http_version_start > 0 && http_version_start < lines[0].spans.len() {
            let version_span = &lines[0].spans[http_version_start];
            let fg = version_span.style.fg;
            eprintln!("HTTP/1.1 span style: fg={:?}", fg);
            // HTTP/1.1 应该使用 THEME.http_version_11 (RED)
            assert_eq!(fg, THEME.http_version_11.fg, "HTTP/1.1 should use THEME.http_version_11");
        }

        // 验证 header 名称 "Host:" 有样式
        let line1_text: String = lines[1].spans.iter()
            .map(|s| s.content.as_ref())
            .collect();
        eprintln!("header line: {:?}", line1_text);
        assert!(line1_text.contains("Host"), "Line 1 should contain Host header");

        // 验证 header 名称 span 是蓝色（THEME.http_header）
        if lines.len() > 1 {
            for span in &lines[1].spans {
                if span.content.contains("Host") {
                    eprintln!("Host span style: fg={:?}", span.style.fg);
                    assert_eq!(span.style.fg, THEME.http_header.fg, "Host header should use THEME.http_header");
                    break;
                }
            }
        }
    }

    /// 测试不包含 body 的 HTTP 响应渲染
    #[test]
    fn test_http_response_rendering() {
        let http_resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\n";
        let mut editor = VimEditor::new();
        editor.load_content(http_resp);
        editor.set_viewport_size(120, 40);

        let lines = EditorRenderer::render_editor(&editor);
        assert!(!lines.is_empty(), "Should render at least one line");

        let line0: String = lines[0].spans.iter()
            .map(|s| s.content.as_ref())
            .collect();
        eprintln!("response line 0: {:?}", line0);
        assert!(line0.contains("HTTP/1.1"), "First line should contain HTTP version");
        assert!(line0.contains("200"), "First line should contain status code");
        assert!(line0.contains("OK"), "First line should contain status text");
    }

    /// 测试带 body 的 HTTP 响应渲染
    #[test]
    fn test_http_body_rendering() {
        let http_resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"status\":\"ok\"}";
        let mut editor = VimEditor::new();
        editor.load_content(http_resp);
        editor.set_viewport_size(120, 40);

        let lines = EditorRenderer::render_editor(&editor);

        // 验证 body 行被渲染
        let last_line: String = lines.last().unwrap().spans.iter()
            .map(|s| s.content.as_ref())
            .collect();
        eprintln!("body line: {:?}", last_line);
        assert!(last_line.contains("status"), "Body line should contain JSON");
    }

    /// 测试 HTTP 语法高亮中捕获索引映射的正确性
    #[test]
    fn test_capture_index_mapping() {
        // @number (status_code) → THEME.number (ORANGE)
        let style_8 = capture_index_to_style(8);
        assert_eq!(style_8.fg, THEME.number.fg,
            "Capture index 8 (@number/status_code) should use THEME.number");

        // @punctuation.bracket → THEME.value (TEXT)
        let style_9 = capture_index_to_style(9);
        assert_eq!(style_9.fg, THEME.value.fg,
            "Capture index 9 (@punctuation.bracket) should use THEME.value");
    }
}
