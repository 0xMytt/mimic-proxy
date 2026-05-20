//! 重放视图
//!
//! 编辑并重放之前捕获的HTTP请求，使用Vim编辑器编辑请求

use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap, Clear},
    Frame,
};
use crossterm::event::{KeyEvent, KeyCode, KeyModifiers};
use anyhow::Result as AnyhowResult;
use std::sync::Arc;

use crate::{
    models::{HistoryEntry, ResponseInfo},
    services::ProxyService,
    features::vim_editor::{VimEditor, VimMode, EditorRenderer},
    shared::{http_utils, hex_viewer},
    shared::infrastructure::theme::THEME,
    shared::infrastructure::view::{View, PanelFocus},
    presentation::views::{HttpRenderer, layout_utils},
};
use tracing;

/// 显示模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    Http,
    Hex,
}

/// 重放状态
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayState {
    /// 编辑中
    Editing,
    /// 发送中
    Sending,
    /// 已完成
    Completed,
    /// 错误
    Error(String),
}

/// 重放视图
pub struct ReplayView {
    /// Vim 编辑器
    pub editor: VimEditor,
    /// 响应只读 VimEditor
    response_editor: VimEditor,
    /// 面板焦点
    focus: PanelFocus,
    /// 当前条目
    entry: Option<HistoryEntry>,
    /// 响应信息（重放后的响应）
    response_info: Option<ResponseInfo>,
    /// 重放状态
    state: ReplayState,
    /// 显示帮助
    show_help: bool,
    /// 是否需要发送请求
    pending_send: bool,
    /// 是否全屏显示请求编辑面板
    fullscreen: bool,
    /// 显示模式
    display_mode: DisplayMode,
    /// 重建的完整 HTTP 请求字节
    reconstructed_request: Vec<u8>,
    /// 重建的完整 HTTP 响应字节
    reconstructed_response: Vec<u8>,
    /// 请求的 header 部分结束位置
    req_header_end: usize,
    /// 响应的 header 部分结束位置
    resp_header_end: usize,
    /// Hex 模式下请求光标位置
    hex_cursor_req: usize,
    /// Hex 模式下响应光标位置
    hex_cursor_resp: usize,
}

impl ReplayView {
    /// 创建新的重放视图
    pub fn new() -> Self {
        let response_editor = VimEditor::new_read_only();
        Self {
            editor: VimEditor::new(),
            response_editor,
            focus: PanelFocus::Request,
            entry: None,
            response_info: None,
            state: ReplayState::Editing,
            show_help: false,
            pending_send: false,
            fullscreen: false,
            display_mode: DisplayMode::Http,
            reconstructed_request: Vec::new(),
            reconstructed_response: Vec::new(),
            req_header_end: 0,
            resp_header_end: 0,
            hex_cursor_req: 0,
            hex_cursor_resp: 0,
        }
    }

    /// 设置条目（从Details视图跳转时调用）
    pub fn set_entry(&mut self, entry: HistoryEntry) {
        let content = Self::format_request_for_edit(&entry);
        self.editor.load_content(&content);
        self.response_editor.load_content("");

        // Reconstruct request bytes for hex mode
        let query_part = if entry.query_string.is_empty() {
            String::new()
        } else {
            format!("?{}", entry.query_string)
        };
        let request_line = format!("{} {} HTTP/{}\r\n", entry.method, format!("{}{}", entry.path, query_part), entry.http_version);
        let req_header_bytes = http_utils::build_http_header_bytes(&entry.request_headers);
        let req_line_and_headers = format!("{}{}\r\n", request_line, req_header_bytes);
        self.req_header_end = req_line_and_headers.len();
        let req_body = http_utils::decompress_body_from_headers(&entry.request_body, &entry.request_headers);
        let mut req_reconstructed = req_line_and_headers.into_bytes();
        req_reconstructed.extend_from_slice(&req_body);
        self.reconstructed_request = req_reconstructed;

        // Reconstruct response bytes for hex mode
        let status = entry.status.unwrap_or(0);
        let resp_line = format!("HTTP/{} {} Unknown\r\n", entry.http_version, status);
        let resp_header_bytes = http_utils::build_http_header_bytes(&entry.response_headers);
        let resp_line_and_headers = format!("{}{}\r\n", resp_line, resp_header_bytes);
        self.resp_header_end = resp_line_and_headers.len();
        let resp_body = http_utils::decompress_body_from_headers(&entry.response_body, &entry.response_headers);
        let mut resp_reconstructed = resp_line_and_headers.into_bytes();
        resp_reconstructed.extend_from_slice(&resp_body);
        self.reconstructed_response = resp_reconstructed;

        self.hex_cursor_req = 0;
        self.hex_cursor_resp = 0;
        self.display_mode = DisplayMode::Http;

        self.entry = Some(entry);
        self.response_info = None;
        self.state = ReplayState::Editing;
        self.pending_send = false;
    }

