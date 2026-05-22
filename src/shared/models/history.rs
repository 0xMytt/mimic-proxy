//! 历史记录数据模型

use chrono::{DateTime, Utc};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// 历史记录条目
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// 唯一标识符
    pub id: String,
    /// 序列ID（从1开始递增）
    pub seq_id: usize,
    /// 时间戳
    pub timestamp: DateTime<Utc>,
    /// HTTP 方法
    pub method: String,
    /// 完整 URL
    pub url: String,
    /// 主机名
    pub host: String,
    /// 路径
    pub path: String,
    /// 查询字符串
    pub query_string: String,
    /// HTTP 状态码
    pub status: Option<u16>,
    /// 请求头
    pub request_headers: IndexMap<String, String>,
    /// 请求体
    pub request_body: Vec<u8>,
    /// 响应头
    pub response_headers: IndexMap<String, String>,
    /// 响应体
    pub response_body: Vec<u8>,
    /// 内容长度
    pub content_length: Option<usize>,
    /// 内容类型
    pub content_type: Option<String>,
    /// 页面标题（HTML）
    pub title: Option<String>,
    /// HTTP 版本
    pub http_version: String,
    /// 是否被拦截
    pub intercepted: bool,
    /// 是否被丢弃
    pub dropped: bool,
}

impl HistoryEntry {
    /// 创建新的历史记录条目
    pub fn new(id: String, method: String, url: String) -> Self {
        // 解析 URL
        let parsed = url::Url::parse(&url);
        let (host, path, query_string) = if let Ok(parsed) = parsed {
            (
                parsed.host_str().unwrap_or("").to_string(),
                parsed.path().to_string(),
                parsed.query().unwrap_or("").to_string(),
            )
        } else {
            (url.clone(), "/".to_string(), String::new())
        };

        Self {
            id,
            seq_id: 0, // 0 表示未分配，由仓库在保存时分配
            timestamp: Utc::now(),
            method,
            url,
            host,
            path,
            query_string,
            status: None,
            request_headers: IndexMap::new(),
            request_body: Vec::new(),
            response_headers: IndexMap::new(),
            response_body: Vec::new(),
            content_length: None,
            content_type: None,
            title: None,
            http_version: "HTTP/1.1".to_string(),
            intercepted: false,
            dropped: false,
        }
    }

    /// 设置请求信息
    pub fn with_request(mut self, headers: IndexMap<String, String>, body: Vec<u8>) -> Self {
        self.request_headers = headers.clone();

        // 如果 URL 解析失败导致 host 被设置为完整 URL（常见的代理场景：请求行只是路径）
        // 则从 headers 中的 Host 头提取正确的 host
        if self.host == self.url || self.host.is_empty() {
            if let Some(host_header) = headers.get("host").or_else(|| headers.get("Host")) {
                self.host = host_header.clone();
            }
        }

        self.request_body = body;
        self
    }

    /// 设置 HTTP 版本
    pub fn with_http_version(mut self, version: hyper::Version) -> Self {
        self.http_version = match version {
            hyper::Version::HTTP_2 => "HTTP/2".to_string(),
            hyper::Version::HTTP_3 => "HTTP/3".to_string(),
            _ => "HTTP/1.1".to_string(),
        };
        self
    }

    /// 设置响应信息
    pub fn with_response(mut self, status: u16, headers: IndexMap<String, String>, body: Vec<u8>) -> Self {
        self.status = Some(status);
        self.response_headers = headers.clone();
        self.response_body = body.clone();
        self.content_length = Some(body.len());

        // 提取 Content-Type（不区分大小写）
        self.content_type = headers.iter()
            .find(|(k, _)| k.to_lowercase() == "content-type")
            .map(|(_, v)| v.clone());

        // 解析 HTML 标题
        if self.is_html() {
            self.title = self.parse_html_title(&body);
        }

        self
    }

    /// 标记为被拦截
    pub fn mark_intercepted(mut self) -> Self {
        self.intercepted = true;
        self
    }

    /// 标记为被丢弃
    pub fn mark_dropped(mut self) -> Self {
        self.dropped = true;
        self
    }

    /// 判断是否为 HTML 响应
    pub fn is_html(&self) -> bool {
        self.content_type.as_ref()
            .map(|ct| ct.to_lowercase().contains("text/html"))
            .unwrap_or(false)
    }

    /// 从 HTML 中解析 title
    fn parse_html_title(&self, body: &[u8]) -> Option<String> {
        if body.is_empty() {
            return None;
        }

        let html = String::from_utf8(body.to_vec()).ok()?;

        // 简单的 HTML title 解析
        let start = html.find("<title>")? + 7;
        let end = html.find("</title>")?;

        if end > start {
            Some(html[start..end].trim().to_string())
        } else {
            None
        }
    }

    /// 获取显示用的摘要
    pub fn summary(&self) -> String {
        format!(
            "{} {} - {}",
            self.method,
            self.url,
            self.status.map_or("Pending".to_string(), |s| s.to_string())
        )
    }

    /// 获取请求体的字符串表示
    pub fn request_body_as_string(&self) -> String {
        String::from_utf8_lossy(&self.request_body).to_string()
    }

    /// 获取响应体的字符串表示
    pub fn response_body_as_string(&self) -> String {
        String::from_utf8_lossy(&self.response_body).to_string()
    }
}

/// 历史记录过滤器
#[derive(Debug, Clone, Default)]
pub struct HistoryFilter {
    /// 搜索关键词
    pub query: Option<String>,
    /// HTTP 方法过滤
    pub method: Option<String>,
    /// 主机过滤
    pub host: Option<String>,
    /// 状态码过滤
    pub status: Option<u16>,
    /// 是否仅显示被拦截的
    pub intercepted_only: bool,
}

impl HistoryFilter {
    /// 创建新的过滤器
    pub fn new() -> Self {
        Self::default()
    }

    /// 设置搜索关键词
    pub fn with_query(mut self, query: String) -> Self {
        self.query = Some(query);
        self
    }

    /// 设置方法过滤
    pub fn with_method(mut self, method: String) -> Self {
        self.method = Some(method);
        self
    }

    /// 设置主机过滤
    pub fn with_host(mut self, host: String) -> Self {
        self.host = Some(host);
        self
    }

    /// 设置状态码过滤
    pub fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// 设置仅显示被拦截的
    pub fn intercepted_only(mut self) -> Self {
        self.intercepted_only = true;
        self
    }

    /// 测试条目是否匹配过滤器
    pub fn matches(&self, entry: &HistoryEntry) -> bool {
        // 拦截过滤
        if self.intercepted_only && !entry.intercepted {
            return false;
        }

        // 状态码过滤
        if let Some(status) = self.status {
            if entry.status != Some(status) {
                return false;
            }
        }

        // 方法过滤
        if let Some(method) = &self.method {
            if entry.method != *method {
                return false;
            }
        }

        // 主机过滤
        if let Some(host) = &self.host {
            if !entry.host.contains(host) {
                return false;
            }
        }

        // 关键词过滤
        if let Some(query) = &self.query {
            let query_lower = query.to_lowercase();
            let matches = entry.method.to_lowercase().contains(&query_lower)
                || entry.url.to_lowercase().contains(&query_lower)
                || entry.host.to_lowercase().contains(&query_lower)
                || entry.path.to_lowercase().contains(&query_lower);

            if !matches {
                return false;
            }
        }

        true
    }
}
