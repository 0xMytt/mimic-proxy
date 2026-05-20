//! 历史记录视图
//!
//! 显示 HTTP 请求历史记录列表

use ratatui::{
    layout::{Alignment, Constraint, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap},
    Frame,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::Arc;
use std::collections::HashSet;
use anyhow::Result as AnyhowResult;
use chrono::{DateTime, Local};

use crate::{
    models::HistoryEntry,
    features::history::HistoryService,
    shared::http_utils,
    shared::infrastructure::theme::THEME,
    presentation::views::HttpRenderer,
    shared::infrastructure::view::View,
    shared::infrastructure::line_input::{LineInput, LineEditMode},
};
use tracing;

/// 筛选模态框状态
struct FilterModal {
    /// 当前页：0=文本筛选页，1=Checkbox筛选页
    current_page: usize,
    /// 当前行索引（用于导航）
    cursor_row: usize,
    /// 当前行中的当前项索引（用于 Checkbox 导航）
    cursor_item: usize,

    // 第一页：文本筛选（使用 LineInput）
    text_filter: LineInput,
    host_filter: LineInput,
    params_filter: LineInput,
    size_min: LineInput,
    size_max: LineInput,
    /// 当前活动的输入字段（0=text, 1=host, 2=params, 3=size_min, 4=size_max）
    active_field: usize,

    // 第二页：Checkbox 筛选
    /// 选中的 HTTP 方法
    selected_methods: HashSet<String>,
    /// 选中的状态码范围
    selected_status_ranges: HashSet<String>,
    /// 是否过滤静态资源（默认 false，不过滤）
    filter_static_resources: bool,
}

impl FilterModal {
    /// HTTP 方法选项
    fn method_options() -> Vec<&'static str> {
        vec!["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS", "TRACE", "CONNECT"]
    }

    /// 状态码范围选项
    fn status_range_options() -> Vec<&'static str> {
        vec!["2xx", "3xx", "4xx", "5xx"]
    }

    /// 检查 URL 是否是静态资源
    fn is_static_resource(url: &str) -> bool {
        let path = if let Ok(uri) = url.parse::<hyper::Uri>() {
            uri.path().to_lowercase()
        } else {
            url.to_lowercase()
        };

        const STATIC_EXTENSIONS: &[&str] = &[
            ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".ico", ".svg", ".webp",
            ".woff", ".woff2", ".ttf", ".otf", ".eot",
            ".js", ".mjs",
            ".css",
            ".mp4", ".mp3", ".wav", ".avi", ".mov", ".wmv", ".flv", ".swf",
        ];

        STATIC_EXTENSIONS.iter().any(|ext| path.ends_with(ext))
    }

    fn new() -> Self {
        Self {
            current_page: 0,
            cursor_row: 0,
            cursor_item: 0,
            text_filter: LineInput::filter(),
            host_filter: LineInput::filter(),
            params_filter: LineInput::filter(),
            size_min: LineInput::filter(),
            size_max: LineInput::filter(),
            active_field: 0,
            selected_methods: HashSet::new(),
            selected_status_ranges: HashSet::new(),
            filter_static_resources: false,  // 默认不过滤
        }
    }

    /// 获取当前活动的 line_input
    fn get_active_input(&mut self) -> &mut LineInput {
        match self.active_field {
            0 => &mut self.text_filter,
            1 => &mut self.host_filter,
            2 => &mut self.params_filter,
            3 => &mut self.size_min,
            4 => &mut self.size_max,
            _ => &mut self.text_filter,
        }
    }

    /// 使用 Ctrl+j/k 在行之间切换，Ctrl+h/l 在 Size 字段的 min/max 之间切换
    /// j: 向下移动到下一行
    /// k: 向上移动到上一行
    /// h: 在 Size 字段内向左移动（Max -> Min）
    /// l: 在 Size 字段内向右移动（Min -> Max）
    fn navigate_fields(&mut self, direction: char) {
        match direction {
            'j' => {
                // 向下移动到下一行
                if self.cursor_row < 3 {
                    self.cursor_row += 1;
                    self.cursor_item = 0;
                }
                // 更新 active_field
                self.active_field = match self.cursor_row {
                    0 => 0, // Search
                    1 => 1, // Host
                    2 => 2, // Params
                    3 => 3, // Size Min (默认)
                    _ => self.active_field,
                };
            }
            'k' => {
                // 向上移动到上一行
                if self.cursor_row > 0 {
                    self.cursor_row -= 1;
                    self.cursor_item = 0;
                }
                // 更新 active_field
                self.active_field = match self.cursor_row {
                    0 => 0, // Search
                    1 => 1, // Host
                    2 => 2, // Params
                    3 => 3, // Size Min (默认)
                    _ => self.active_field,
                };
            }
            'h' => {
                // 在 Size 字段内向左移动（Max -> Min）
                if self.cursor_row == 3 && self.cursor_item > 0 {
                    self.cursor_item -= 1;
                    self.active_field = 3; // Size Min
                }
            }
            'l' => {
                // 在 Size 字段内向右移动（Min -> Max）
                if self.cursor_row == 3 && self.cursor_item < 1 {
                    self.cursor_item += 1;
                    self.active_field = 4; // Size Max
                }
            }
            _ => {}
        }
    }

    /// 解析大小字符串（支持单位：B/KB/MB/GB，大小写不敏感）
    /// 返回字节数，解析失败返回 None
    fn parse_size(size_str: &str) -> Option<usize> {
        let size_str = size_str.trim();
        if size_str.is_empty() {
            return None;
        }

        // 提取数字部分和单位部分
        let (num_str, unit_str) = if let Some(pos) = size_str.find(|c: char| !c.is_ascii_digit() && c != '.') {
            (&size_str[..pos], &size_str[pos..])
        } else {
            (size_str, "B")  // 默认单位是 B
        };

        // 解析数字
        let num: f64 = num_str.parse().ok()?;

        // 解析单位（大小写不敏感）
        let multiplier = match unit_str.trim().to_uppercase().as_str() {
            "B" | "" => 1.0,
            "KB" => 1024.0,
            "MB" => 1024.0 * 1024.0,
            "GB" => 1024.0 * 1024.0 * 1024.0,
            _ => return None,
        };

        Some((num * multiplier).ceil() as usize)
    }

    /// 切换当前选中的 Checkbox
    fn toggle_current_item(&mut self) {
        match self.current_page {
            1 => {
                // 第二页：Checkbox 筛选
                let methods = Self::method_options();
                let status_ranges = Self::status_range_options();

                if self.cursor_row == 0 {
                    // Method 行
                    if self.cursor_item < methods.len() {
                        let method = methods[self.cursor_item].to_string();
                        if self.selected_methods.contains(&method) {
                            self.selected_methods.remove(&method);
                        } else {
                            self.selected_methods.insert(method);
                        }
                    }
                } else if self.cursor_row == 1 {
                    // Status 行
                    if self.cursor_item < status_ranges.len() {
                        let range = status_ranges[self.cursor_item].to_string();
                        if self.selected_status_ranges.contains(&range) {
                            self.selected_status_ranges.remove(&range);
                        } else {
                            self.selected_status_ranges.insert(range);
                        }
                    }
                } else if self.cursor_row == 2 {
                    // 静态资源过滤行
                    if self.cursor_item == 0 {
                        self.filter_static_resources = !self.filter_static_resources;
                    }
                }
            }
            _ => {}
        }
    }

    /// 应用筛选到条目
    fn apply_filter(&self, entries: &[HistoryEntry]) -> Vec<HistoryEntry> {
        entries
            .iter()
            .filter(|e| {
                // 1. 文本筛选（通用搜索URL/Path/Method）
                let text_match = if self.text_filter.buffer.is_empty() {
                    true
                } else {
                    let filter = self.text_filter.buffer.to_lowercase();
                    e.method.to_lowercase().contains(&filter)
                        || e.url.to_lowercase().contains(&filter)
                        || e.path.to_lowercase().contains(&filter)
                };

                // 2. Host 筛选（支持逗号分隔的OR逻辑）
                let host_match = if self.host_filter.buffer.is_empty() {
                    true
                } else {
                    let host_lower = e.host.to_lowercase();
                    self.host_filter.buffer
                        .split(',')
                        .filter_map(|condition| {
                            let trimmed = condition.trim();
                            if trimmed.is_empty() { None } else { Some(trimmed.to_lowercase()) }
                        })
                        .any(|condition| host_lower.contains(&condition))
                };

                // 3. Params 筛选（支持逗号分隔的OR逻辑）
                let params_match = if self.params_filter.buffer.is_empty() {
                    true
                } else {
                    let query_lower = if e.query_string.is_empty() {
                        String::new()
                    } else {
                        format!("?{}", e.query_string).to_lowercase()
                    };
                    let path_lower = e.path.to_lowercase();

                    self.params_filter.buffer
                        .split(',')
                        .filter_map(|condition| {
                            let trimmed = condition.trim();
                            if trimmed.is_empty() { None } else { Some(trimmed.to_lowercase()) }
                        })
                        .any(|condition| {
                            path_lower.contains(&condition)
                                || query_lower.contains(&condition)
                        })
                };

                // 4. Size 筛选（min/max）
                let size_match = {
                    let body_size = e.response_body.len();
                    let min_match = if self.size_min.buffer.is_empty() {
                        true
                    } else {
                        Self::parse_size(&self.size_min.buffer)
                            .map_or(true, |min| body_size >= min)
                    };
                    let max_match = if self.size_max.buffer.is_empty() {
                        true
                    } else {
                        Self::parse_size(&self.size_max.buffer)
                            .map_or(true, |max| body_size <= max)
                    };
                    min_match && max_match
                };

                // 5. Method 筛选（Checkbox）
                let method_match = if self.selected_methods.is_empty() {
                    true
                } else {
                    self.selected_methods.contains(&e.method)
                };

                // 6. Status 筛选（Checkbox）
                let status_match = if self.selected_status_ranges.is_empty() {
                    true
                } else {
                    if let Some(status) = e.status {
                        let status_str = if (200..300).contains(&status) {
                            "2xx"
                        } else if (300..400).contains(&status) {
                            "3xx"
                        } else if (400..500).contains(&status) {
                            "4xx"
                        } else if (500..600).contains(&status) {
                            "5xx"
                        } else {
                            ""
                        };
                        self.selected_status_ranges.contains(status_str)
                    } else {
                        true
                    }
                };

                // 7. 静态资源筛选（Checkbox，默认关闭）
                let static_resource_match = if self.filter_static_resources {
                    !Self::is_static_resource(&e.url)
                } else {
                    true
                };

                text_match && host_match && params_match && size_match
                    && method_match && status_match && static_resource_match
            })
            .cloned()
            .collect()
    }

    /// 获取第二页的总行数
    fn get_checkbox_page_row_count(&self) -> usize {
        3  // Method, Status, 静态资源过滤
    }

    /// 获取指定行的项目数
    fn get_row_item_count(&self, row: usize) -> usize {
        match row {
            0 => Self::method_options().len(),
            1 => Self::status_range_options().len(),
            2 => 1,  // 静态资源过滤只有一个选项
            _ => 0,
        }
    }
}

