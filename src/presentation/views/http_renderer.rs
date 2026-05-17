//! HTTP 数据包渲染器
//!
//! 提供统一的 HTTP 请求/响应渲染功能

use indexmap::IndexMap;
use ratatui::style::Color;

use crate::shared::infrastructure::theme::THEME;

/// HTTP 渲染器
pub struct HttpRenderer;

impl HttpRenderer {
    /// 格式化 HTTP 请求为可编辑文本
    pub fn format_request_for_edit(
        method: &str,
        request_url: &str,
        headers: &IndexMap<String, String>,
        body: &[u8],
    ) -> String {
        let mut content = format!("{} {} HTTP/1.1\r\n", method, request_url);
        for (name, value) in headers.iter() {
            content.push_str(&format!("{}: {}\r\n", name, value));
        }
        content.push_str("\r\n");
        if !body.is_empty() {
            let body_str = String::from_utf8_lossy(body);
            content.push_str(&body_str);
        }
        content
    }

    /// 格式化 HTTP 响应为显示文本
    pub fn format_response_for_display(
        status: u16,
        headers: &IndexMap<String, String>,
        body: &[u8],
    ) -> String {
        let status_text = Self::get_status_text(status);
        let mut content = format!("HTTP/1.1 {} {}\r\n", status, status_text);
        for (name, value) in headers.iter() {
            content.push_str(&format!("{}: {}\r\n", name, value));
        }
        content.push_str("\r\n");
        if !body.is_empty() {
            let body_str = String::from_utf8_lossy(body);
            content.push_str(&body_str);
        }
        content
    }

    pub fn get_method_color(method: &str) -> Color {
        THEME.get_method_color(method)
    }

    pub fn get_status_color(status: u16) -> Color {
        THEME.get_status_color(status)
    }

    /// 获取 HTTP 状态码对应的文本描述
    pub fn get_status_text(status: u16) -> &'static str {
        match status {
            100 => "Continue",
            101 => "Switching Protocols",
            200 => "OK",
            201 => "Created",
            204 => "No Content",
            301 => "Moved Permanently",
            302 => "Found",
            304 => "Not Modified",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            500 => "Internal Server Error",
            502 => "Bad Gateway",
            503 => "Service Unavailable",
            _ => "Unknown",
        }
    }
}