    /// 从编辑器内容重建请求 hex 数据
    fn rebuild_request_hex_from_editor(&mut self) {
        let (bytes, header_end) = http_utils::rebuild_hex_from_editor(&self.editor.get_content());
        self.req_header_end = header_end;
        self.reconstructed_request = bytes;
    }

    /// 切换显示模式
    pub fn toggle_display_mode(&mut self) {
        self.display_mode = match self.display_mode {
            DisplayMode::Http => {
                self.rebuild_request_hex_from_editor();
                DisplayMode::Hex
            }
            DisplayMode::Hex => DisplayMode::Http,
        };
    }

    /// 终端粘贴文本直接插入当前焦点编辑器
    pub fn paste_text(&mut self, text: &str) {
        if self.entry.is_some() && self.display_mode == DisplayMode::Http {
            match self.focus {
                PanelFocus::Request => self.editor.paste_text(text),
                PanelFocus::Response => self.response_editor.paste_text(text),
                PanelFocus::None => {}
            }
        }
    }

    /// 清除
    pub fn clear(&mut self) {
        self.entry = None;
        self.editor = VimEditor::new();
        self.response_editor = VimEditor::new_read_only();
        self.response_info = None;
        self.state = ReplayState::Editing;
        self.pending_send = false;
        self.reconstructed_request = Vec::new();
        self.reconstructed_response = Vec::new();
        self.req_header_end = 0;
        self.resp_header_end = 0;
        self.hex_cursor_req = 0;
        self.hex_cursor_resp = 0;
        self.display_mode = DisplayMode::Http;
    }

