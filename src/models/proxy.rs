//! 代理相关数据模型

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// 代理状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyStatus {
    /// 已停止
    Stopped,
    /// 运行中
    Running,
    /// 错误状态
    Error,
}

impl Default for ProxyStatus {
    fn default() -> Self {
        Self::Stopped
    }
}

/// 拦截状态
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterceptState {
    /// 未启用拦截
    Disabled,
    /// 启用拦截
    Enabled,
}

impl Default for InterceptState {
    fn default() -> Self {
        Self::Disabled
    }
}

/// 请求信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestInfo {
    /// 唯一标识符
    pub id: String,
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
    /// 请求头
    pub headers: IndexMap<String, String>,
    /// 请求体
    pub body: Vec<u8>,
    /// 时间戳
    pub timestamp: i64,
    /// 是否被拦截
    pub intercepted: bool,
}

impl RequestInfo {
    /// 创建新的请求信息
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
            method,
            url,
            host,
            path,
            query_string,
            headers: IndexMap::new(),
            body: Vec::new(),
            timestamp: chrono::Utc::now().timestamp(),
            intercepted: false,
        }
    }

    /// 设置请求头
    pub fn with_headers(mut self, headers: IndexMap<String, String>) -> Self {
        self.headers = headers;
        self
    }

    /// 设置请求体
    pub fn with_body(mut self, body: Vec<u8>) -> Self {
        self.body = body;
        self
    }

    /// 标记为被拦截
    pub fn mark_intercepted(mut self) -> Self {
        self.intercepted = true;
        self
    }

    /// 获取请求体的字符串表示
    pub fn body_as_string(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }

    /// 获取指定请求头的值
    pub fn get_header(&self, name: &str) -> Option<&String> {
        self.headers.get(&name.to_lowercase())
            .or_else(|| self.headers.get(name))
    }
}

/// 响应信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseInfo {
    /// 对应的请求 ID
    pub request_id: String,
    /// HTTP 状态码
    pub status: u16,
    /// 响应头
    pub headers: IndexMap<String, String>,
    /// 响应体
    pub body: Vec<u8>,
    /// 时间戳
    pub timestamp: i64,
    /// 内容长度
    pub content_length: Option<usize>,
    /// 内容类型
    pub content_type: Option<String>,
}

impl ResponseInfo {
    /// 创建新的响应信息
    pub fn new(request_id: String, status: u16) -> Self {
        Self {
            request_id,
            status,
            headers: IndexMap::new(),
            body: Vec::new(),
            timestamp: chrono::Utc::now().timestamp(),
            content_length: None,
            content_type: None,
        }
    }

    /// 设置响应头
    pub fn with_headers(mut self, headers: IndexMap<String, String>) -> Self {
        // 提取常用元数据
        self.content_length = headers.get("content-length")
            .and_then(|v| v.parse().ok());
        self.content_type = headers.get("content-type").cloned();

        self.headers = headers;
        self
    }

    /// 设置响应体
    pub fn with_body(mut self, body: Vec<u8>) -> Self {
        self.content_length = Some(body.len());
        self.body = body;
        self
    }

    /// 获取响应体的字符串表示
    pub fn body_as_string(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }

    /// 判断是否为 HTML 响应
    pub fn is_html(&self) -> bool {
        self.content_type.as_ref()
            .map(|ct| ct.to_lowercase().contains("text/html"))
            .unwrap_or(false)
    }

    /// 获取指定响应头的值
    pub fn get_header(&self, name: &str) -> Option<&String> {
        self.headers.get(&name.to_lowercase())
            .or_else(|| self.headers.get(name))
    }
}

/// 完整的 HTTP 交换记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpExchange {
    /// 请求信息
    pub request: RequestInfo,
    /// 响应信息（可能为空）
    pub response: Option<ResponseInfo>,
}

impl HttpExchange {
    /// 创建新的 HTTP 交换记录
    pub fn new(request: RequestInfo) -> Self {
        Self {
            request,
            response: None,
        }
    }

    /// 设置响应
    pub fn with_response(mut self, response: ResponseInfo) -> Self {
        self.response = Some(response);
        self
    }

    /// 获取状态码
    pub fn status(&self) -> Option<u16> {
        self.response.as_ref().map(|r| r.status)
    }

    /// 判断是否有响应
    pub fn has_response(&self) -> bool {
        self.response.is_some()
    }
}