/// 模态框类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalType {
    None,
    Filter,
    Details,
}

/// 历史记录视图
pub struct HistoryView {
    history_service: Arc<dyn HistoryService>,
    state: TableState,
    modal: ModalType,
    filter_modal: FilterModal,
    details_scroll: usize,
    entries_cache: Vec<HistoryEntry>,
    /// 待处理的操作（跳转到Replay）
    pub pending_replay: bool,
    /// 待清空标志
    pub pending_clear: bool,
    /// 待处理的 Intercept 切换操作
    pub pending_toggle_intercept: bool,
}

impl HistoryView {
    /// 创建新的历史记录视图
    pub fn new(history_service: Arc<dyn HistoryService>) -> Self {
        let mut state = TableState::default();
        state.select(Some(0));

        Self {
            history_service,
            state,
            modal: ModalType::None,
            filter_modal: FilterModal::new(),
            details_scroll: 0,
            entries_cache: Vec::new(),
            pending_replay: false,
            pending_clear: false,
            pending_toggle_intercept: false,
        }
    }

    /// 刷新缓存数据（从服务获取最新数据）
    pub async fn refresh_cache(&mut self) {
        if let Ok(entries) = self.history_service.list().await {
            self.entries_cache = entries;
        }
    }

    /// 选择下一项
    pub fn select_next(&mut self) {
        if self.modal != ModalType::None {
            return;
        }

        let entries = self.get_filtered_entries();
        let len = entries.len();
        if len == 0 {
            return;
        }

        let i = match self.state.selected() {
            Some(i) => {
                if i >= len - 1 {
                    len - 1
                } else {
                    i + 1
                }
            }
            None => 0,
        };
        self.state.select(Some(i));
    }

