//! 语法高亮模块
//!
//! 包括 HTTP 消息整体高亮和各 Content-Type body 子高亮器

use std::collections::HashMap;
use ratatui::text::{Line, Span};

pub mod http;
pub mod json;
pub mod form;
pub mod xml;
pub mod plain;
pub mod syntax_http;

/// 对完整 HTTP 消息进行语法高亮（包括 start line / headers / body）
/// 返回 None 表示该内容不是 HTTP 消息
pub fn highlight_http(http_message: &str) -> Option<Vec<Line<'static>>> {
    http::highlight(http_message)
}

/// 按行缓存 HTTP 高亮结果（供编辑器逐行渲染）
/// 返回 None 表示该内容不是 HTTP 消息
pub fn highlight_http_cached(http_message: &str) -> Option<HashMap<usize, Vec<Span<'static>>>> {
    http::highlight_with_cache(http_message)
}

/// 判断文本是否为 HTTP 消息
pub fn is_http_message(text: &str) -> bool {
    http::is_http_message(text)
}

/// 根据 Content-Type 对 body 内容进行语法高亮（全文）
pub fn highlight_body(content_type: &str, body: &str) -> Vec<Line<'static>> {
    let ct = content_type.to_lowercase();

    if ct.contains("json") || ct.contains("javascript") {
        json::highlight(body)
    } else if ct.contains("x-www-form-urlencoded") {
        form::highlight(body)
    } else if ct.contains("xml") || ct.contains("soap") || ct.contains("html") {
        xml::highlight(body)
    } else {
        plain::highlight(body)
    }
}

/// 按行缓存高亮结果（供编辑器逐行渲染）
pub fn highlight_body_cached(content_type: &str, body: &str) -> HashMap<usize, Vec<Span<'static>>> {
    let ct = content_type.to_lowercase();

    if ct.contains("json") || ct.contains("javascript") {
        json::highlight_with_cache(body)
    } else if ct.contains("x-www-form-urlencoded") {
        let lines = form::highlight(body);
        lines.into_iter().enumerate().map(|(i, line)| {
            (i, line.into_iter().map(|s| s).collect())
        }).collect()
    } else if ct.contains("xml") || ct.contains("soap") || ct.contains("html") {
        let lines = xml::highlight(body);
        lines.into_iter().enumerate().map(|(i, line)| {
            (i, line.into_iter().map(|s| s).collect())
        }).collect()
    } else {
        let lines = plain::highlight(body);
        lines.into_iter().enumerate().map(|(i, line)| {
            (i, line.into_iter().map(|s| s).collect())
        }).collect()
    }
}

/// 根据 Content-Type 对单行 body 进行语法高亮
pub fn highlight_body_line(content_type: &str, line: &str) -> Vec<Span<'static>> {
    let ct = content_type.to_lowercase();

    if ct.contains("json") || ct.contains("javascript") {
        json::highlight_line(line)
    } else if ct.contains("x-www-form-urlencoded") {
        form::highlight_line(line)
    } else if ct.contains("xml") || ct.contains("soap") || ct.contains("html") {
        xml::highlight_line(line)
    } else {
        plain::highlight_line(line)
    }
}
