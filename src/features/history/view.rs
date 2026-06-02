//! 历史记录视图
//!
//! 显示 HTTP 请求历史记录列表

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState},
    Frame,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::Arc;
use std::sync::RwLock;
use std::collections::HashSet;
use anyhow::Result as AnyhowResult;
use chrono::{DateTime, Local};

use crate::{
    shared::models::{HistoryEntry, BypassHostEntry},
    features::history::{HistoryService, BypassModal},
    shared::infrastructure::theme::THEME,
    shared::http_utils::renderer::HttpRenderer,
    shared::infrastructure::view::View,
    shared::infrastructure::line_input::LineInput,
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
    extension_show: LineInput,
    extension_hide: LineInput,
    /// 当前活动的输入字段（0=text~6=extension_hide）
    active_field: usize,

    // 第二页：Checkbox 筛选
    /// 选中的 HTTP 方法
    selected_methods: HashSet<String>,
    /// 选中的状态码范围
    selected_status_ranges: HashSet<String>,
    /// 选中的 MIME 类型（空=不过滤）
    selected_mime_types: HashSet<String>,
    /// 开启全选的父分组名（"method"/"status"/"mime"）
    select_all_groups: HashSet<String>,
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

    fn mime_type_options() -> Vec<&'static str> {
        vec!["HTML", "XML", "CSS", "Other-text", "Script", "Images", "Flash", "Other-binary"]
    }

    /// 根据 Content-Type 返回对应的 MIME 分类
    fn classify_content_type(content_type: &str) -> &'static str {
        let ct = content_type.to_lowercase();
        if ct.contains("text/html") || ct.contains("application/xhtml") {
            "HTML"
        } else if ct.contains("javascript") || ct.contains("ecmascript") {
            "Script"
        } else if ct.contains("text/css") {
            "CSS"
        } else if ct.contains("text/xml") || ct.contains("application/xml")
            || ct.contains("application/rss") || ct.contains("application/atom")
        {
            "XML"
        } else if ct.starts_with("text/") {
            "Other-text"
        } else if ct.starts_with("image/") {
            "Images"
        } else if ct.contains("x-shockwave-flash") {
            "Flash"
        } else {
            "Other-binary"
        }
    }

    fn extract_extension(path: &str) -> Option<String> {
        let filename = path.trim_end_matches('/').split('/').last()?;
        let dot = filename.rfind('.')?;
        if dot == 0 { return None; }
        Some(filename[dot + 1..].to_lowercase())
    }

    fn new() -> Self {
        let mut ext_show = LineInput::filter();
        // 默认显示所有扩展名（空字符串 = 不过滤）
        ext_show.buffer = String::new();
        let mut ext_hide = LineInput::filter();
        // 默认隐藏静态资源文件
        ext_hide.buffer = "png,ico,css,woff,woff2,ttf,svg,jpg,jpeg,gif".to_string();
        Self {
            current_page: 0,
            cursor_row: 0,
            cursor_item: 0,
            text_filter: LineInput::filter(),
            host_filter: LineInput::filter(),
            params_filter: LineInput::filter(),
            size_min: LineInput::filter(),
            size_max: LineInput::filter(),
            extension_show: ext_show,
            extension_hide: ext_hide,
            active_field: 0,
            selected_methods: HashSet::new(),
            selected_status_ranges: HashSet::new(),
            selected_mime_types: HashSet::new(),
            select_all_groups: HashSet::new(),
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
            5 => &mut self.extension_show,
            6 => &mut self.extension_hide,
            _ => &mut self.text_filter,
        }
    }

    /// 使用 Ctrl+j/k 在行之间切换
    fn navigate_fields(&mut self, direction: char) {
        match direction {
            'j' => {
                if self.cursor_row < 6 {
                    self.cursor_row += 1;
                    self.cursor_item = 0;
                }
                self.active_field = self.cursor_row.min(6);
            }
            'k' => {
                if self.cursor_row > 0 {
                    self.cursor_row -= 1;
                    self.cursor_item = 0;
                }
                self.active_field = self.cursor_row.min(6);
            }
            'h' | 'l' => {}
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
                let methods = Self::method_options();
                let status_ranges = Self::status_range_options();
                let methods_per_row = 4usize;

                let method_rows = (methods.len() + methods_per_row - 1) / methods_per_row;

                if self.cursor_row < method_rows {
                    // Method 行
                    let flat_idx = self.cursor_row * methods_per_row + self.cursor_item;
                    if flat_idx < methods.len() {
                        let method = methods[flat_idx].to_string();
                        if self.selected_methods.contains(&method) {
                            self.selected_methods.remove(&method);
                        } else {
                            self.selected_methods.insert(method);
                        }
                    }
                } else if self.cursor_row == method_rows {
                    // Status 行
                    if self.cursor_item < status_ranges.len() {
                        let range = status_ranges[self.cursor_item].to_string();
                        if self.selected_status_ranges.contains(&range) {
                            self.selected_status_ranges.remove(&range);
                        } else {
                            self.selected_status_ranges.insert(range);
                        }
                    }
                } else if self.cursor_row > method_rows {
                    // MIME 行
                    let mime_per_row = 4usize;
                    let mime_row = self.cursor_row - (method_rows + 1);
                    let flat_idx = mime_row * mime_per_row + self.cursor_item;
                    let mime_types = Self::mime_type_options();
                    if flat_idx < mime_types.len() {
                        let mime = mime_types[flat_idx].to_string();
                        if self.selected_mime_types.contains(&mime) {
                            self.selected_mime_types.remove(&mime);
                        } else {
                            self.selected_mime_types.insert(mime);
                        }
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
                let method_match = if self.group_all_selected("method") || self.selected_methods.is_empty() {
                    true
                } else {
                    self.selected_methods.contains(&e.method)
                };

                // 6. Status 筛选（Checkbox）
                let status_match = if self.group_all_selected("status") || self.selected_status_ranges.is_empty() {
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

                // 7. MIME 筛选
                let mime_match = if self.group_all_selected("mime") || self.selected_mime_types.is_empty() {
                    true
                } else {
                    e.content_type.as_deref()
                        .map(Self::classify_content_type)
                        .map_or(false, |mime| self.selected_mime_types.contains(mime))
                };

                // 8. Extension 筛选
                let ext_match = {
                    let ext = Self::extract_extension(&e.path);
                    let show = self.extension_show.buffer.trim();
                    let hide = self.extension_hide.buffer.trim();
                    let show_pass = if show.is_empty() {
                        true
                    } else {
                        ext.as_ref().map_or(false, |e| {
                            show.split(',').any(|s| s.trim().eq_ignore_ascii_case(e))
                        })
                    };
                    let hide_pass = if hide.is_empty() {
                        true
                    } else {
                        ext.as_ref().map_or(true, |e| {
                            !hide.split(',').any(|s| s.trim().eq_ignore_ascii_case(e))
                        })
                    };
                    show_pass && hide_pass
                };

                text_match && host_match && params_match && size_match
                    && method_match && status_match && mime_match && ext_match
            })
            .cloned()
            .collect()
    }

    /// 切换当前父分类的全选状态
    fn toggle_select_all(&mut self) {
        let mpr = 4usize;
        let mr = (Self::method_options().len() + mpr - 1) / mpr;
        let group = if self.cursor_row < mr {
            "method"
        } else if self.cursor_row == mr {
            "status"
        } else {
            "mime"
        };
        if self.select_all_groups.contains(group) {
            self.select_all_groups.remove(group);
        } else {
            self.select_all_groups.insert(group.to_string());
        }
    }

    fn group_all_selected(&self, group: &str) -> bool {
        self.select_all_groups.contains(group)
    }

    /// 第二页的最大行索引
    fn max_checkbox_row(&self) -> usize {
        let methods_per_row = 4usize;
        let method_rows = (Self::method_options().len() + methods_per_row - 1) / methods_per_row;
        let mime_per_row = 4usize;
        let mime_rows = (Self::mime_type_options().len() + mime_per_row - 1) / mime_per_row;
        method_rows + 1 /* status */ + mime_rows - 1
    }

    /// 获取指定行的项目数
    fn get_row_item_count(&self, row: usize) -> usize {
        let methods_per_row = 4usize;
        let method_rows = (Self::method_options().len() + methods_per_row - 1) / methods_per_row;
        let mime_per_row = 4usize;
        let mime_rows = (Self::mime_type_options().len() + mime_per_row - 1) / mime_per_row;
        match row {
            r if r < method_rows => {
                let remaining = Self::method_options().len().saturating_sub(r * methods_per_row);
                remaining.min(methods_per_row)
            }
            r if r == method_rows => Self::status_range_options().len(),
            r if r > method_rows && r <= method_rows + mime_rows => {
                let mime_offset = r - (method_rows + 1);
                let remaining = Self::mime_type_options().len().saturating_sub(mime_offset * mime_per_row);
                remaining.min(mime_per_row)
            }
            _ => 0,
        }
    }
}

/// 模态框类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalType {
    None,
    Filter,
    Bypass,
}

