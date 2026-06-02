//! 详情视图
//!
//! 显示 HTTP 请求/响应的详细信息

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};
use crossterm::event::{KeyEvent, KeyCode, KeyModifiers};
use anyhow::Result as AnyhowResult;

use crate::{
    shared::models::HistoryEntry,
    shared::DisplayMode,
    features::history::HistoryService,
    features::vim_editor::{VimEditor, VimMode},
    shared::http_utils,
    shared::http_utils::hex,
    shared::infrastructure::theme::THEME,
    shared::infrastructure::view::{View, PanelFocus},
    shared::http_utils::renderer::HttpRenderer,
    shared::layout_utils,
    features::vim_editor::EditorRenderer,
};
use tracing;
use std::sync::Arc;

use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

/// 详情视图
pub struct DetailsView {
    /// 历史记录服务
    history_service: Arc<dyn HistoryService>,
    /// 当前显示的条目
    entry: Option<HistoryEntry>,
    /// 最大序列ID
    max_seq_id: usize,
    /// 焦点面板
    focus: PanelFocus,
    /// 请求面板只读 VimEditor
    request_editor: VimEditor,
    /// 响应面板只读 VimEditor
    response_editor: VimEditor,
    /// 面板内部可见高度（用于翻页计算）
    panel_inner_height: AtomicUsize,
    /// 显示模式
    display_mode: DisplayMode,
    /// 是否全屏显示当前焦点面板
    fullscreen: bool,
    /// 请求页面索引（用于切换到Replay）
    pub pending_replay: bool,
    /// 待切换到上一个数据包
    pub pending_prev_entry: bool,
    /// 待切换到下一个数据包
    pub pending_next_entry: bool,
    /// 条目 ID 缓存（用于从 HistoryView 切换时自动加载）
    cached_entry_id: Option<String>,
    /// 解压后的请求体
    decompressed_request_body: Vec<u8>,
    /// 解压后的响应体
    decompressed_response_body: Vec<u8>,
    /// 重建的完整 HTTP 请求字节（request line + headers + body）
    reconstructed_request: Vec<u8>,
    /// 重建的完整 HTTP 响应字节（status line + headers + body）
    reconstructed_response: Vec<u8>,
    /// 请求的 header 部分结束位置（header bytes = [0..req_header_end)）
    req_header_end: usize,
    /// 响应的 header 部分结束位置
    resp_header_end: usize,
    /// Hex 模式下请求光标位置（字节索引，指向 reconstructed_request）
    hex_cursor_req: usize,
    /// Hex 模式下响应光标位置（字节索引，指向 reconstructed_response）
    hex_cursor_resp: usize,
}

impl DetailsView {
    /// 创建新的详情视图
    pub fn new(history_service: Arc<dyn HistoryService>) -> Self {
        let request_editor = VimEditor::new_read_only();
        let response_editor = VimEditor::new_read_only();
        Self {
            history_service,
            entry: None,
            max_seq_id: 0,
            focus: PanelFocus::None,
            request_editor,
            response_editor,
            panel_inner_height: AtomicUsize::new(0),
            display_mode: DisplayMode::Http,
            fullscreen: false,
            pending_replay: false,
            pending_prev_entry: false,
            pending_next_entry: false,
            cached_entry_id: None,
            decompressed_request_body: Vec::new(),
            decompressed_response_body: Vec::new(),
            reconstructed_request: Vec::new(),
            reconstructed_response: Vec::new(),
            req_header_end: 0,
            resp_header_end: 0,
            hex_cursor_req: 0,
            hex_cursor_resp: 0,
        }
    }