    /// 切换帮助
    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }

    /// 切换全屏（单列）模式
    pub fn toggle_fullscreen(&mut self) {
        self.fullscreen = !self.fullscreen;
    }

    /// 格式化请求为可编辑的字符串
    fn format_request_for_edit(entry: &HistoryEntry) -> String {
        let query_part = if entry.query_string.is_empty() {
            String::new()
        } else {
            format!("?{}", entry.query_string)
        };
        let request_url = format!("{}{}", entry.path, query_part);

        let body_data = http_utils::decompress_body_from_headers(
            &entry.request_body, &entry.request_headers,
        );
        HttpRenderer::format_request_for_edit(&entry.method, &request_url, &entry.request_headers, &body_data)
    }

    /// 发送请求（异步方法，需要在TuiApp中调用）
    pub async fn send_request(&mut self, proxy_service: Arc<dyn ProxyService>) {
        if self.entry.is_none() {
            return;
        }

        let content = self.editor.get_content();
        let request_info = match http_utils::parse_http_content(&content) {
            Ok(info) => info,
            Err(e) => {
                self.state = ReplayState::Error(format!("Parse error: {}", e));
                return;
            }
        };

        self.state = ReplayState::Sending;

        match proxy_service.forward_request(request_info).await {
            Ok(response) => {
                let body_data = http_utils::decompress_body_from_headers(
                    &response.body, &response.headers,
                );
                let response_text = HttpRenderer::format_response_for_display(
                    response.status,
                    &response.headers,
                    &body_data,
                );
                self.response_editor.load_content(&response_text);
                // Rebuild response bytes for hex mode after replay
                if let Some(ref entry) = self.entry {
                    let resp_line = format!("HTTP/{} {} Unknown\r\n", entry.http_version, response.status);
                    let resp_header_bytes = http_utils::build_http_header_bytes(&response.headers);
                    let resp_line_and_headers = format!("{}{}\r\n", resp_line, resp_header_bytes);
                    self.resp_header_end = resp_line_and_headers.len();
                    let mut resp_reconstructed = resp_line_and_headers.into_bytes();
                    resp_reconstructed.extend_from_slice(&body_data);
                    self.reconstructed_response = resp_reconstructed;
                    self.hex_cursor_resp = 0;
                }
                self.response_info = Some(response);
                self.state = ReplayState::Completed;
            }
            Err(e) => {
                self.state = ReplayState::Error(format!("{}", e));
            }
        }
    }

    /// 检查是否有待处理的发送请求
    pub fn has_pending_send(&self) -> bool {
        self.pending_send
    }

    /// 清除待处理标记
    pub fn clear_pending_send(&mut self) {
        self.pending_send = false;
    }

    /// 获取当前的 Vim 模式
    pub fn get_mode(&self) -> VimMode {
        self.editor.get_mode()
    }

    /// 渲染帮助信息
    fn render_help(&self) -> Vec<Line> {
        vec![
            Line::from(vec![
                Span::styled("Replay Shortcuts:", THEME.highlight.add_modifier(Modifier::BOLD)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("[Ctrl+F]", THEME.shortcut_key),
                Span::raw(" Send request    "),
                Span::styled("[Esc]", THEME.shortcut_key),
                Span::raw(" Return to Details"),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("[↑↓]", THEME.shortcut_key),
                Span::raw(" Scroll          "),
                Span::styled("[?]", THEME.shortcut_key),
                Span::raw(" Toggle help"),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Vim editing is enabled", THEME.secondary),
            ]),
        ]
    }

    /// 渲染空状态
    fn render_empty(&self) -> Vec<Line> {
        vec![
            Line::from(""),
            Line::from(""),
            Line::from(vec![
                Span::styled("No entry to replay", THEME.highlight),
            ]),
            Line::from(""),
            Line::from(""),
            Line::from(vec![
                Span::styled("Press ", THEME.border),
                Span::styled("r", THEME.shortcut_key),
                Span::styled(" in History/Details view to replay", THEME.border),
            ]),
        ]
    }

    fn handle_hex_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        if self.focus == PanelFocus::None {
            return Ok(());
        }
        let (data, cursor) = match self.focus {
            PanelFocus::Request => (&self.reconstructed_request, &mut self.hex_cursor_req),
            PanelFocus::Response => (&self.reconstructed_response, &mut self.hex_cursor_resp),
            PanelFocus::None => return Ok(()),
        };
        if data.is_empty() {
            return Ok(());
        }
        let max_idx = data.len().saturating_sub(1);
        match event.code {
            KeyCode::Left | KeyCode::Char('h') => { *cursor = cursor.saturating_sub(1); }
            KeyCode::Right | KeyCode::Char('l') => { *cursor = std::cmp::min(*cursor + 1, max_idx); }
            KeyCode::Down | KeyCode::Char('j') => { *cursor = std::cmp::min(*cursor + 16, max_idx); }
            KeyCode::Up | KeyCode::Char('k') => { *cursor = cursor.saturating_sub(16); }
            KeyCode::Home => { *cursor = 0; }
            KeyCode::End => { *cursor = max_idx; }
            _ => {}
        }
        Ok(())
    }

}