/// 历史记录视图
pub struct HistoryView {
    history_service: Arc<dyn HistoryService>,
    state: TableState,
    modal: ModalType,
    filter_modal: FilterModal,
    bypass_modal: Option<BypassModal>,
    bypass_list: Arc<RwLock<Vec<BypassHostEntry>>>,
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
    pub fn new(history_service: Arc<dyn HistoryService>, bypass_list: Arc<RwLock<Vec<BypassHostEntry>>>) -> Self {
        let mut state = TableState::default();
        state.select(Some(0));

        Self {
            history_service,
            state,
            modal: ModalType::None,
            filter_modal: FilterModal::new(),
            bypass_modal: None,
            bypass_list,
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

    /// 增量添加条目到缓存
    pub async fn on_entry_added(&mut self, id: &str) {
        if let Ok(Some(entry)) = self.history_service.get(id).await {
            // 避免重复
            if !self.entries_cache.iter().any(|e| e.id == id) {
                self.entries_cache.push(entry);
            }
        }
    }

    /// 增量更新缓存中的条目
    pub async fn on_entry_updated(&mut self, id: &str) {
        if let Ok(Some(entry)) = self.history_service.get(id).await {
            if let Some(existing) = self.entries_cache.iter_mut().find(|e| e.id == id) {
                *existing = entry;
            }
        }
    }

    /// 从缓存中移除条目
    pub fn on_entry_removed(&mut self, id: &str) {
        self.entries_cache.retain(|e| e.id != id);
    }

    /// 清空缓存
    pub fn on_cleared(&mut self) {
        self.entries_cache.clear();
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

    /// 检查是否有模态框活动
    pub fn is_modal_active(&self) -> bool {
        self.modal != ModalType::None
    }

    /// 关闭模态框
    pub fn close_modal(&mut self) {
        self.modal = ModalType::None;
        self.bypass_modal = None;
    }

    /// 打开绕过主机列表弹窗
    pub fn open_bypass(&mut self) {
        self.modal = ModalType::Bypass;
        self.bypass_modal = Some(BypassModal::new(self.bypass_list.clone()));
    }

    /// 获取绕过主机列表引用
    pub fn bypass_list(&self) -> Arc<RwLock<Vec<BypassHostEntry>>> {
        self.bypass_list.clone()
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
            crate::shared::empty_state::render_empty_view(
                f, area, " History ", THEME.border,
                "No requests captured yet",
                &[
                    ("Space+?", " to show help"),
                    ("Space+f", " to open filter"),
                    ("Space+p", " to edit bypass hosts"),
                    ("Space+i", " to toggle intercept"),
                ],
            );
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
        const POPUP_W: u16 = 66;
        let row_count = 11u16;
        let popup_w = area.width.min(POPUP_W);
        let popup_h = row_count.min(area.height.saturating_sub(4));
        let x = area.x + (area.width.saturating_sub(popup_w)) / 2;
        let y = area.y + (area.height.saturating_sub(popup_h)) / 2;
        let popup = Rect::new(x, y, popup_w, popup_h);

        f.render_widget(Clear, popup);
        let bg = Block::default().style(Style::default().bg(THEME.popup_bg));
        f.render_widget(bg, popup);

        let outer = Block::default()
            .title(" Filter ")
            .title_style(THEME.popup_title)
            .borders(Borders::ALL)
            .border_style(THEME.popup_border);
        f.render_widget(&outer, popup);
        let inner = outer.inner(popup);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(1),
                Constraint::Length(1),
            ])
            .split(inner);

        let active = self.filter_modal.active_field;

        let mut lines: Vec<Line> = Vec::new();

        macro_rules! input_line {
            ($idx:expr, $pre:expr, $input:expr) => {{
                let is_active = active == $idx;
                let st = if is_active { THEME.highlight } else { THEME.label };
                let txt = if is_active { THEME.value } else { THEME.secondary };
                let (b, c, a) = $input.split_at_cursor();
                let cur_ch = c.map(|c| c.to_string());
                let (cur_txt, cur_st) = if is_active {
                    (cur_ch.unwrap_or_else(|| " ".to_string()), txt.reversed())
                } else {
                    (cur_ch.unwrap_or_default(), txt)
                };
                Line::from(vec![
                    Span::styled($pre, st),
                    Span::styled(b, txt),
                    Span::styled(cur_txt, cur_st),
                    Span::styled(a, txt),
                ])
            }};
        }

        lines.push(input_line!(0, "Search:   ", &self.filter_modal.text_filter));
        lines.push(input_line!(1, "Host:     ", &self.filter_modal.host_filter));
        lines.push(input_line!(2, "Params:   ", &self.filter_modal.params_filter));
        lines.push(input_line!(3, "Size Min: ", &self.filter_modal.size_min));
        lines.push(input_line!(4, "     Max: ", &self.filter_modal.size_max));
        lines.push(input_line!(5, "Ext Show: ", &self.filter_modal.extension_show));
        lines.push(input_line!(6, "    Hide: ", &self.filter_modal.extension_hide));

        let content = Paragraph::new(lines).style(THEME.value);
        f.render_widget(content, chunks[0]);

        let help = Line::from(vec![
            Span::styled(" j/k ", THEME.shortcut_key),
            Span::raw("nav  "),
            Span::styled("^r ", THEME.shortcut_key),
            Span::raw("reset  "),
            Span::styled("^u ", THEME.shortcut_key),
            Span::raw("clear  "),
            Span::styled("Tab ", THEME.shortcut_key),
            Span::raw("sw  "),
            Span::styled("Esc ", THEME.shortcut_key),
            Span::raw("close  "),
            Span::styled("Page 1/2", THEME.secondary),
        ]);
        let status = Paragraph::new(help).style(THEME.secondary);
        f.render_widget(status, chunks[1]);
    }

    /// 渲染筛选弹窗的第二页（Checkbox 按钮式）
    fn render_filter_checkbox_page(&self, f: &mut Frame, area: Rect) {
        const POPUP_W: u16 = 66;
        let row_count = 10u16;
        let popup_w = area.width.min(POPUP_W);
        let popup_h = row_count.min(area.height.saturating_sub(4));
        let x = area.x + (area.width.saturating_sub(popup_w)) / 2;
        let y = area.y + (area.height.saturating_sub(popup_h)) / 2;
        let popup = Rect::new(x, y, popup_w, popup_h);

        f.render_widget(Clear, popup);
        let bg = Block::default().style(Style::default().bg(THEME.popup_bg));
        f.render_widget(bg, popup);

        let outer = Block::default()
            .title(" Filter ")
            .title_style(THEME.popup_title)
            .borders(Borders::ALL)
            .border_style(THEME.popup_border);
        f.render_widget(&outer, popup);
        let inner = outer.inner(popup);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(1),
                Constraint::Length(1),
            ])
            .split(inner);