    /// 设置当前条目
    pub async fn set_entry(&mut self, entry: HistoryEntry) -> AnyhowResult<()> {
        self.cached_entry_id = Some(entry.id.clone());
        self.update_max_seq_id().await?;

        // 并行解压请求和响应体（CPU 密集型，使用 spawn_blocking）
        let req_body = entry.request_body.clone();
        let req_headers = entry.request_headers.clone();
        let resp_body = entry.response_body.clone();
        let resp_headers = entry.response_headers.clone();

        let (request_res, response_res) = tokio::join!(
            tokio::task::spawn_blocking(move || {
                http_utils::decompress_body_from_headers(&req_body, &req_headers)
            }),
            tokio::task::spawn_blocking(move || {
                http_utils::decompress_body_from_headers(&resp_body, &resp_headers)
            }),
        );

        let request_body_data = request_res.unwrap_or_default();
        let response_body_data = response_res.unwrap_or_default();

        let query_part = if entry.query_string.is_empty() {
            String::new()
        } else {
            format!("?{}", entry.query_string)
        };
        let request_text = HttpRenderer::format_request_for_edit(
            &entry.method,
            &format!("{}{}", entry.path, query_part),
            &entry.request_headers,
            &request_body_data,
        );
        self.request_editor.load_content(&request_text);

        let response_text = HttpRenderer::format_response_for_display(
            entry.status.unwrap_or(0),
            &entry.response_headers,
            &response_body_data,
        );
        self.response_editor.load_content(&response_text);

        // 保存解压后的 body 用于 Hex 模式显示
        self.decompressed_request_body = request_body_data;
        self.decompressed_response_body = response_body_data;
        self.hex_cursor_req = 0;
        self.hex_cursor_resp = 0;

        // 重建完整 HTTP 请求字节（用于 Hex 模式显示完整数据包）
        let (req_bytes, req_end) = http_utils::build_http_request_bytes(
            &entry.method, &entry.path, &entry.query_string, &entry.http_version,
            &entry.request_headers, &self.decompressed_request_body,
        );
        self.reconstructed_request = req_bytes;
        self.req_header_end = req_end;

        // 重建完整 HTTP 响应字节
        let status = entry.status.unwrap_or(0);
        let status_text = HttpRenderer::get_status_text(status);
        let (resp_bytes, resp_end) = http_utils::build_http_response_bytes(
            status, &status_text, &entry.http_version,
            &entry.response_headers, &self.decompressed_response_body,
        );
        self.reconstructed_response = resp_bytes;
        self.resp_header_end = resp_end;

        // Helix 风格：同步高亮在 load_content 中完成，无需异步预计算
        tracing::debug!("set_entry: HTTP syntax highlighting completed synchronously");

        self.entry = Some(entry);
        self.focus = PanelFocus::None;
        self.panel_inner_height.store(0, Ordering::Relaxed);
        self.display_mode = DisplayMode::Http;
        self.fullscreen = false;

        Ok(())
    }

    /// 判断当前是否正在显示指定 ID 的条目
    pub fn is_displaying(&self, id: &str) -> bool {
        self.entry.as_ref().map_or(false, |e| e.id == id)
    }

    /// 更新当前已有条目（不重置显示状态）
    pub async fn update_entry(&mut self, entry: HistoryEntry) -> AnyhowResult<()> {
        self.cached_entry_id = Some(entry.id.clone());
        self.update_max_seq_id().await?;

        let req_body = entry.request_body.clone();
        let req_headers = entry.request_headers.clone();
        let resp_body = entry.response_body.clone();
        let resp_headers = entry.response_headers.clone();

        let (request_res, response_res) = tokio::join!(
            tokio::task::spawn_blocking(move || {
                http_utils::decompress_body_from_headers(&req_body, &req_headers)
            }),
            tokio::task::spawn_blocking(move || {
                http_utils::decompress_body_from_headers(&resp_body, &resp_headers)
            }),
        );

        let request_body_data = request_res.unwrap_or_default();
        let response_body_data = response_res.unwrap_or_default();

        let query_part = if entry.query_string.is_empty() {
            String::new()
        } else {
            format!("?{}", entry.query_string)
        };
        let request_text = HttpRenderer::format_request_for_edit(
            &entry.method,
            &format!("{}{}", entry.path, query_part),
            &entry.request_headers,
            &request_body_data,
        );
        self.request_editor.load_content(&request_text);

        let response_text = HttpRenderer::format_response_for_display(
            entry.status.unwrap_or(0),
            &entry.response_headers,
            &response_body_data,
        );
        self.response_editor.load_content(&response_text);

        self.decompressed_request_body = request_body_data;
        self.decompressed_response_body = response_body_data;

        let (req_bytes, req_end) = http_utils::build_http_request_bytes(
            &entry.method, &entry.path, &entry.query_string, &entry.http_version,
            &entry.request_headers, &self.decompressed_request_body,
        );
        self.reconstructed_request = req_bytes;
        self.req_header_end = req_end;

        let status = entry.status.unwrap_or(0);
        let status_text = HttpRenderer::get_status_text(status);
        let (resp_bytes, resp_end) = http_utils::build_http_response_bytes(
            status, &status_text, &entry.http_version,
            &entry.response_headers, &self.decompressed_response_body,
        );
        self.reconstructed_response = resp_bytes;
        self.resp_header_end = resp_end;

        self.entry = Some(entry);

        Ok(())
    }