    /// 选择上一项
    pub fn select_previous(&mut self) {
        if self.modal != ModalType::None {
            return;
        }

        let entries = self.get_filtered_entries();
        let len = entries.len();
        if len == 0 {
            return;
        }

        let i = match self.state.selected() {
            Some(i) => {
                if i == 0 {
                    0
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.state.select(Some(i));
    }

    /// 获取当前选中索引
    pub fn selected_index(&self) -> Option<usize> {
        self.state.selected()
    }

    /// 获取选中的条目
    pub fn selected_entry(&self) -> Option<HistoryEntry> {
        let idx = self.selected_index()?;
        let entries = self.get_filtered_entries();
        if idx < entries.len() {
            Some(entries[idx].clone())
        } else {
            None
        }
    }

    /// 根据 ID 获取条目
    pub async fn get_entry_by_id(&self, id: &str) -> Option<HistoryEntry> {
        // 首先从缓存中查找
        for entry in &self.entries_cache {
            if entry.id == id {
                return Some(entry.clone());
            }
        }
        // 如果缓存中没有，从服务中查找
        if let Ok(entries) = self.history_service.list().await {
            for entry in entries {
                if entry.id == id {
                    return Some(entry);
                }
            }
        }
        None
    }

    /// 打开过滤器
    pub fn open_filter(&mut self) {
        self.modal = ModalType::Filter;
    }

    /// 打开详情
    pub fn open_details(&mut self) {
        if self.selected_index().is_some() {
            self.modal = ModalType::Details;
            self.details_scroll = 0;
        }
    }

    /// 关闭模态框
    pub fn close_modal(&mut self) {
        self.modal = ModalType::None;
        // 不清除 filter_modal，保留筛选条件
        self.details_scroll = 0;
    }

    /// 清空所有历史记录
    pub async fn clear_all(&mut self) -> AnyhowResult<()> {
        self.history_service.clear().await?;
        self.entries_cache.clear();
        self.state.select(Some(0));
        Ok(())
    }

    /// 处理待清空操作
    pub async fn process_pending_clear(&mut self) -> AnyhowResult<()> {
        if self.pending_clear {
            self.clear_all().await?;
            self.pending_clear = false;
        }
        Ok(())
    }

    /// 获取当前选中的条目
    pub fn get_selected_entry(&self) -> Option<HistoryEntry> {
        let entries = self.get_filtered_entries();
        if let Some(index) = self.state.selected() {
            if index < entries.len() {
                return Some(entries[index].clone());
            }
        }
        None
    }

    /// 获取当前模态框类型
    pub fn modal(&self) -> ModalType {
        self.modal
    }

    /// 获取过滤输入
    pub fn filter_input(&self) -> &str {
        &self.filter_modal.text_filter.buffer
    }

    /// 获取过滤后的条目数
    pub fn filtered_count(&self) -> usize {
        self.get_filtered_entries().len()
    }

    /// 添加过滤字符
    pub fn add_filter_char(&mut self, c: char) {
        self.filter_modal.text_filter.handle_key(KeyCode::Char(c), false, false);
    }

    /// 删除过滤字符
    pub fn remove_filter_char(&mut self) {
        self.filter_modal.text_filter.handle_key(KeyCode::Backspace, false, false);
    }

    /// 向下滚动详情
    pub fn scroll_details_down(&mut self) {
        self.details_scroll = self.details_scroll.saturating_add(1);
    }

    /// 向上滚动详情
    pub fn scroll_details_up(&mut self) {
        self.details_scroll = self.details_scroll.saturating_sub(1);
    }

    /// 获取过滤后的条目
    fn get_filtered_entries(&self) -> Vec<HistoryEntry> {
        let entries = &self.entries_cache;
        let filtered = self.filter_modal.apply_filter(entries);

        // 反序排列，使最新的在顶部
        filtered.into_iter().rev().collect()
    }

    /// 获取方法颜色
    /// 格式化时间戳（使用本地时区）
    fn format_timestamp(ts: DateTime<chrono::Utc>) -> String {
        ts.with_timezone(&Local).format("%Y%m%d %H:%M:%S").to_string()
    }

    /// 格式化内容长度
    fn format_content_length(len: Option<usize>) -> String {
        match len {
            Some(l) if l < 1024 => format!("{}B", l),
            Some(l) if l < 1024 * 1024 => format!("{:.1}KB", l as f64 / 1024.0),
            Some(l) => format!("{:.1}MB", l as f64 / (1024.0 * 1024.0)),
            None => "-".to_string(),
        }
    }

    /// 安全截断字符串到指定宽度（考虑 UTF-8 字符边界）
    fn truncate_string_safe(s: &str, max_width: usize) -> String {
        if s.chars().count() <= max_width {
            return s.to_string();
        }

        // 使用字符计数而不是字节
        s.chars().take(max_width.saturating_sub(3)).collect::<String>() + "..."
    }

    /// 绘制主列表
    fn render_list(&self, f: &mut Frame, area: Rect) {
        let entries = self.get_filtered_entries();

        if entries.is_empty() {
            let empty_text = vec![
                Line::from(""),
                Line::from("No requests captured yet"),
                Line::from("Configure your browser to use the proxy"),
                Line::from("to start seeing requests here."),
                Line::from(""),
                Line::from(vec![
                    Span::styled("Press ", THEME.highlight),
                    Span::styled("[F]", THEME.shortcut_key),
                    Span::styled(" to open filter", THEME.highlight),
                ]),
                Line::from(vec![
                    Span::styled("Press ", THEME.highlight),
                    Span::styled("[i]", THEME.shortcut_key),
                    Span::styled(" to toggle intercept", THEME.highlight),
                ]),
            ];

            let paragraph = Paragraph::new(empty_text)
                .alignment(Alignment::Center)
                .block(
                    Block::default()
                        .title(" History ")
                    .title_style(THEME.title)
                    .borders(Borders::ALL)
            );

            f.render_widget(paragraph, area);
            return;
        }

        // 表头
        let header = Row::new(vec![
            Cell::from("ID"),
            Cell::from("Time"),
            Cell::from("Host"),
            Cell::from("Method"),
            Cell::from("URL"),
            Cell::from("Params"),
            Cell::from("Status"),
            Cell::from("Size"),
            Cell::from("Type"),
            Cell::from("Title"),
        ])
        .style(THEME.border.add_modifier(Modifier::BOLD))
        .height(1);

        // 数据行
        let selected_idx = self.state.selected();
        let is_selected = |idx: usize| selected_idx == Some(idx);

        let rows: Vec<Row> = entries
            .iter()
            .enumerate()
            .map(|(idx, entry)| {
                let status_color = HttpRenderer::get_status_color(entry.status.unwrap_or(0));
                let selected = is_selected(idx);

                let status_text = if entry.dropped {
                    " drop".to_string()
                } else {
                    entry.status.map_or(" pend".to_string(), |s| format!(" {}", s))
                };

                // 被拦截的请求使用红色文字，选中时背景红色字体黑色
                let row_style = if entry.intercepted {
                    if selected {
                        THEME.intercepted_selected
                    } else {
                        THEME.intercepted_fg
                    }
                } else if selected {
                    THEME.selected_bg
                } else {
                    Style::default()
                };

                let status_style = if entry.intercepted {
                    if selected {
                        Style::default().fg(THEME.value.fg.unwrap_or(Color::White)).bg(status_color)
                    } else {
                        Style::default().fg(THEME.ansi_red)
                    }
                } else if selected {
                    Style::default().fg(Color::Black).bg(status_color)
                } else {
                    THEME.get_status_style(entry.status.unwrap_or(0))
                };

                let cells = vec![
                    Cell::from(format!("{}", entry.seq_id)),
                    Cell::from(Self::format_timestamp(entry.timestamp.clone())),
                    Cell::from(Self::truncate_string_safe(&entry.host, 20)),
                    Cell::from(entry.method.clone()),
                    Cell::from(Self::truncate_string_safe(&entry.path, 30)),
                    Cell::from(
                        if entry.query_string.is_empty() {
                            "-".to_string()
                        } else {
                            format!("{}...", &entry.query_string[..entry.query_string.len().min(10)])
                        }
                    ),
                    Cell::from(status_text).style(status_style),
                    Cell::from(Self::format_content_length(entry.content_length)),
                    Cell::from(
                        entry.content_type.as_ref()
                            .map(|ct| ct.split(';').next().unwrap_or(ct))
                            .unwrap_or("-")
                            .to_string()
                    ),
                    Cell::from(
                        entry.title.as_ref()
                            .map(|t| Self::truncate_string_safe(t, 25))
                            .unwrap_or("-".to_string())
                    ),
                ];

                Row::new(cells).style(row_style)
            })
            .collect();

        // 计算每列宽度
        let fixed_width: u16 = 4 + 17 + 6 + 6 + 8;
        let remaining_width = area.width.saturating_sub(fixed_width + 2);

        let widths = vec![
            Constraint::Length(4),    // ID
            Constraint::Length(17),   // Time
            Constraint::Length(remaining_width * 3 / 14),  // Host
            Constraint::Length(6),    // Method
            Constraint::Length(remaining_width * 4 / 14),  // URL
            Constraint::Length(remaining_width * 2 / 14),  // Params
            Constraint::Length(6),    // Status
            Constraint::Length(8),    // Size
            Constraint::Length(remaining_width * 2 / 14),  // Type
            Constraint::Min(0),       // Title
        ];

        let table = Table::new(rows, widths)
            .header(header)
            .block(
                Block::default()
                    .title(" History ")
                    .title_style(THEME.border.add_modifier(Modifier::BOLD))
                    .borders(Borders::ALL)
            );

        let mut state = self.state.clone();
        f.render_stateful_widget(table, area, &mut state);
    }

    /// 绘制过滤器模态框
    fn render_filter_modal(&self, f: &mut Frame, area: Rect) {
        if self.filter_modal.current_page == 0 {
            self.render_filter_text_page(f, area);
        } else {
            self.render_filter_checkbox_page(f, area);
        }
    }

    /// 渲染筛选弹窗的第一页（文本输入）
    fn render_filter_text_page(&self, f: &mut Frame, area: Rect) {
        let popup_area = Rect::new(
            (area.width.saturating_sub(80)) / 2,
            (area.height.saturating_sub(18)) / 2,
            80,
            18,
        );

        // 清除背景区域
        f.render_widget(Clear, popup_area);

        // 第一页有5个字段：Search(0), Host(1), Params(2), Size Min(3), Size Max(4)
        // 根据活动字段决定标签样式（激活字段显示为白色）
        let label_style = |field: usize| -> Style {
            if self.filter_modal.active_field == field {
                Style::default().fg(Color::White)
            } else {
                THEME.label
            }
        };

        // Size字段：cursor_item 0=min, 1=max
        let min_style = if self.filter_modal.active_field == 3 {
            Style::default().fg(Color::White)
        } else {
            THEME.label
        };
        let max_style = if self.filter_modal.active_field == 4 {
            Style::default().fg(Color::White)
        } else {
            THEME.label
        };

        // 预先计算显示文本（避免临时值问题）
        let search_text = if self.filter_modal.text_filter.buffer.is_empty() {
            "(URL/Path/Method)".to_string()
        } else {
            self.filter_modal.text_filter.display_text()
        };
        let host_text = if self.filter_modal.host_filter.buffer.is_empty() {
            "(comma-separated OR)".to_string()
        } else {
            self.filter_modal.host_filter.display_text()
        };
        let params_text = if self.filter_modal.params_filter.buffer.is_empty() {
            "(comma-separated OR)".to_string()
        } else {
            self.filter_modal.params_filter.display_text()
        };
        let size_min_text = if self.filter_modal.size_min.buffer.is_empty() {
            "min".to_string()
        } else {
            self.filter_modal.size_min.display_text()
        };
        let size_max_text = if self.filter_modal.size_max.buffer.is_empty() {
            "max".to_string()
        } else {
            self.filter_modal.size_max.display_text()
        };

        let page_indicator = "Page 1/2";
        let text = vec![
            Line::from(vec![
                Span::styled("Filter Requests ", THEME.popup_title),
                Span::styled(page_indicator, THEME.secondary),
            ]),
            Line::from(""),
            Line::from("Text Filters (use Ctrl+h/j/k/l to move between fields):"),
            Line::from(""),
            {
                let pos = self.filter_modal.text_filter.cursor.min(search_text.chars().count());
                let before: String = search_text.chars().take(pos).collect();
                let after: String = search_text.chars().skip(pos).collect();
                Line::from(vec![
                    Span::styled("Search:  ", label_style(0)),
                    Span::styled(before, if self.filter_modal.active_field == 0 { THEME.highlight } else { THEME.secondary }),
                    Span::styled("█", if self.filter_modal.active_field == 0 { THEME.value } else { THEME.secondary }),
                    Span::styled(after, if self.filter_modal.active_field == 0 { THEME.highlight } else { THEME.secondary }),
                ])
            },
            {
                let pos = self.filter_modal.host_filter.cursor.min(host_text.chars().count());
                let before: String = host_text.chars().take(pos).collect();
                let after: String = host_text.chars().skip(pos).collect();
                Line::from(vec![
                    Span::styled("Host:    ", label_style(1)),
                    Span::styled(before, if self.filter_modal.active_field == 1 { THEME.highlight } else { THEME.secondary }),
                    Span::styled("█", if self.filter_modal.active_field == 1 { THEME.value } else { THEME.secondary }),
                    Span::styled(after, if self.filter_modal.active_field == 1 { THEME.highlight } else { THEME.secondary }),
                ])
            },
            {
                let pos = self.filter_modal.params_filter.cursor.min(params_text.chars().count());
                let before: String = params_text.chars().take(pos).collect();
                let after: String = params_text.chars().skip(pos).collect();
                Line::from(vec![
                    Span::styled("Params:  ", label_style(2)),
                    Span::styled(before, if self.filter_modal.active_field == 2 { THEME.highlight } else { THEME.secondary }),
                    Span::styled("█", if self.filter_modal.active_field == 2 { THEME.value } else { THEME.secondary }),
                    Span::styled(after, if self.filter_modal.active_field == 2 { THEME.highlight } else { THEME.secondary }),
                ])
            },
            {
                let min_pos = self.filter_modal.size_min.cursor.min(size_min_text.chars().count());
                let min_before: String = size_min_text.chars().take(min_pos).collect();
                let min_after: String = size_min_text.chars().skip(min_pos).collect();
                let max_pos = self.filter_modal.size_max.cursor.min(size_max_text.chars().count());
                let max_before: String = size_max_text.chars().take(max_pos).collect();
                let max_after: String = size_max_text.chars().skip(max_pos).collect();
                Line::from(vec![
                    Span::styled("Size:    ", label_style(3)),
                    Span::styled("Min:", min_style),
                    Span::styled(min_before, if self.filter_modal.active_field == 3 { THEME.highlight } else { THEME.secondary }),
                    Span::styled("█", if self.filter_modal.active_field == 3 { THEME.value } else { THEME.secondary }),
                    Span::styled(min_after, if self.filter_modal.active_field == 3 { THEME.highlight } else { THEME.secondary }),
                    Span::raw("  "),
                    Span::styled("Max:", max_style),
                    Span::styled(max_before, if self.filter_modal.active_field == 4 { THEME.highlight } else { THEME.secondary }),
                    Span::styled("█", if self.filter_modal.active_field == 4 { THEME.value } else { THEME.secondary }),
                    Span::styled(max_after, if self.filter_modal.active_field == 4 { THEME.highlight } else { THEME.secondary }),
                    Span::styled(" (B/KB/MB)", THEME.secondary),
                ])
            },
            Line::from(""),
            Line::from(vec![
                Span::styled("Tab", THEME.highlight),
                Span::raw(" - Page 2  "),
                Span::styled("Esc", THEME.highlight),
                Span::raw(" - Close  "),
                Span::styled("Ctrl+U", THEME.highlight),
                Span::raw(" - Clear field"),
            ]),
        ];

        let paragraph = Paragraph::new(text)
                .block(
                    Block::default()
                        .style(Style::default().bg(THEME.popup_bg))
                        .title(" Filter ")
                        .title_style(THEME.popup_title)
                        .borders(Borders::ALL)
                        .border_style(THEME.popup_border)
                )
            .wrap(Wrap { trim: true });

        f.render_widget(paragraph, popup_area);
    }

    /// 渲染筛选弹窗的第二页（Checkbox 按钮式）
    fn render_filter_checkbox_page(&self, f: &mut Frame, area: Rect) {
        let popup_area = Rect::new(
            (area.width.saturating_sub(70)) / 2,
            (area.height.saturating_sub(16)) / 2,
            70,
            16,
        );

        // 清除背景区域
        f.render_widget(Clear, popup_area);

        let mut lines = vec![
            Line::from(vec![
                Span::styled("Filter Requests ", THEME.popup_title),
                Span::styled("Page 2/2", THEME.secondary),
            ]),
            Line::from(""),
        ];

        let methods = FilterModal::method_options();
        let status_ranges = FilterModal::status_range_options();

        // Method 行
        let mut method_spans = vec![
            Span::styled("Method:  ", THEME.label),
        ];
        for (i, method) in methods.iter().enumerate() {
            let is_selected = self.filter_modal.selected_methods.contains(&method.to_string());
            let is_cursor = self.filter_modal.cursor_row == 0 && self.filter_modal.cursor_item == i;

            // Toggle 决定文字颜色，光标决定背景色（两者独立）
            let fg_color = if is_selected {
                THEME.ansi_green  // toggle: 绿色
            } else {
                THEME.value.fg.unwrap()  // 未 toggle: 白色
            };

            // 使用比弹窗背景更亮的颜色作为光标背景
            let bg_color = if is_cursor {
                THEME.cursor_highlight_bg  // 有光标: 高亮背景
            } else {
                THEME.popup_bg  // 无光标: 弹窗背景
            };

            let modifier = if is_cursor { Modifier::BOLD } else { Modifier::empty() };
            let style = Style::default().fg(fg_color).bg(bg_color).add_modifier(modifier);

            method_spans.push(Span::styled(format!(" {} ", method), style));
        }
        lines.push(Line::from(method_spans));

        // Status 行
        let mut status_spans = vec![
            Span::styled("Status:  ", THEME.label),
        ];
        for (i, range) in status_ranges.iter().enumerate() {
            let is_selected = self.filter_modal.selected_status_ranges.contains(&range.to_string());
            let is_cursor = self.filter_modal.cursor_row == 1 && self.filter_modal.cursor_item == i;

            // Toggle 决定文字颜色，光标决定背景色（两者独立）
            let fg_color = if is_selected {
                THEME.ansi_green  // toggle: 绿色
            } else {
                THEME.value.fg.unwrap()  // 未 toggle: 白色
            };

            // 使用比弹窗背景更亮的颜色作为光标背景
            let bg_color = if is_cursor {
                THEME.cursor_highlight_bg  // 有光标: 高亮背景
            } else {
                THEME.popup_bg  // 无光标: 弹窗背景
            };

            let modifier = if is_cursor { Modifier::BOLD } else { Modifier::empty() };
            let style = Style::default().fg(fg_color).bg(bg_color).add_modifier(modifier);

            status_spans.push(Span::styled(format!(" {} ", range), style));
        }
        lines.push(Line::from(status_spans));

        // 静态资源过滤行
        let is_selected = self.filter_modal.filter_static_resources;
        let is_cursor = self.filter_modal.cursor_row == 2 && self.filter_modal.cursor_item == 0;

        // Toggle 决定文字颜色，光标决定背景色（两者独立）
        let static_fg = if is_selected {
            THEME.ansi_green  // toggle: 绿色
        } else {
            THEME.value.fg.unwrap()  // 未 toggle: 白色
        };

        // 使用比弹窗背景更亮的颜色作为光标背景
        let static_bg = if is_cursor {
            THEME.cursor_highlight_bg  // 有光标: 高亮背景
        } else {
            THEME.popup_bg  // 无光标: 弹窗背景
        };

        let static_modifier = if is_cursor { Modifier::BOLD } else { Modifier::empty() };
        let static_style = Style::default().fg(static_fg).bg(static_bg).add_modifier(static_modifier);

        lines.push(Line::from(vec![
            Span::styled("Static:  ", THEME.label),
            Span::styled(" Filter Resources ", static_style),
        ]));

        lines.push(Line::from(""));
        lines.push(Line::from(""));

        // 帮助行
        lines.push(Line::from(vec![
            Span::styled("Tab", THEME.highlight),
            Span::raw(" - Prev page  "),
            Span::styled("Enter", THEME.highlight),
            Span::raw(" - Toggle  "),
            Span::styled("Esc", THEME.highlight),
            Span::raw(" - Close"),
        ]));
        lines.push(Line::from(vec![
            Span::styled("Ctrl+h/j", THEME.highlight),
            Span::raw(" - Row nav  "),
            Span::styled("Ctrl+k/l", THEME.highlight),
            Span::raw(" - Item nav"),
        ]));

        let paragraph = Paragraph::new(lines)
                .block(
                    Block::default()
                        .style(Style::default().bg(THEME.popup_bg))
                        .title(" Filter ")
                        .title_style(THEME.popup_title)
                        .borders(Borders::ALL)
                        .border_style(THEME.popup_border)
                )
            .wrap(Wrap { trim: true });

        f.render_widget(paragraph, popup_area);
    }

    /// 绘制详情模态框
    fn render_details_modal(&self, f: &mut Frame, area: Rect) {
        let entries = self.get_filtered_entries();
        let popup_area = Rect::new(
            (area.width.saturating_sub(80)) / 2,
            (area.height.saturating_sub(20)) / 2,
            80.min(area.width.saturating_sub(4)),
            20.min(area.height.saturating_sub(4)),
        );

        // 清除背景区域
        f.render_widget(Clear, popup_area);

        if let Some(idx) = self.selected_index() {
            if let Some(entry) = entries.get(idx) {
                let mut text = vec![
                    Line::from(vec![
                        Span::styled("Request Details", THEME.popup_title),
                    ]),
                    Line::from(""),
                    Line::from(vec![
                        Span::styled("Method:    ", THEME.label),
                        Span::styled(&entry.method, THEME.get_method_style(&entry.method)),
                        Span::raw("  "),
                        Span::styled(
                            format!("Status: {}", if entry.dropped {
                                "drop".to_string()
                            } else {
                                entry.status.map_or("pend".to_string(), |s| s.to_string())
                            }),
                            THEME.get_status_style(entry.status.unwrap_or(0))
                        ),
                    ]),
                    Line::from(vec![
                        Span::styled("URL:       ", THEME.label),
                        Span::styled(&entry.url, THEME.value),
                    ]),
                    Line::from(vec![
                        Span::styled("Host:      ", THEME.label),
                        Span::styled(&entry.host, THEME.value),
                    ]),
                    Line::from(vec![
                        Span::styled("Path:      ", THEME.label),
                        Span::styled(&entry.path, THEME.value),
                    ]),
                ];

                // 加载请求内容
                let body_data = http_utils::decompress_body_from_headers(
                    &entry.request_body, &entry.request_headers,
                );
                let query_part = if entry.query_string.is_empty() {
                    String::new()
                } else {
                    format!("?{}", entry.query_string)
                };
                let request_text = HttpRenderer::format_request_for_edit(
                    &entry.method,
                    &format!("{}{}", entry.path, query_part),
                    &entry.request_headers,
                    &body_data,
                );
                text.push(Line::from(""));
                for line in request_text.lines().take(10) {
                    text.push(Line::from(line.to_string()));
                }
                if request_text.lines().count() > 10 {
                    text.push(Line::from(vec![
                        Span::styled(format!("... ({} more lines)", request_text.lines().count() - 10), THEME.secondary),
                    ]));
                }

                text.push(Line::from(""));
                text.push(Line::from(""));
                text.push(Line::from(vec![
                    Span::styled("Esc", THEME.highlight),
                    Span::raw(" - Close  "),
                    Span::styled("↑/↓", THEME.highlight),
                    Span::raw(" or "),
                    Span::styled("J/K", THEME.highlight),
                    Span::raw(" - Scroll"),
                ]));

                let paragraph = Paragraph::new(text)
                    .block(
                        Block::default()
                            .style(Style::default().bg(THEME.popup_bg))
                            .title(" Details ")
                            .title_style(THEME.popup_title)
                            .borders(Borders::ALL)
                            .border_style(THEME.popup_border)
                    )
                    .wrap(Wrap { trim: true })
                    .scroll((self.details_scroll as u16, 0));

                f.render_widget(paragraph, popup_area);
            }
        }
    }
}

impl View for HistoryView {
    fn render(&self, f: &mut Frame, area: Rect) {
        self.render_list(f, area);

        // 只显示过滤模态框，详情切换到 Details 视图
        if self.modal == ModalType::Filter {
            self.render_filter_modal(f, area);
        }
    }

    fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()> {
        tracing::debug!("HistoryView::handle_input: code={:?} mod={:?}", event.code, event.modifiers);
        match self.modal {
            ModalType::None => {
                match event.code {
                    KeyCode::Char('j') | KeyCode::Down => {
                        self.select_next();
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        self.select_previous();
                    }
                    KeyCode::Char('c') if event.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => {
                        // Ctrl+C: 清空所有历史记录
                        self.pending_clear = true;
                    }
                    _ => {}
                }
            }
            ModalType::Filter => {
                match event.code {
                    KeyCode::Esc => {
                        self.close_modal();
                    }
                    KeyCode::Tab => {
                        // 切换页面
                        self.filter_modal.current_page = 1 - self.filter_modal.current_page;
                        // 重置光标位置
                        self.filter_modal.cursor_row = 0;
                        self.filter_modal.cursor_item = 0;
                    }
                    KeyCode::Char(c) => {
                        if event.modifiers.contains(KeyModifiers::CONTROL) {
                            // Ctrl 组合键
                            match c {
                                'u' => {
                                    // Ctrl+U 清除当前字段
                                    match self.filter_modal.current_page {
                                        0 => {
                                            // 第一页：清除活动的 line_input
                                            let active_input = self.filter_modal.get_active_input();
                                            active_input.handle_key(KeyCode::Char('u'), true, false);
                                        }
                                        1 => {
                                            // 第二页：不执行清除操作
                                        }
                                        _ => {}
                                    }
                                }
                                'h' => {
                                    // Ctrl+h - 切换到上一个字段或向左移动项
                                    if self.filter_modal.current_page == 0 {
                                        // 第一页：切换字段
                                        self.filter_modal.navigate_fields('h');
                                    } else {
                                        // 第二页：在checkbox之间切换
                                        if self.filter_modal.cursor_item > 0 {
                                            self.filter_modal.cursor_item -= 1;
                                        }
                                    }
                                }
                                'j' => {
                                    // Ctrl+j - 切换到下一个字段或向下移动行
                                    if self.filter_modal.current_page == 0 {
                                        // 第一页：切换字段
                                        self.filter_modal.navigate_fields('j');
                                    } else {
                                        // 第二页：向下移动行
                                        if self.filter_modal.cursor_row < 2 {
                                            self.filter_modal.cursor_row += 1;
                                            self.filter_modal.cursor_item = 0;
                                        }
                                    }
                                }
                                'k' => {
                                    // Ctrl+k - 切换到上一个字段或向上移动行
                                    if self.filter_modal.current_page == 0 {
                                        // 第一页：切换字段
                                        self.filter_modal.navigate_fields('k');
                                    } else {
                                        // 第二页：向上移动行
                                        if self.filter_modal.cursor_row > 0 {
                                            self.filter_modal.cursor_row -= 1;
                                            self.filter_modal.cursor_item = 0;
                                        }
                                    }
                                }
                                'l' => {
                                    // Ctrl+l - 在 Size 字段内向右移动（Min -> Max）
                                    match self.filter_modal.current_page {
                                        0 => {
                                            // 第一页：调用 navigate_fields
                                            self.filter_modal.navigate_fields('l');
                                        }
                                        1 => {
                                            // 第二页：在checkbox之间切换
                                            let max_item = self.filter_modal.get_row_item_count(self.filter_modal.cursor_row).saturating_sub(1);
                                            if self.filter_modal.cursor_item < max_item {
                                                self.filter_modal.cursor_item += 1;
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                _ => {}
                            }
                        } else {
                            // 普通字符输入（仅第一页）
                            if self.filter_modal.current_page == 0 {
                                // 使用活动的 line_input 处理字符输入
                                let active_input = self.filter_modal.get_active_input();
                                active_input.handle_key(KeyCode::Char(c), false, false);
                            }
                        }
                    }
                    KeyCode::Backspace => {
                        if self.filter_modal.current_page == 0 {
                            let active_input = self.filter_modal.get_active_input();
                            active_input.handle_key(KeyCode::Backspace, false, false);
                        }
                    }
                    KeyCode::Delete => {
                        if self.filter_modal.current_page == 0 {
                            let active_input = self.filter_modal.get_active_input();
                            active_input.handle_key(KeyCode::Delete, false, false);
                        }
                    }
                    KeyCode::Enter => {
                        // 在第二页，Enter 切换当前 Checkbox
                        if self.filter_modal.current_page == 1 {
                            self.filter_modal.toggle_current_item();
                        }
                    }
                    _ => {}
                }
            }
            ModalType::Details => {
                // 这个模式现在不再使用，直接关闭
                self.close_modal();
            }
        }
        Ok(())
    }

    fn name(&self) -> &str {
        "History"
    }
}