        let mut lines: Vec<Line> = Vec::new();

        let methods = FilterModal::method_options();
        let status_ranges = FilterModal::status_range_options();
        let mime_list = FilterModal::mime_type_options();
        const METHODS_PER_ROW: usize = 4;
        let method_rows = (methods.len() + METHODS_PER_ROW - 1) / METHODS_PER_ROW;
        const MIME_PER_ROW: usize = 4;
        let mime_rows = (mime_list.len() + MIME_PER_ROW - 1) / MIME_PER_ROW;
        const CELL_W: usize = 14;
        let pad_w = CELL_W - 2;

        let method_all = self.filter_modal.group_all_selected("method");
        let status_all = self.filter_modal.group_all_selected("status");
        let mime_all = self.filter_modal.group_all_selected("mime");

        let default_fg = THEME.value.fg.unwrap_or(Color::White);
        let ansi_green = THEME.ansi_green;

        // Method rows
        for r in 0..method_rows {
            let mut spans: Vec<Span> = if r == 0 {
                let lbl_st = if method_all { Style::default().fg(THEME.popup_bg).bg(THEME.ansi_green) } else { THEME.label };
                vec![Span::styled("Method  ", lbl_st)]
            } else {
                vec![Span::styled("        ", THEME.secondary)]
            };
            for c in 0..METHODS_PER_ROW {
                let idx = r * METHODS_PER_ROW + c;
                if idx >= methods.len() { break; }
                let sel = self.filter_modal.selected_methods.contains(methods[idx]);
                let cur = self.filter_modal.cursor_row == r && self.filter_modal.cursor_item == c;
                let bg = if cur { THEME.cursor_highlight_bg } else { THEME.popup_bg };
                let (fg, bold) = if method_all { if sel { (ansi_green, true) } else { (ansi_green, false) } } else if sel { (ansi_green, false) } else { (default_fg, false) };
                let mut st = Style::default().fg(fg).bg(bg);
                if bold { st = st.add_modifier(Modifier::BOLD); }
                let style = st;
                spans.push(Span::styled(format!(" {:pad_w$} ", methods[idx], pad_w = pad_w), style));
            }
            lines.push(Line::from(spans));
        }