    /// 获取当前条目
    pub fn get_entry(&self) -> Option<&HistoryEntry> {
        self.entry.as_ref()
    }

    /// 异步切换到上一个数据包
    pub async fn switch_to_prev_entry(&mut self) -> AnyhowResult<()> {
        if let Some(current_entry) = &self.entry {
            let target_seq_id = current_entry.seq_id.saturating_sub(1);
            if target_seq_id == 0 {
                return Ok(());
            }

            let entries = self.history_service.list().await?;
            for entry in entries {
                if entry.seq_id == target_seq_id {
                    self.set_entry(entry).await?;
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// 异步切换到下一个数据包
    pub async fn switch_to_next_entry(&mut self) -> AnyhowResult<()> {
        if let Some(current_entry) = &self.entry {
            let target_seq_id = current_entry.seq_id + 1;
            if target_seq_id > self.max_seq_id {
                return Ok(());
            }

            let entries = self.history_service.list().await?;
            for entry in entries {
                if entry.seq_id == target_seq_id {
                    self.set_entry(entry).await?;
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// 异步更新最大序列ID
    pub async fn update_max_seq_id(&mut self) -> AnyhowResult<()> {
        let len = self.history_service.len().await?;
        self.max_seq_id = len;
        Ok(())
    }

    /// 处理待切换操作
    pub async fn process_pending_switch(&mut self) -> AnyhowResult<()> {
        if self.pending_prev_entry {
            self.switch_to_prev_entry().await?;
            self.pending_prev_entry = false;
        }
        if self.pending_next_entry {
            self.switch_to_next_entry().await?;
            self.pending_next_entry = false;
        }
        Ok(())
    }

    /// 切换全屏模式
    pub fn toggle_fullscreen(&mut self) {
        if self.focus != PanelFocus::None {
            self.fullscreen = !self.fullscreen;
        }
    }

    /// 切换显示模式
    pub fn toggle_display_mode(&mut self) {
        self.display_mode = match self.display_mode {
            DisplayMode::Http => DisplayMode::Hex,
            DisplayMode::Hex => DisplayMode::Http,
        };
    }

    /// 当前焦点对应的 hex 数据（完整 HTTP 数据包）
    fn active_hex_data(&self) -> &[u8] {
        match self.focus {
            PanelFocus::Request => &self.reconstructed_request,
            PanelFocus::Response => &self.reconstructed_response,
            PanelFocus::None => &[],
        }
    }

    fn active_hex_cursor_mut(&mut self) -> &mut usize {
        match self.focus {
            PanelFocus::Request => &mut self.hex_cursor_req,
            PanelFocus::Response => &mut self.hex_cursor_resp,
            PanelFocus::None => panic!("no focus in hex mode"),
        }
    }

    /// Hex 模式下的键盘输入处理（光标导航）
    fn handle_hex_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        if self.focus == PanelFocus::None {
            return Ok(());
        }

        let data = self.active_hex_data();
        if data.is_empty() {
            return Ok(());
        }
        let max_idx = data.len().saturating_sub(1);

        match event.code {
            KeyCode::Left | KeyCode::Char('h') => {
                let cursor = self.active_hex_cursor_mut();
                *cursor = cursor.saturating_sub(1);
            }
            KeyCode::Right | KeyCode::Char('l') => {
                let cursor = self.active_hex_cursor_mut();
                *cursor = std::cmp::min(*cursor + 1, max_idx);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let cursor = self.active_hex_cursor_mut();
                *cursor = std::cmp::min(*cursor + 16, max_idx);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                let cursor = self.active_hex_cursor_mut();
                *cursor = cursor.saturating_sub(16);
            }
            KeyCode::Home => {
                let cursor = self.active_hex_cursor_mut();
                *cursor = 0;
            }
            KeyCode::End => {
                let cursor = self.active_hex_cursor_mut();
                *cursor = max_idx;
            }
            _ => {}
        }
        Ok(())
    }

    /// 切换焦点面板
    pub fn get_mode(&self) -> VimMode {
        match self.focus {
            PanelFocus::Request => self.request_editor.get_mode(),
            PanelFocus::Response => self.response_editor.get_mode(),
            PanelFocus::None => VimMode::Normal,
        }
    }

    fn focus_left(&mut self) {
        self.focus = PanelFocus::Request;
    }

    fn focus_right(&mut self) {
        self.focus = PanelFocus::Response;
    }

    fn focused_editor(&mut self) -> Option<&mut VimEditor> {
        match self.focus {
            PanelFocus::Request => Some(&mut self.request_editor),
            PanelFocus::Response => Some(&mut self.response_editor),
            PanelFocus::None => None,
        }
    }

}

impl View for DetailsView {
    fn render(&self, f: &mut Frame, area: Rect) {
        if let Some(entry) = &self.entry {
            let (editor_area, status_area) = layout_utils::split_status_area(area);

            let mode_str = match self.display_mode {
                DisplayMode::Http => "VIEW",
                DisplayMode::Hex => "Hex",
            };

            if self.fullscreen && self.focus != PanelFocus::None {
                let panel_area = editor_area;
                self.panel_inner_height.store((panel_area.height.saturating_sub(2)) as usize, Ordering::Relaxed);

                match self.focus {
                    PanelFocus::Request => {
                        match self.display_mode {
                            DisplayMode::Http => {
                                let title = Line::from(vec![
                                    Span::styled(" Request ", THEME.title),
                                    Span::styled(self.request_editor.mode_indicator().to_string(), THEME.status_running),
                                    Span::styled(format!(" ({}/{}) ", entry.seq_id, self.max_seq_id), THEME.title),
                                ]);
                                EditorRenderer::render_panel(f, &self.request_editor, panel_area, title, THEME.title, THEME.term_border_focus);
                            }
                            DisplayMode::Hex => {
                                let block = Block::default()
                                    .title(format!(" Request [{}] ({}/{}) ", mode_str, entry.seq_id, self.max_seq_id))
                                    .title_style(THEME.title)
                                    .border_style(THEME.term_border_focus)
                                    .borders(Borders::ALL);
                                hex::render_hex_panel(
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
                                let title = Line::from(vec![
                                    Span::styled(" Response ", THEME.title),
                                    Span::styled(self.response_editor.mode_indicator().to_string(), THEME.status_running),
                                    Span::styled(format!(" ({}/{}) ", entry.seq_id, self.max_seq_id), THEME.title),
                                ]);
                                EditorRenderer::render_panel(f, &self.response_editor, panel_area, title, THEME.title, THEME.term_border_focus);
                            }
                            DisplayMode::Hex => {
                                let block = Block::default()
                                    .title(format!(" Response [{}] ({}/{}) ", mode_str, entry.seq_id, self.max_seq_id))
                                    .title_style(THEME.title)
                                    .border_style(THEME.term_border_focus)
                                    .borders(Borders::ALL);
                                hex::render_hex_panel(
                                    f, panel_area,
                                    &self.reconstructed_response,
                                    self.hex_cursor_resp,
                                    self.resp_header_end,
                                    block,
                                );
                            }
                        };
                    }
                    PanelFocus::None => {
                        unreachable!()
                    }
                }
            } else {
                let chunks = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
                    .split(editor_area);

                self.panel_inner_height.store((chunks[0].height.saturating_sub(2)) as usize, Ordering::Relaxed);

                let request_border = if self.focus == PanelFocus::Request {
                    THEME.term_border_focus
                } else {
                    THEME.term_border_blur
                };

                match self.display_mode {
                    DisplayMode::Http => {
                        let title = Line::from(vec![
                            Span::styled(" Request ", THEME.title),
                            Span::styled(self.request_editor.mode_indicator().to_string(), THEME.status_running),
                            Span::styled(format!(" ({}/{}) ", entry.seq_id, self.max_seq_id), THEME.title),
                        ]);
                        EditorRenderer::render_panel(f, &self.request_editor, chunks[0], title, THEME.title, request_border);
                    }
                    DisplayMode::Hex => {
                        let block = Block::default()
                            .title(format!(" Request [{}] ({}/{}) ", mode_str, entry.seq_id, self.max_seq_id))
                            .title_style(THEME.title)
                            .border_style(request_border)
                            .borders(Borders::ALL);
                        hex::render_hex_panel(
                            f, chunks[0],
                            &self.reconstructed_request,
                            self.hex_cursor_req,
                            self.req_header_end,
                            block,
                        );
                    }
                };

                let response_border = if self.focus == PanelFocus::Response {
                    THEME.term_border_focus
                } else {
                    THEME.term_border_blur
                };

                match self.display_mode {
                    DisplayMode::Http => {
                        let title = Line::from(vec![
                            Span::styled(" Response ", THEME.title),
                            Span::styled(self.response_editor.mode_indicator().to_string(), THEME.status_running),
                            Span::styled(format!(" ({}/{}) ", entry.seq_id, self.max_seq_id), THEME.title),
                        ]);
                        EditorRenderer::render_panel(f, &self.response_editor, chunks[1], title, THEME.title, response_border);
                    }
                    DisplayMode::Hex => {
                        let block = Block::default()
                            .title(format!(" Response [{}] ({}/{}) ", mode_str, entry.seq_id, self.max_seq_id))
                            .title_style(THEME.title)
                            .border_style(response_border)
                            .borders(Borders::ALL);
                        hex::render_hex_panel(
                            f, chunks[1],
                            &self.reconstructed_response,
                            self.hex_cursor_resp,
                            self.resp_header_end,
                            block,
                        );
                    }
                };
            }

            // 状态栏（Helix 风格）
            let active_editor = match self.focus {
                PanelFocus::Request | PanelFocus::None => &self.request_editor,
                PanelFocus::Response => &self.response_editor,
            };
            let status_line = EditorRenderer::render_status_line(active_editor);
            let status_paragraph = Paragraph::new(status_line);
            f.render_widget(status_paragraph, status_area);
        } else {
            crate::shared::empty_state::render_empty_view(
                f, area, " Details ", THEME.border,
                "No entry selected",
                &[
                    ("^H/^L", " to focus panels"),
                    ("Space+r", " to send to Replay"),
                    ("Space+s", " to toggle Hex/HTTP"),
                    ("Space+?", " to show help"),
                ],
            );
        }
    }

    fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        tracing::debug!("DetailsView::handle_input: code={:?} mod={:?}", event.code, event.modifiers);
        if self.entry.is_none() {
            tracing::debug!("DetailsView::handle_input: no entry, returning early");
            return Ok(());
        }

        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        let code = event.code;

        match (code, ctrl) {
            (KeyCode::Char('h'), true) => {
                self.focus_left();
                return Ok(());
            }
            (KeyCode::Char('l'), true) => {
                self.focus_right();
                return Ok(());
            }
            (KeyCode::Char('-'), true) => {
                self.pending_prev_entry = true;
                return Ok(());
            }
            (KeyCode::Char('='), true) => {
                self.pending_next_entry = true;
                return Ok(());
            }
            _ => {}
        }

        if self.display_mode == DisplayMode::Hex {
            return self.handle_hex_input(event);
        }

        if self.focus == PanelFocus::None && !self.fullscreen {
            return Ok(());
        }

        if let Some(editor) = self.focused_editor() {
            editor.handle_key_event(event);
        }

        Ok(())
    }

    fn name(&self) -> &str {
        "Details"
    }

    fn help_entries(&self) -> Vec<(String, String)> {
        vec![
            ("^H/^L".into(),  "Focus left/right panel".into()),
            ("^-/^=".into(),  "Prev/Next entry".into()),
            ("↑/↓".into(),    "Scroll".into()),
            ("Space+s".into(),"Toggle Hex/HTTP".into()),
            ("Space+r".into(),"Send to Replay".into()),
        ]
    }
}
