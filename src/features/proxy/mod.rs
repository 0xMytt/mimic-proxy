//! 代理服务模块
//!
//! 提供 HTTP 代理功能，包括请求拦截、转发、TLS 处理等

pub mod service;
pub mod intercept_queue;

pub use service::{ProxyService, ProxyServiceImpl};
pub use intercept_queue::{InterceptQueue, InterceptAction, InterceptedRequest};