        // Status row
        let status_row = method_rows;
        {
            let lbl_st = if status_all { Style::default().fg(THEME.popup_bg).bg(THEME.ansi_green) } else { THEME.label };
            let mut spans = vec![Span::styled("Status  ", lbl_st)];
            for (i, r) in status_ranges.iter().enumerate() {
                let sel = self.filter_modal.selected_status_ranges.contains(&r.to_string());
                let cur = self.filter_modal.cursor_row == status_row && self.filter_modal.cursor_item == i;
                let bg = if cur { THEME.cursor_highlight_bg } else { THEME.popup_bg };
                let (fg, bold) = if status_all { if sel { (ansi_green, true) } else { (ansi_green, false) } } else if sel { (ansi_green, false) } else { (default_fg, false) };
                let mut style = Style::default().fg(fg).bg(bg);
                if bold { style = style.add_modifier(Modifier::BOLD); }
                spans.push(Span::styled(format!(" {:pad_w$} ", r, pad_w = pad_w), style));
            }
            lines.push(Line::from(spans));
        }

        // MIME rows
        for r in 0..mime_rows {
            let mut spans: Vec<Span> = if r == 0 {
                let lbl_st = if mime_all { Style::default().fg(THEME.popup_bg).bg(THEME.ansi_green) } else { THEME.label };
                vec![Span::styled("MIME    ", lbl_st)]
            } else {
                vec![Span::styled("        ", THEME.secondary)]
            };
            for c in 0..MIME_PER_ROW {
                let idx = r * MIME_PER_ROW + c;
                if idx >= mime_list.len() { break; }
                let sel = self.filter_modal.selected_mime_types.contains(mime_list[idx]);
                let cur = self.filter_modal.cursor_row == status_row + 1 + r && self.filter_modal.cursor_item == c;
                let bg = if cur { THEME.cursor_highlight_bg } else { THEME.popup_bg };
                let (fg, bold) = if mime_all { if sel { (ansi_green, true) } else { (ansi_green, false) } } else if sel { (ansi_green, false) } else { (default_fg, false) };
                let mut style = Style::default().fg(fg).bg(bg);
                if bold { style = style.add_modifier(Modifier::BOLD); }
                spans.push(Span::styled(format!(" {:pad_w$} ", mime_list[idx], pad_w = pad_w), style));
            }
            lines.push(Line::from(spans));
        }