impl View for ReplayView {
    fn render(&self, f: &mut Frame, area: Rect) {
        tracing::debug!("ReplayView::render enter");
        let (content_area, help_area) = layout_utils::split_help_area(area, self.show_help);

        if self.entry.is_some() {
            let (editor_area, status_area) = layout_utils::split_status_area(content_area);

            if self.fullscreen {
                let panel_area = editor_area;
                match self.focus {
                    PanelFocus::Request | PanelFocus::None => {
                        match self.display_mode {
                            DisplayMode::Http => {
                                self.editor.set_viewport_size(panel_area.width as usize, panel_area.height as usize);
                                let editor_lines = EditorRenderer::render_editor(&self.editor);
                                let mode_indicator = format!(" {} ", self.editor.mode_indicator());
                                let paragraph = Paragraph::new(editor_lines)
                                    .block(Block::default()
                                        .title(vec![
                                            Span::styled(" Request ", THEME.title),
                                            Span::styled(mode_indicator, THEME.status_running),
                                        ])
                                        .title_style(Style::default())
                                        .border_style(THEME.term_border_focus)
                                        .borders(Borders::ALL))
                                    .wrap(Wrap { trim: false });
                                f.render_widget(paragraph, panel_area);

                                // 渲染补全弹窗
                                if let Some((popup_rect, popup_lines)) = crate::features::vim_editor::renderer::EditorRenderer::render_completion_popup(&self.editor) {
                                    f.render_widget(Clear, popup_rect);
                                    let popup_paragraph = Paragraph::new(popup_lines)
                                        .block(THEME.popup_block())
                                        .wrap(Wrap { trim: false });
                                    f.render_widget(popup_paragraph, popup_rect);
                                }
                            }
                            DisplayMode::Hex => {
                                let block = Block::default()
                                    .title(" Request [Hex] ")
                                    .title_style(THEME.title)
                                    .border_style(THEME.term_border_focus)
                                    .borders(Borders::ALL);
                                hex_viewer::render_hex_panel(
                                    f, panel_area,
                                    &self.reconstructed_request,
                                    self.hex_cursor_req,
                                    self.req_header_end,
                                    block,
                                );
                            }
                        };
                    }
                    PanelFocus::Response => {
                        match self.display_mode {
                            DisplayMode::Http => {
                                self.response_editor.set_viewport_size(panel_area.width as usize, panel_area.height as usize);
                                let response_lines = if self.response_info.is_some() {
                                    EditorRenderer::render_editor(&self.response_editor)
                                } else {
                                    vec![
                                        Line::from(""),
                                        Line::from(""),
                                        Line::from(vec![
                                            Span::styled("Press ", THEME.highlight),
                                            Span::styled("Ctrl+F", THEME.shortcut_key),
                                            Span::styled(" to send request", THEME.highlight),
                                        ]),
                                        Line::from(vec![
                                            Span::styled("Press ", THEME.highlight),
                                            Span::styled("Space", THEME.shortcut_key),
                                            Span::styled(" + ", THEME.highlight),
                                            Span::styled("1-7", THEME.shortcut_key),
                                            Span::styled(" to switch view", THEME.highlight),
                                        ]),
                                    ]
                                };
                                let response_mode = format!(" {} ", self.response_editor.mode_indicator());
                                let paragraph = Paragraph::new(response_lines)
                                    .block(Block::default()
                                        .title(vec![
                                            Span::styled(" Response ", THEME.title),
                                            Span::styled(response_mode, THEME.status_running),
                                        ])
                                        .title_style(Style::default())
                                        .border_style(THEME.term_border_focus)
                                        .borders(Borders::ALL))
                                    .wrap(Wrap { trim: false });
                                f.render_widget(paragraph, panel_area);
                            }
                            DisplayMode::Hex => {
                                if self.response_info.is_some() {
                                    let block = Block::default()
                                        .title(" Response [Hex] ")
                                        .title_style(THEME.title)
                                        .border_style(THEME.term_border_focus)
                                        .borders(Borders::ALL);
                                    hex_viewer::render_hex_panel(
                                        f, panel_area,
                                        &self.reconstructed_response,
                                        self.hex_cursor_resp,
                                        self.resp_header_end,
                                        block,
                                    );
                                } else {
                                    let response_lines = vec![
                                        Line::from(""),
                                        Line::from(""),
                                        Line::from(vec![
                                            Span::styled("Press ", THEME.highlight),
                                            Span::styled("Ctrl+F", THEME.shortcut_key),
                                            Span::styled(" to send request", THEME.highlight),
                                        ]),
                                        Line::from(vec![
                                            Span::styled("Press ", THEME.highlight),
                                            Span::styled("Space", THEME.shortcut_key),
                                            Span::styled(" + ", THEME.highlight),
                                            Span::styled("1-7", THEME.shortcut_key),
                                            Span::styled(" to switch view", THEME.highlight),
                                        ]),
                                    ];
                                    let paragraph = Paragraph::new(response_lines)
                                        .block(Block::default()
                                            .title(" Response [Hex] ")
                                            .title_style(THEME.title)
                                            .border_style(THEME.term_border_focus)
                                            .borders(Borders::ALL));
                                    f.render_widget(paragraph, panel_area);
                                }
                            }
                        };
                    }
                }
            } else {
                // 双列布局
                let chunks = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(50), Constraint::Percentage(50)].as_ref())
                    .split(editor_area);

                // 左侧：请求（使用Vim编辑器）
                let request_border = if self.focus == PanelFocus::Request {
                    THEME.term_border_focus
                } else {
                    THEME.term_border_blur
                };

                match self.display_mode {
                    DisplayMode::Http => {
                        self.editor.set_viewport_size(chunks[0].width as usize, chunks[0].height as usize);
                        let editor_lines = EditorRenderer::render_editor(&self.editor);
                        let mode_indicator = format!(" {} ", self.editor.mode_indicator());

                        let request_paragraph = Paragraph::new(editor_lines)
                            .block(
                                Block::default()
                                    .title(vec![
                                        Span::styled(" Request ", THEME.title),
                                        Span::styled(mode_indicator, THEME.status_running),
                                    ])
                                    .title_style(Style::default())
                                    .border_style(request_border)
                                    .borders(Borders::ALL)
                            )
                            .wrap(Wrap { trim: false });

                        f.render_widget(request_paragraph, chunks[0]);

                        // 渲染补全弹窗
                        if let Some((popup_rect, popup_lines)) = crate::features::vim_editor::renderer::EditorRenderer::render_completion_popup(&self.editor) {
                            f.render_widget(Clear, popup_rect);
                            let popup_paragraph = Paragraph::new(popup_lines)
                                .block(Block::default()
                                    .borders(Borders::ALL)
                                    .border_style(THEME.popup_border))
                                .wrap(Wrap { trim: false });
                            f.render_widget(popup_paragraph, popup_rect);
                        }
                    }
                    DisplayMode::Hex => {
                        let block = Block::default()
                            .title(" Request [Hex] ")
                            .title_style(THEME.title)
                            .border_style(request_border)
                            .borders(Borders::ALL);
                        hex_viewer::render_hex_panel(
                            f, chunks[0],
                            &self.reconstructed_request,
                            self.hex_cursor_req,
                            self.req_header_end,
                            block,
                        );
                    }
                };

                // 右侧：响应（使用只读 VimEditor）
                let status_text = match self.state {
                    ReplayState::Editing => "",
                    ReplayState::Sending => " [Sending...]",
                    ReplayState::Completed => " [Done]",
                    ReplayState::Error(ref e) => &format!(" [Error: {}]", e),
                };

                let response_border = if self.focus == PanelFocus::Response {
                    THEME.term_border_focus
                } else {
                    THEME.term_border_blur
                };

                match self.display_mode {
                    DisplayMode::Http => {
                        self.response_editor.set_viewport_size(chunks[1].width as usize, chunks[1].height as usize);
                        let response_lines = if self.response_info.is_some() {
                            EditorRenderer::render_editor(&self.response_editor)
                        } else {
                            vec![
                                Line::from(""),
                                Line::from(""),
                                Line::from(vec![
                                    Span::styled("Press ", THEME.highlight),
                                    Span::styled("Ctrl+F", THEME.shortcut_key),
                                    Span::styled(" to send request", THEME.highlight),
                                ]),
                                Line::from(vec![
                                    Span::styled("Press ", THEME.highlight),
                                    Span::styled("Space", THEME.shortcut_key),
                                    Span::styled(" + ", THEME.highlight),
                                    Span::styled("1-7", THEME.shortcut_key),
                                    Span::styled(" to switch view", THEME.highlight),
                                ]),
                            ]
                        };

                        let response_mode = format!(" {} ", self.response_editor.mode_indicator());
                        let response_paragraph = Paragraph::new(response_lines)
                            .block(
                                Block::default()
                                    .title(vec![
                                        Span::styled(" Response ", THEME.title),
                                        Span::styled(response_mode, THEME.status_running),
                                        Span::styled(status_text.to_string(), THEME.title),
                                    ])
                                    .title_style(Style::default())
                                    .border_style(response_border)
                                    .borders(Borders::ALL)
                            )
                            .wrap(Wrap { trim: false });

                        f.render_widget(response_paragraph, chunks[1]);
                    }
                    DisplayMode::Hex => {
                        if self.response_info.is_some() {
                            let block = Block::default()
                                .title(format!(" Response [Hex]{}", status_text))
                                .title_style(THEME.title)
                                .border_style(response_border)
                                .borders(Borders::ALL);
                            hex_viewer::render_hex_panel(
                                f, chunks[1],
                                &self.reconstructed_response,
                                self.hex_cursor_resp,
                                self.resp_header_end,
                                block,
                            );
                        } else {
                            let response_lines = vec![
                                Line::from(""),
                                Line::from(""),
                                Line::from(vec![
                                    Span::styled("Press ", THEME.highlight),
                                    Span::styled("Ctrl+F", THEME.shortcut_key),
                                    Span::styled(" to send request", THEME.highlight),
                                ]),
                                Line::from(vec![
                                    Span::styled("Press ", THEME.highlight),
                                    Span::styled("Space", THEME.shortcut_key),
                                    Span::styled(" + ", THEME.highlight),
                                    Span::styled("1-7", THEME.shortcut_key),
                                    Span::styled(" to switch view", THEME.highlight),
                                ]),
                            ];
                            let paragraph = Paragraph::new(response_lines)
                                .block(Block::default()
                                    .title(format!(" Response [Hex]{}", status_text))
                                    .title_style(THEME.title)
                                    .border_style(response_border)
                                    .borders(Borders::ALL));
                            f.render_widget(paragraph, chunks[1]);
                        }
                    }
                };
            }

