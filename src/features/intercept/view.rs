//! 拦截视图
//!
//! 显示被拦截的请求并允许编辑

use ratatui::{
    layout::{Alignment, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap, Clear},
    Frame,
};
use crossterm::event::{KeyEvent, KeyCode, KeyModifiers};
use anyhow::Result as AnyhowResult;
use std::sync::Arc;

use crate::{
    shared::models::RequestInfo,
    features::proxy::InterceptQueue,
    features::vim_editor::{VimEditor, VimMode, EditorRenderer},
    shared::http_utils::hex,
    shared::http_utils,
    shared::infrastructure::theme::THEME,
    shared::http_utils::renderer::HttpRenderer,
    shared::layout_utils,
    shared::infrastructure::view::View,
};
use tracing;

/// 拦截操作结果
#[derive(Debug, Clone)]
pub enum InterceptResult {
    Forward,
    Drop,
    None,
}

/// 显示模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DisplayMode {
    Http,
    Hex,
}

/// 拦截视图
pub struct InterceptView {
    /// Vim 编辑器
    editor: VimEditor,
    /// 当前拦截的请求
    current_request: Option<crate::features::proxy::InterceptedRequest>,
    /// 内容滚动偏移
    scroll_offset: usize,
    /// 显示帮助
    show_help: bool,
    /// 拦截队列
    intercept_queue: Option<Arc<InterceptQueue>>,
    /// 待处理的操作结果
    pending_result: InterceptResult,
    /// 显示模式
    display_mode: DisplayMode,
    /// 重建的完整 HTTP 请求字节
    reconstructed_request: Vec<u8>,
    /// 请求的 header 部分结束位置
    req_header_end: usize,
    /// Hex 模式下光标位置
    hex_cursor: usize,
}

impl InterceptView {
    /// 创建新的拦截视图
    pub fn new() -> Self {
        Self {
            editor: VimEditor::new(),
            current_request: None,
            scroll_offset: 0,
            show_help: false,
            intercept_queue: None,
            pending_result: InterceptResult::None,
            display_mode: DisplayMode::Http,
            reconstructed_request: Vec::new(),
            req_header_end: 0,
            hex_cursor: 0,
        }
    }

    /// 设置拦截队列
    pub fn set_intercept_queue(&mut self, queue: Arc<InterceptQueue>) {
        self.intercept_queue = Some(queue);
    }

    /// 设置当前请求
    pub fn set_request(&mut self, request: crate::features::proxy::InterceptedRequest) {
        // Reconstruct full HTTP bytes for hex mode
        let entry = &request.entry;
        let query_part = if request.request_info.query_string.is_empty() {
            String::new()
        } else {
            format!("?{}", request.request_info.query_string)
        };
        let request_line = format!("{} {} HTTP/{}\r\n",
            request.request_info.method,
            format!("{}{}", request.request_info.path, query_part),
            entry.http_version);
        let header_bytes = http_utils::build_http_header_bytes(&request.request_info.headers);
        let line_and_headers = format!("{}{}\r\n", request_line, header_bytes);
        self.req_header_end = line_and_headers.len();
        let body = http_utils::decompress_body_from_headers(&request.request_info.body, &request.request_info.headers);
        let mut reconstructed = line_and_headers.into_bytes();
        reconstructed.extend_from_slice(&body);
        self.reconstructed_request = reconstructed;
        self.hex_cursor = 0;
        self.display_mode = DisplayMode::Http;

        let content = Self::format_request_for_edit(&request.request_info);
        self.editor.load_content(&content);
        self.current_request = Some(request);
        self.scroll_offset = 0;
    }

    /// 清除请求
    pub fn clear(&mut self) {
        self.current_request = None;
        self.editor = VimEditor::new();
        self.reconstructed_request = Vec::new();
        self.req_header_end = 0;
        self.hex_cursor = 0;
        self.display_mode = DisplayMode::Http;
    }

    /// 加载队列中的下一个请求（按 seq_id 从小到大）
    pub async fn load_next_request(&mut self) -> bool {
        if let Some(queue) = &self.intercept_queue {
            if let Some(request) = queue.get_next_by_seq_id().await {
                self.set_request(request);
                return true;
            }
        }
        false
    }

