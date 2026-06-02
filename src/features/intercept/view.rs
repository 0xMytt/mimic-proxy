//! 拦截视图
//!
//! 显示被拦截的请求并允许编辑

use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap, Clear},
    Frame,
};
use crossterm::event::{KeyEvent, KeyCode, KeyModifiers};
use anyhow::Result as AnyhowResult;
use std::sync::Arc;

use crate::{
    shared::models::RequestInfo,
    shared::DisplayMode,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterceptResult {
    Forward,
    Drop,
    None,
}

/// 拦截视图
pub struct InterceptView {
    /// Vim 编辑器
    editor: VimEditor,
    /// 当前拦截的请求
    current_request: Option<crate::features::proxy::InterceptedRequest>,
    /// 内容滚动偏移
    scroll_offset: usize,
    /// 显示模式
    display_mode: DisplayMode,
    /// 拦截队列
    intercept_queue: Option<Arc<InterceptQueue>>,
    /// 待处理的操作结果
    pending_result: InterceptResult,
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
        let method = &request.request_info.method;
        let path = &request.request_info.path;
        let query_string = &request.request_info.query_string;
        let http_version = &request.entry.http_version;
        let headers = &request.request_info.headers;
        let body = http_utils::decompress_body_from_headers(&request.request_info.body, headers);
        let (bytes, header_end) = http_utils::build_http_request_bytes(
            method, path, query_string, http_version, headers, &body,
        );
        self.reconstructed_request = bytes;
        self.req_header_end = header_end;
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

        if let Some(_req) = &self.current_request {
            let (editor_area, status_area) = layout_utils::split_status_area(area);

            tracing::debug!(
                "InterceptView::render layout: area(render_arg)=h{} editor_area=h{}",
                area.height, editor_area.height
            );

            match self.display_mode {
                DisplayMode::Http => {
                    let status_line = EditorRenderer::render_status_line(&self.editor);

                    let title = Line::from(vec![
                        Span::styled(" Request ", THEME.title),
                        Span::styled(self.editor.mode_indicator().to_string(), THEME.status_running),
                        Span::raw(" "),
                    ]);
                    EditorRenderer::render_panel(f, &self.editor, editor_area, title, THEME.title, THEME.term_border_focus);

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
                        .title(" Request [Hex] ")
                        .title_style(THEME.title)
                        .border_style(THEME.term_border_focus)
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
            crate::shared::empty_state::render_empty_view(
                f, area, " Intercept ", THEME.border,
                "No intercepted request",
                &[
                    ("Space+i", " to toggle intercept"),
                    ("^F", " to forward request"),
                    ("^D", " to drop request"),
                    ("Space+s", " to toggle Hex/HTTP"),
                    ("Space+?", " to show help"),
                ],
            );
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

    fn help_entries(&self) -> Vec<(String, String)> {
        use crate::features::vim_editor::VimMode;
        let mode_entries = match self.editor.get_mode() {
            VimMode::Normal => vec![
                ("hjkl/←↓↑→".into(), "Move cursor".into()),
                ("w/b".into(),        "Word move".into()),
                ("g h/l".into(),      "Line start/end".into()),
                ("g f/e".into(),      "File start/end".into()),
                ("i/a/I/A".into(),    "Insert mode".into()),
                ("d".into(),          "Delete char/sel".into()),
                ("c".into(),          "Change/Substitute".into()),
                ("p/P".into(),        "Paste after/before".into()),
                ("u/U".into(),        "Undo/Redo".into()),
                ("v".into(),          "Visual select".into()),
                ("y".into(),          "Yank".into()),
                ("o/O".into(),        "Open line below/above".into()),
            ],
            VimMode::Insert => vec![
                ("Esc".into(),   "Normal mode".into()),
            ],
            VimMode::Select => vec![
                ("d".into(),     "Delete sel".into()),
                ("y".into(),     "Yank".into()),
                ("Esc".into(),   "Normal mode".into()),
            ],
            _ => vec![],
        };
        let mut base = vec![
            ("^F".into(),     "Forward".into()),
            ("^D".into(),     "Drop".into()),
        ];
        base.extend(mode_entries);
        base
    }
}