            let active_editor = match self.focus {
                PanelFocus::Request | PanelFocus::None => &self.editor,
                PanelFocus::Response => &self.response_editor,
            };
            let status_line = EditorRenderer::render_status_line(active_editor);
            let status_paragraph = Paragraph::new(status_line);
            f.render_widget(status_paragraph, status_area);

        } else {
            // 空状态
            let lines = self.render_empty();
            let paragraph = Paragraph::new(lines)
                .block(
                    Block::default()
                        .title(" Replay ")
                        .title_style(THEME.title)
                        .border_style(THEME.border)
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
                        .title(" Help ")
                        .borders(Borders::ALL)
                )
                .wrap(Wrap { trim: true });

            f.render_widget(help_paragraph, help_area);
        }
        tracing::debug!("ReplayView::render exit");
    }

    fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        tracing::debug!("ReplayView::handle_input: code={:?} mod={:?} mode={:?}", event.code, event.modifiers, self.editor.get_mode());
        let ctrl_pressed = event.modifiers.contains(KeyModifiers::CONTROL);

        match (event.code, ctrl_pressed) {
            // Ctrl+F: 发送请求（与Intercept模块保持一致）
            (KeyCode::Char('f'), true) => {
                if self.entry.is_some() {
                    self.pending_send = true;
                }
            }
            // Ctrl+H/Ctrl+L: 切换左右面板焦点
            (KeyCode::Char('h'), true) => {
                self.focus = PanelFocus::Request;
            }
            (KeyCode::Char('l'), true) => {
                self.focus = PanelFocus::Response;
            }
            // 上下滚动（同步滚动请求和响应面板）
            (KeyCode::Down, false) | (KeyCode::Up, false) => {
                if self.entry.is_some() && self.display_mode == DisplayMode::Http {
                    self.editor.handle_key_event(event);
                    self.response_editor.handle_key_event(event);
                }
            }
            _ => {
                if self.entry.is_some() && self.display_mode == DisplayMode::Http {
                    match self.focus {
                        PanelFocus::Request => self.editor.handle_key_event(event),
                        PanelFocus::Response => self.response_editor.handle_key_event(event),
                        PanelFocus::None => {}
                    }
                }
            }
        }

        if self.display_mode == DisplayMode::Hex {
            return self.handle_hex_input(event);
        }

        Ok(())
    }

    fn name(&self) -> &str {
        "Replay"
    }
}
