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

}


