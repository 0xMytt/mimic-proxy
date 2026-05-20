//! 智能补全系统
//!
//! 为 HTTP header name/value 提供智能补全功能

use crate::features::vim_editor::completion_data::{get_header_name_completions, get_header_value_completions};

/// 补全项
#[derive(Debug, Clone)]
pub struct CompletionItem {
    /// 显示文本
    pub text: String,
    /// 实际插入的文本（可能不同，比如带引号）
    pub insert_text: String,
    /// 匹配的前缀长度（用于高亮）
    pub prefix_len: usize,
}

impl CompletionItem {
    fn new(text: impl Into<String>, prefix_len: usize) -> Self {
        let text_str = text.into();
        Self {
            insert_text: text_str.clone(),
            text: text_str,
            prefix_len,
        }
    }

    fn with_insert_text(mut self, insert_text: impl Into<String>) -> Self {
        self.insert_text = insert_text.into();
        self
    }
}

/// 补全类型
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionKind {
    /// Header name 补全
    HeaderName,
    /// Header value补全
    HeaderValue { header_name: String },
}

/// 补全状态
#[derive(Debug, Clone)]
pub struct CompletionState {
    /// 补全类型
    pub kind: CompletionKind,
    /// 候选项列表
    pub items: Vec<CompletionItem>,
    /// 当前选中的索引
    pub selected_index: usize,
    /// 补全触发的行
    pub trigger_line: usize,
    /// 补全触发的列
    pub trigger_col: usize,
}

impl CompletionState {
    /// 触发 Header name 补全
    pub fn trigger_header_name(prefix: &str, line: usize, col: usize) -> Option<Self> {
        if prefix.is_empty() {
            return None;
        }

        let prefix_lower = prefix.to_lowercase();
        let items: Vec<CompletionItem> = get_header_name_completions()
            .into_iter()
            .filter(|name| name.to_lowercase().starts_with(&prefix_lower))
            .map(|name| CompletionItem::new(name, prefix.len()))
            .collect();

        if items.is_empty() {
            return None;
        }

        Some(Self {
            kind: CompletionKind::HeaderName,
            items,
            selected_index: 0,
            trigger_line: line,
            trigger_col: col,
        })
    }

    /// 触发 Header value 补全
    pub fn trigger_header_value(header_name: &str, prefix: &str, line: usize, col: usize) -> Option<Self> {
        let completions = get_header_value_completions(header_name);
        if completions.is_empty() {
            return None;
        }

        let prefix_lower = prefix.to_lowercase();
        let items: Vec<CompletionItem> = completions
            .into_iter()
            .filter(|value| value.to_lowercase().starts_with(&prefix_lower))
            .map(|value| CompletionItem::new(value, prefix.len()))
            .collect();

        if items.is_empty() {
            return None;
        }

        // 如果是 Authorization，添加常用的 token 格式
        let items = if header_name.to_lowercase() == "authorization" {
            items.into_iter().map(|mut item| {
                if item.text == "Basic" || item.text == "Bearer" || item.text == "Digest" {
                    // 为这些类型添加模板
                    item.insert_text = format!("{} <token>", item.text);
                }
                item
            }).collect()
        } else {
            items
        };

        Some(Self {
            kind: CompletionKind::HeaderValue { header_name: header_name.to_string() },
            items,
            selected_index: 0,
            trigger_line: line,
            trigger_col: col,
        })
    }

    /// 获取当前选中的项
    pub fn selected_item(&self) -> Option<&CompletionItem> {
        self.items.get(self.selected_index)
    }

    /// 选择上一项
    pub fn select_previous(&mut self) {
        if self.selected_index > 0 {
            self.selected_index -= 1;
        } else {
            // 循环到最后一项
            self.selected_index = self.items.len().saturating_sub(1);
        }
    }

    /// 选择下一项
    pub fn select_next(&mut self) {
        if self.selected_index + 1 < self.items.len() {
            self.selected_index += 1;
        } else {
            // 循环到第一项
            self.selected_index = 0;
        }
    }

    /// 获取可见范围（最多显示 8 项）
    pub fn visible_range(&self) -> (usize, usize) {
        let window_size = 8;
        let start = if self.items.len() <= window_size {
            0
        } else if self.selected_index >= window_size - 1 {
            (self.selected_index + 1).saturating_sub(window_size)
        } else {
            0
        };
        let end = (start + window_size).min(self.items.len());
        (start, end)
    }
}