    /// 切换帮助
    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }

    /// 格式化请求为可编辑的字符串
    fn format_request_for_edit(req: &RequestInfo) -> String {
        let request_url = if req.query_string.is_empty() {
            req.path.clone()
        } else {
            format!("{}?{}", req.path, req.query_string)
        };
        let body_data = http_utils::decompress_body_from_headers(&req.body, &req.headers);
        HttpRenderer::format_request_for_edit(&req.method, &request_url, &req.headers, &body_data)
    }

    /// 渲染等待状态
    fn render_waiting(&self) -> Vec<Line> {
        vec![
            Line::from(vec![
                Span::styled("INTERCEPT MODE", THEME.highlight.add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
            Line::from(""),
            Line::from(vec![
                Span::styled("No intercepted request", THEME.secondary),
            ]),
            Line::from(""),
            Line::from(""),
            Line::from(vec![
                Span::styled("Press ", THEME.highlight),
                Span::styled("Esc", THEME.shortcut_key),
                Span::styled(" to return", THEME.highlight),
            ]),
            Line::from(vec![
                Span::styled("Press ", THEME.highlight),
                Span::styled("Space", THEME.shortcut_key),
                Span::styled(" + ", THEME.highlight),
                Span::styled("1-7", THEME.shortcut_key),
                Span::styled(" to switch view", THEME.highlight),
            ]),
        ]
    }

    /// 渲染帮助信息
    fn render_help(&self) -> Vec<Line> {
        vec![
            Line::from(vec![
                Span::styled("Vim Shortcuts:", THEME.highlight.add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Movement:", THEME.title),
            ]),
            Line::from("hjkl/↑↓←→  Move  w/b  Word  0/$  Line  gg/G  File"),
            Line::from(""),
            Line::from(vec![
                Span::styled("Edit:", THEME.title),
            ]),
            Line::from("i/a/I/A  Insert  x  Delete  dd  Line  p  Paste"),
            Line::from("s  Substitute  r  Replace  u  Undo"),
            Line::from(""),
            Line::from(vec![
                Span::styled("Select:", THEME.title),
            ]),
            Line::from("v  Select  d  Delete  y  Yank"),
            Line::from(""),
            Line::from(vec![
                Span::styled("Actions:", THEME.title),
            ]),
            Line::from("^F  Forward  ^D  Drop  Esc  Normal"),
        ]
    }

    /// 获取当前操作结果并清除
    pub fn get_result(&mut self) -> InterceptResult {
        std::mem::replace(&mut self.pending_result, InterceptResult::None)
    }

    /// 获取当前请求信息的引用（用于修改后转发）
    pub fn current_request_info(&self) -> Option<crate::shared::models::RequestInfo> {
        self.current_request.as_ref().map(|r| r.request_info.clone())
    }

    /// 获取编辑器内容（可能已被修改）
    pub fn get_editor_content(&self) -> String {
        self.editor.get_content()
    }

    /// 获取当前的 Vim 模式
    pub fn get_mode(&self) -> VimMode {
        self.editor.get_mode()
    }

    /// 检查是否有待处理的操作
    pub fn has_pending_action(&self) -> bool {
        !matches!(self.pending_result, InterceptResult::None)
    }

    /// 切换显示模式
    pub fn toggle_display_mode(&mut self) {
        self.display_mode = match self.display_mode {
            DisplayMode::Http => {
                let (bytes, header_end) =
                    http_utils::rebuild_hex_from_editor(&self.editor.get_content());
                self.req_header_end = header_end;
                self.reconstructed_request = bytes;
                DisplayMode::Hex
            }
            DisplayMode::Hex => DisplayMode::Http,
        };
    }

    /// 终端粘贴文本直接插入编辑器
    pub fn paste_text(&mut self, text: &str) {
        if self.current_request.is_some() && self.display_mode == DisplayMode::Http {
            self.editor.paste_text(text);
        }
    }

    /// Hex 模式下的键盘输入处理（光标导航）
    fn handle_hex_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        let data = &self.reconstructed_request;
        if data.is_empty() {
            return Ok(());
        }
        let max_idx = data.len().saturating_sub(1);
        match event.code {
            KeyCode::Left | KeyCode::Char('h') => {
                self.hex_cursor = self.hex_cursor.saturating_sub(1);
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.hex_cursor = std::cmp::min(self.hex_cursor + 1, max_idx);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.hex_cursor = std::cmp::min(self.hex_cursor + 16, max_idx);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.hex_cursor = self.hex_cursor.saturating_sub(16);
            }
            KeyCode::Home => { self.hex_cursor = 0; }
            KeyCode::End => { self.hex_cursor = max_idx; }
            _ => {}
        }
        Ok(())
    }

    /// 转发当前请求（含编辑器修改的内容）
    pub async fn forward(&mut self) -> AnyhowResult<()> {
        if let (Some(queue), Some(original)) = (&self.intercept_queue, &self.current_request) {
            let content = self.editor.get_content();
            let mut parsed = http_utils::parse_http_content(&content)?;
            // 保留原始请求 ID，确保 History 中更新对应条目
            parsed.id = original.request_info.id.clone();
            queue.forward_modified(parsed).await?;
        }
        self.clear();
        self.load_next_request().await;
        Ok(())
    }

    /// 丢弃当前请求
    pub async fn drop_request(&mut self) -> AnyhowResult<()> {
        if let (Some(queue), Some(request)) = (&self.intercept_queue, &self.current_request) {
            queue.drop_request_data(request).await?;
        }
        self.clear();
        self.load_next_request().await;
        Ok(())
    }

    /// 执行待处理的操作
    pub async fn execute_pending_action(&mut self) -> AnyhowResult<()> {
        match std::mem::replace(&mut self.pending_result, InterceptResult::None) {
            InterceptResult::Forward => {
                self.forward().await?;
            }
            InterceptResult::Drop => {
                self.drop_request().await?;
            }
            InterceptResult::None => {}
        }
        Ok(())
    }
}

impl View for InterceptView {
    fn render(&self, f: &mut Frame, area: Rect) {
        tracing::debug!("InterceptView::render: area={:?} mode={:?}", area, self.editor.get_mode());
        let (content_area, help_area) = layout_utils::split_help_area(area, self.show_help);

        if let Some(_req) = &self.current_request {
            let (editor_area, status_area) = layout_utils::split_status_area(content_area);

            tracing::debug!(
                "InterceptView::render layout: area(render_arg)=h{} content_area=h{} editor_area=h{}",
                area.height, content_area.height, editor_area.height
            );

            match self.display_mode {
                DisplayMode::Http => {
                    // 更新编辑器的视口高度（用于 gt/gc/gb 和 ensure_cursor_in_view）
                    self.editor.set_viewport_height(editor_area.height as usize);
                    self.editor.set_viewport_width(editor_area.width as usize);

                    // 渲染编辑器
                    let editor_lines = EditorRenderer::render_editor(&self.editor);
                    let status_line = EditorRenderer::render_status_line(&self.editor);

                    // 在编辑器区域内渲染带完整边框的内容
                    let editor_paragraph = Paragraph::new(editor_lines)
                        .block(
                            Block::default()
                                .title(vec![
                                    Span::styled(" Intercepted Request ", THEME.title),
                                    Span::styled(format!("({})", self.editor.mode_indicator()), THEME.status_running),
                                ])
                                .borders(Borders::ALL)
                        )
                        .wrap(Wrap { trim: false });

                    f.render_widget(editor_paragraph, editor_area);

                    // 渲染补全弹窗
                    if let Some((popup_rect, popup_lines)) = crate::features::vim_editor::renderer::EditorRenderer::render_completion_popup(&self.editor) {
                        f.render_widget(Clear, popup_rect);
                        let popup_paragraph = Paragraph::new(popup_lines)
                            .block(THEME.popup_block())
                            .wrap(Wrap { trim: false });
                        f.render_widget(popup_paragraph, popup_rect);
                    }

                    // 在状态栏区域渲染 Helix 风格的状态行（无边框）
                    let status_paragraph = Paragraph::new(status_line);
                    f.render_widget(status_paragraph, status_area);
                }
                DisplayMode::Hex => {
                    let block = Block::default()
                        .title(" Intercepted Request [Hex] ")
                        .borders(Borders::ALL);
                    hex::render_hex_panel(
                        f, editor_area,
                        &self.reconstructed_request,
                        self.hex_cursor,
                        self.req_header_end,
                        block,
                    );
                    let status_paragraph = Paragraph::new(Line::from(vec![
                        Span::styled(" HEX ", THEME.status_running),
                    ]));
                    f.render_widget(status_paragraph, status_area);
                }
            }
        } else {
            // 等待状态
            let lines = self.render_waiting();
            let paragraph = Paragraph::new(lines)
                .block(
                    Block::default()
                        .title(" Intercept ")
                        .title_style(THEME.title)
                        .borders(Borders::ALL)
                )
                .alignment(Alignment::Center)
                .wrap(Wrap { trim: true });

            f.render_widget(paragraph, content_area);
        }

        // 帮助面板
        if let Some(help_area) = help_area {
            let help_lines = self.render_help();
            let help_paragraph = Paragraph::new(help_lines)
                .block(
                    Block::default()
                        .title(" Vim Help ")
                        .borders(Borders::ALL)
                )
                .wrap(Wrap { trim: true });

            f.render_widget(help_paragraph, help_area);
        }
        tracing::debug!("InterceptView::render exit");
    }

    fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        tracing::debug!("InterceptView::handle_input: code={:?} mod={:?}", event.code, event.modifiers);
        let ctrl_pressed = event.modifiers.contains(KeyModifiers::CONTROL);
        match (event.code, ctrl_pressed) {
            // Ctrl+F: 转发请求
            (KeyCode::Char('f'), true) => {
                tracing::debug!("InterceptView: Ctrl+F -> Forward");
                self.pending_result = InterceptResult::Forward;
            }
            // Ctrl+D: 丢弃请求
            (KeyCode::Char('d'), true) => {
                tracing::debug!("InterceptView: Ctrl+D -> Drop");
                self.pending_result = InterceptResult::Drop;
            }
            _ => {
                if self.display_mode == DisplayMode::Hex {
                    return self.handle_hex_input(event);
                }
                // 其他按键传递给 Vim 编辑器（包括完整的 shift 信息）
                if self.current_request.is_some() {
                    self.editor.handle_key_event(event);
                }
            }
        }
        Ok(())
    }

    fn name(&self) -> &str {
        "Intercept"
    }
}