        let content = Paragraph::new(lines).style(THEME.value);
        f.render_widget(content, chunks[0]);

        let help = Line::from(vec![
            Span::styled(" ^h/j/k/l ", THEME.shortcut_key),
            Span::raw("nav  "),
            Span::styled("^a ", THEME.shortcut_key),
            Span::raw("all  "),
            Span::styled("Enter ", THEME.shortcut_key),
            Span::raw("tog  "),
            Span::styled("Tab ", THEME.shortcut_key),
            Span::raw("sw  "),
            Span::styled("Esc ", THEME.shortcut_key),
            Span::raw("close  "),
            Span::styled("Page 2/2", THEME.secondary),
        ]);
        let status = Paragraph::new(help).style(THEME.secondary);
        f.render_widget(status, chunks[1]);
    }

}

impl View for HistoryView {
    fn render(&self, f: &mut Frame, area: Rect) {
        self.render_list(f, area);

        if self.modal == ModalType::Filter {
            self.render_filter_modal(f, area);
        } else if self.modal == ModalType::Bypass {
            if let Some(ref modal) = self.bypass_modal {
                modal.render(f, area);
            }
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
                        self.pending_clear = true;
                    }
                    _ => {}
                }
            }
            ModalType::Bypass => {
                match event.code {
                    KeyCode::Esc => {
                        self.close_modal();
                    }
                    _ => {
                        if let Some(ref mut modal) = self.bypass_modal {
                            modal.handle_input(&event);
                        }
                    }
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
                    KeyCode::Char(c) if event.modifiers.contains(KeyModifiers::CONTROL) => {
                        match c {
                            'u' => {
                                if self.filter_modal.current_page == 0 {
                                    let active = self.filter_modal.get_active_input();
                                    active.handle_key(KeyCode::Char('u'), true, false);
                                }
                            }
                            'h' => {
                                if self.filter_modal.current_page == 1 && self.filter_modal.cursor_item > 0 {
                                    self.filter_modal.cursor_item -= 1;
                                }
                            }
                            'j' => {
                                if self.filter_modal.current_page == 0 {
                                    self.filter_modal.navigate_fields('j');
                                } else {
                                    let max = self.filter_modal.max_checkbox_row();
                                    if self.filter_modal.cursor_row < max {
                                        self.filter_modal.cursor_row += 1;
                                        self.filter_modal.cursor_item = 0;
                                    }
                                }
                            }
                            'k' => {
                                if self.filter_modal.current_page == 0 {
                                    self.filter_modal.navigate_fields('k');
                                } else if self.filter_modal.cursor_row > 0 {
                                    self.filter_modal.cursor_row -= 1;
                                    self.filter_modal.cursor_item = 0;
                                }
                            }
                            'l' => {
                                if self.filter_modal.current_page == 1 {
                                    let max = self.filter_modal.get_row_item_count(self.filter_modal.cursor_row).saturating_sub(1);
                                    if self.filter_modal.cursor_item < max {
                                        self.filter_modal.cursor_item += 1;
                                    }
                                }
                            }
                            'r' => {
                                if self.filter_modal.current_page == 0 {
                                    match self.filter_modal.active_field {
                                        5 => self.filter_modal.extension_show.buffer = "asp,aspx,jsp,php".to_string(),
                                        6 => self.filter_modal.extension_hide.buffer = "png,ico,css,woff,woff2,ttf,svg".to_string(),
                                        _ => {}
                                    }
                                }
                            }
                            'a' => {
                                if self.filter_modal.current_page == 1 {
                                    self.filter_modal.toggle_select_all();
                                }
                            }
                            _ => {}
                        }
                    }
                    KeyCode::Enter => {
                        if self.filter_modal.current_page == 1 {
                            self.filter_modal.toggle_current_item();
                        }
                    }
                    _ => {
                        if self.filter_modal.current_page == 0 {
                            let active = self.filter_modal.get_active_input();
                            active.handle_key(event.code, false, false);
                        }
                    }
                }
            }

        }
        Ok(())
    }

    fn name(&self) -> &str {
        "History"
    }

    fn help_entries(&self) -> Vec<(String, String)> {
        match self.modal {
            ModalType::None => vec![
                ("j/↓".into(),     "Navigate down".into()),
                ("k/↑".into(),     "Navigate up".into()),
                ("Enter".into(),   "View Details".into()),
                ("Space+r".into(), "Send to Replay".into()),
                ("^C".into(),      "Clear history".into()),
                ("Space+f".into(), "Open filter".into()),
                ("Space+p".into(), "Bypass hosts".into()),
            ],
            ModalType::Filter => vec![
                ("Esc".into(),  "Close filter".into()),
                ("Tab".into(),  "Toggle page".into()),
                ("Enter".into(),"Toggle checkbox".into()),
            ],
            ModalType::Bypass => vec![
                ("Esc".into(),     "Close".into()),
                ("Ctrl+j/k".into(),"Navigate".into()),
                ("Enter".into(),   "Toggle/Add".into()),
                ("Bksp".into(),    "Delete entry".into()),
            ],
        }
    }
}
