//! 代理服务
//!
//! 负责HTTP代理的核心业务逻辑
//! 借鉴 http-mitm-proxy，使用新的 MITM 代理引擎

use anyhow::Result;
use async_trait::async_trait;
use bytes::Bytes;
use http_body_util::{BodyExt, combinators::BoxBody};
use hyper::{Request, Response, StatusCode};
use hyper::service::service_fn;
use hyper::body::Incoming;
use indexmap::IndexMap;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{RwLock, oneshot};
use moka::sync::Cache;
use regex::Regex;

use crate::shared::infrastructure::{
    Logger, LogContext, EventBus, AppEvent,
    proxy_engine::{MitmProxyEngine, ProxyClient, create_ca_issuer, RemoteAddr},
};
use crate::shared::models::{RequestInfo, ResponseInfo, ProxyStatus, HistoryEntry, BypassHostEntry};
use crate::shared::repository::HistoryRepository;
use crate::features::proxy::{InterceptQueue, InterceptedRequest, InterceptAction};

/// 代理服务接口
#[async_trait]
pub trait ProxyService: Send + Sync {
    /// 启动代理服务器
    async fn start(&self, bypass_list: Arc<std::sync::RwLock<Vec<BypassHostEntry>>>) -> Result<()>;

    /// 停止代理服务器
    async fn stop(&self) -> Result<()>;

    /// 获取当前状态
    async fn status(&self) -> ProxyStatus;

    /// 检查拦截模式是否启用
    async fn is_intercept_enabled(&self) -> bool;

    /// 设置拦截状态
    async fn set_intercept(&self, enabled: bool) -> Result<()>;

    /// 转发请求
    async fn forward_request(&self, request: RequestInfo) -> Result<ResponseInfo>;

    /// 丢弃请求
    async fn drop_request(&self, id: &str) -> Result<()>;

    /// 修改并转发请求
    async fn modify_request(&self, request: RequestInfo) -> Result<ResponseInfo>;

    /// 获取拦截队列
    async fn get_intercept_queue(&self) -> Option<Arc<InterceptQueue>>;

    /// 获取下一个被拦截的请求
    async fn get_next_intercepted(&self) -> Option<InterceptedRequest>;

    /// 获取 CA 证书 PEM
    async fn get_ca_cert(&self) -> Option<String>;

    /// 导出 CA 证书到文件
    async fn export_ca_cert(&self, path: &str) -> Result<()>;

}

/// 代理服务实现
pub struct ProxyServiceImpl {
    logger: Arc<dyn Logger>,
    event_bus: EventBus,
    history_repo: Arc<dyn HistoryRepository>,
    listen_addr: String,
    listen_port: u16,
    intercept_enabled: Arc<RwLock<bool>>,
    is_running: Arc<RwLock<bool>>,
    /// 用于存储启动的任务句柄，方便停止时取消
    task_handle: Arc<RwLock<Option<tokio::task::JoinHandle<()>>>>,
    /// 拦截队列
    intercept_queue: Arc<InterceptQueue>,
    /// CA 证书签发者
    root_issuer: Option<Arc<rcgen::Issuer<'static, rcgen::KeyPair>>>,
    /// 证书缓存
    cert_cache: Option<Cache<String, crate::shared::infrastructure::proxy_engine::tls::CertifiedKeyDer>>,
    /// 代理客户端
    client: Arc<ProxyClient>,
    /// CA 证书 PEM
    ca_cert_pem: Arc<RwLock<Option<String>>>,
}

impl ProxyServiceImpl {
    /// 创建新的代理服务
    pub fn new(
        logger: Arc<dyn Logger>,
        event_bus: EventBus,
        history_repo: Arc<dyn HistoryRepository>,
        listen_addr: String,
        listen_port: u16,
    ) -> Self {
        let intercept_queue = Arc::new(InterceptQueue::new(logger.clone()));

        // 创建 CA 证书签发者
        let (root_issuer, ca_cert_pem) = match create_ca_issuer() {
            Ok((issuer, cert)) => {
                logger.info(
                    &LogContext::new("proxy::service"),
                    format_args!("CA certificate created successfully. Use --export-ca <path> to export it for HTTPS interception."),
                );
                (Some(Arc::new(issuer)), Some(cert))
            }
            Err(err) => {
                logger.error(
                    &LogContext::new("proxy::service"),
                    format_args!("Failed to create CA issuer: {}", err),
                );
                (None, None)
            }
        };

        // 创建证书缓存
        let cert_cache = Cache::new(128);

        // 创建代理客户端
        let client = ProxyClient::new()
            .unwrap_or_else(|err| {
                panic!("Failed to create ProxyClient: {}", err);
            });

        Self {
            logger,
            event_bus,
            history_repo,
            listen_addr,
            listen_port,
            intercept_enabled: Arc::new(RwLock::new(false)),
            is_running: Arc::new(RwLock::new(false)),
            task_handle: Arc::new(RwLock::new(None)),
            intercept_queue,
            root_issuer,
            cert_cache: Some(cert_cache),
            client: Arc::new(client),
            ca_cert_pem: Arc::new(RwLock::new(ca_cert_pem)),
        }
    }

    /// 获取监听地址
    pub fn bind_address(&self) -> String {
        format!("{}:{}", self.listen_addr, self.listen_port)
    }

    /// 是否启用拦截
    pub async fn is_intercept_enabled(&self) -> bool {
        *self.intercept_enabled.read().await
    }

    /// 获取 CA 证书 PEM
    pub async fn get_ca_cert(&self) -> Option<String> {
        self.ca_cert_pem.read().await.clone()
    }

    /// 导出 CA 证书到文件
    pub async fn export_ca_cert(&self, path: &str) -> Result<()> {
        let ctx = LogContext::new("services::proxy");
        let cert_pem = self.get_ca_cert().await
            .ok_or_else(|| anyhow::anyhow!("No CA certificate available"))?;

        tokio::fs::write(path, cert_pem).await
            .map_err(|e| anyhow::anyhow!("Failed to write CA certificate to {}: {}", path, e))?;

        self.logger.info(&ctx, format_args!("CA certificate exported to {}", path));
        Ok(())
    }
}

/// 拦截等待器映射（用于存储等待拦截处理的请求）
type InterceptWaiters = Arc<RwLock<HashMap<String, oneshot::Sender<Result<(Response<BoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>>, Option<RequestInfo>), anyhow::Error>>>>>;

#[async_trait]
impl ProxyService for ProxyServiceImpl {
    async fn start(&self, bypass_list: Arc<std::sync::RwLock<Vec<BypassHostEntry>>>) -> Result<()> {
        let ctx = LogContext::new("services::proxy");

        // 检查是否已在运行
        if *self.is_running.read().await {
            self.logger.warn(&ctx, format_args!("Proxy server already running"));
            return Ok(());
        }

        let bind_addr = self.bind_address();
        self.logger.info(&ctx, format_args!("Starting proxy server on {}", bind_addr));

        // 标记为运行中
        *self.is_running.write().await = true;

        // 克隆必要的引用
        let logger = self.logger.clone();
        let history_repo = self.history_repo.clone();
        let event_bus = self.event_bus.clone();
        let intercept_enabled = self.intercept_enabled.clone();
        let intercept_queue = self.intercept_queue.clone();
        let is_running = self.is_running.clone();
        let client = self.client.clone();
        let intercept_waiters: InterceptWaiters = Arc::new(RwLock::new(HashMap::new()));

        // 订阅拦截操作
        let mut intercept_action_rx = match intercept_queue.subscribe_actions().await {
            Some(rx) => rx,
            None => {
                self.logger.error(&ctx, format_args!("Failed to subscribe to intercept actions"));
                return Err(anyhow::anyhow!("Failed to subscribe to intercept actions"));
            }
        };

        // 启动拦截操作监听任务
        let intercept_waiters_clone = intercept_waiters.clone();
        let logger_clone = logger.clone();
        let client_clone = client.clone();
        tokio::spawn(async move {
            let ctx = LogContext::new("services::proxy::intercept_actions");
            while *is_running.read().await {
                match intercept_action_rx.recv().await {
                    Some((request_id, action)) => {
                        // 从 HashMap 中移除 sender，获得所有权
                        let tx = {
                            let mut waiters = intercept_waiters_clone.write().await;
                            waiters.remove(&request_id)
                        };

                        if let Some(tx) = tx {
                            match action {
                                InterceptAction::Forward(request_info) => {
                                    logger_clone.debug(&ctx, format_args!("Forwarding: {} {}", request_info.method, request_info.url));
                                    let result = Self::execute_forward(&client_clone, request_info.clone()).await;
                                    let _ = tx.send(result.map(|res| (res, None)));
                                }
                                InterceptAction::Drop => {
                                    logger_clone.debug(&ctx, format_args!("Dropping: {}", request_id));

                                    // 不发送响应，直接关闭 channel
                                    // 这样 response_rx.await 会返回 Err，handle_request 中的错误处理会处理这种情况
                                    drop(tx);
                                }
                                InterceptAction::ModifyAndForward(request_info) => {
                                    logger_clone.debug(&ctx, format_args!("Modify & Forward: {} {}", request_info.method, request_info.url));
                                    let result = Self::execute_forward(&client_clone, request_info.clone()).await;
                                    let _ = tx.send(result.map(|res| (res, Some(request_info.clone()))));
                                }
                            }
                        }
                    }
                    None => {
                        // Channel 关闭，退出循环
                        break;
                    }
                }
            }
        });

        // 启动代理服务器 - 使用原始库的设计模式
        // 创建拦截 service
        let logger_for_svc = logger.clone();
        let intercept_service = service_fn(move |req| {
            let logger = logger_for_svc.clone();
            let history_repo = history_repo.clone();
            let event_bus = event_bus.clone();
            let intercept_enabled = intercept_enabled.clone();
            let intercept_queue = intercept_queue.clone();
            let intercept_waiters = intercept_waiters.clone();
            let client = client.clone();
            let bypass_list = bypass_list.clone();

            async move {
                Self::handle_request(
                    req,
                    logger,
                    history_repo,
                    event_bus,
                    intercept_enabled,
                    intercept_queue,
                    client,
                    intercept_waiters,
                    bypass_list,
                ).await
            }
        });

        // 启动服务器 - 创建引擎并使用原始库的 bind 方法
        let bind_addr_clone = bind_addr.clone();
        let logger_for_task = logger.clone();
        let root_issuer = self.root_issuer.clone();
        let cert_cache = self.cert_cache.clone();

        let task_handle = tokio::spawn(async move {
            // 创建代理引擎（按照原始库的设计）
            let engine = MitmProxyEngine::new(root_issuer, cert_cache)
                .with_logger(logger_for_task.clone());

            // 调用原始库的 bind 方法获取服务器 Future，然后 await 运行 accept 循环
            // 参考 http-mitm-proxy-master: let server = proxy.bind(...).await.unwrap(); server.await;
            match engine.bind(
                bind_addr_clone.as_str(),
                intercept_service,
            ).await {
                Ok(server_future) => {
                    server_future.await;
                }
                Err(e) => {
                    logger_for_task.error(
                        &LogContext::new("services::proxy"),
                        format_args!("Server error: {}", e),
                    );
                }
            }
        });

        *self.task_handle.write().await = Some(task_handle);

        // 发布启动事件
        let _ = self.event_bus.publish(AppEvent::Proxy(
            crate::shared::infrastructure::events::ProxyEvent::Started {
                addr: bind_addr,
            }
        ));

        self.logger.info(&ctx, format_args!("Proxy server started successfully"));

        Ok(())
    }

    async fn stop(&self) -> Result<()> {
        let ctx = LogContext::new("services::proxy");

        if !*self.is_running.read().await {
            self.logger.warn(&ctx, format_args!("Proxy server not running"));
            return Ok(());
        }

        // 标记为停止
        *self.is_running.write().await = false;

        // 取消任务
        if let Some(handle) = self.task_handle.write().await.take() {
            handle.abort();
        }

        // 发布停止事件
        let _ = self.event_bus.publish(AppEvent::Proxy(
            crate::shared::infrastructure::events::ProxyEvent::Stopped
        ));

        Ok(())
    }

    async fn status(&self) -> ProxyStatus {
        if *self.is_running.read().await {
            ProxyStatus::Running
        } else {
            ProxyStatus::Stopped
        }
    }

    async fn set_intercept(&self, enabled: bool) -> Result<()> {
        let ctx = LogContext::new("services::proxy");

        *self.intercept_enabled.write().await = enabled;

        self.logger.info(&ctx, format_args!("Intercept mode: {}", if enabled { "enabled" } else { "disabled" }));

        // 发布拦截状态变更事件
        let _ = self.event_bus.publish(AppEvent::Proxy(
            crate::shared::infrastructure::events::ProxyEvent::InterceptStateChanged { enabled }
        ));

        Ok(())
    }

    async fn forward_request(&self, request: RequestInfo) -> Result<ResponseInfo> {
        let ctx = LogContext::new("services::proxy");

        self.logger.debug(&ctx, format_args!("Forwarding request: {} {}", request.method, request.url));

        let response = Self::execute_forward(&self.client, request).await
            .map_err(|e| anyhow::anyhow!("Failed to forward request: {}", e))?;

        let (parts, body) = response.into_parts();
        let body_bytes = body
            .collect()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to collect response body: {}", e))?
            .to_bytes()
            .to_vec();

        let headers: IndexMap<String, String> = parts.headers.iter()
            .map(|(name, value)| {
                (name.as_str().to_string(), value.to_str().unwrap_or("").to_string())
            })
            .collect();

        let content_type = headers.get("content-type").cloned();
        Ok(ResponseInfo {
            request_id: String::new(),
            status: parts.status.as_u16(),
            headers,
            body: body_bytes.clone(),
            timestamp: chrono::Utc::now().timestamp(),
            content_length: Some(body_bytes.len()),
            content_type,
        })
    }

    async fn drop_request(&self, id: &str) -> Result<()> {
        let ctx = LogContext::new("services::proxy");

        self.logger.info(&ctx, format_args!("Dropping request: {}", id));

        Ok(())
    }

    async fn modify_request(&self, request: RequestInfo) -> Result<ResponseInfo> {
        let ctx = LogContext::new("services::proxy");

        self.logger.info(&ctx, format_args!("Modifying request: {} {}", request.method, request.url));

        // TODO: 实际修改并转发请求

        let response = ResponseInfo::new(request.id.clone(), 200);

        Ok(response)
    }

    async fn get_intercept_queue(&self) -> Option<Arc<InterceptQueue>> {
        Some(self.intercept_queue.clone())
    }

    async fn get_next_intercepted(&self) -> Option<InterceptedRequest> {
        self.intercept_queue.get_next().await
    }

    async fn is_intercept_enabled(&self) -> bool {
        *self.intercept_enabled.read().await
    }

    async fn get_ca_cert(&self) -> Option<String> {
        self.get_ca_cert().await
    }

    async fn export_ca_cert(&self, path: &str) -> Result<()> {
        self.export_ca_cert(path).await
    }

}

impl ProxyServiceImpl {
    /// 处理传入的请求
    async fn handle_request(
        req: Request<Incoming>,
        logger: Arc<dyn Logger>,
        history_repo: Arc<dyn HistoryRepository>,
        event_bus: EventBus,
        intercept_enabled: Arc<RwLock<bool>>,
        intercept_queue: Arc<InterceptQueue>,
        client: Arc<ProxyClient>,
        intercept_waiters: InterceptWaiters,
        bypass_list: Arc<std::sync::RwLock<Vec<BypassHostEntry>>>,
    ) -> Result<Response<BoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>>, anyhow::Error> {
        let ctx = LogContext::new("services::proxy::request");

        // 提取请求信息
        let method = req.method().to_string();
        let uri = req.uri().clone();
        let url = uri.to_string();

        // 获取远程地址
        let remote_addr = req.extensions().get::<RemoteAddr>()
            .map(|ra| ra.0.to_string())
            .unwrap_or_else(|| "unknown".to_string());

        logger.info(&ctx, format_args!("{} {} from {}", method, url, remote_addr));

        // 获取 HTTP 版本（在调用 into_parts 之前）
        let http_version = req.version();

        // 收集请求头
        let mut headers = req.headers().iter()
            .map(|(name, value)| {
                (name.as_str().to_string(), value.to_str().unwrap_or("").to_string())
            })
            .collect::<IndexMap<String, String>>();

        // HTTP/2 伪头处理
        // HTTP/2 使用伪头（:method, :authority, :scheme, :path），但这些值已经通过其他方式保存了
        // 我们移除这些伪头，避免用户在编辑器中看到并修改它们（修改会无效）
        // hyper 会在发送时自动从请求行/URI 中提取这些值并转换为伪头

        // 1. 处理 :authority → host 头
        if let Some(authority) = headers.shift_remove(":authority") {
            // 移除 :authority 伪头，转换为 host 头
            if !headers.contains_key("host") && !headers.contains_key("Host") {
                headers.insert("host".to_string(), authority);
            }
        }
        // 如果既没有 :authority 也没有 host，尝试从 URI authority 中提取
        else if !headers.contains_key("host") && !headers.contains_key("Host") {
            if let Some(authority) = req.uri().authority() {
                headers.insert("host".to_string(), authority.to_string());
            }
        }

        // 2. 移除其他 HTTP/2 伪头（它们的信息已经通过其他方式保存）
        headers.shift_remove(":method");   // 已保存在 entry.method 中
        headers.shift_remove(":scheme");   // 已隐含在 URL 中
        headers.shift_remove(":path");     // 已保存在 entry.path 和 entry.query_string 中

        // 3. 标准化 headers 显示顺序（让 HTTP/2 的 headers 顺序与 HTTP/1.1 一致）
        crate::shared::http_utils::normalize_headers_order(&mut headers);

        // 收集请求体
        let (_, body) = req.into_parts();
        let body_bytes = body
            .collect()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to collect request body: {}", e))?
            .to_bytes()
            .to_vec();

        // 检查绕过主机列表
        let is_bypassed = {
            let host_to_check = uri.host().map(|h| h.to_string())
                .or_else(|| headers.get("host").cloned())
                .unwrap_or_default();
            let list = bypass_list.read().unwrap();
            list.iter().any(|e| e.active && glob_match(&e.host, &host_to_check))
        };
        if is_bypassed {
            logger.info(&ctx, format_args!("Bypassing host - skipping history recording"));
            return Self::execute_forward(&client, RequestInfo::new(
                String::new(),
                method.clone(),
                url.clone(),
            ).with_headers(headers.clone()).with_body(body_bytes.clone())).await;
        }

        // 创建请求 ID
        let request_id = uuid::Uuid::new_v4().to_string();

        // 发布请求捕获事件
        let _ = event_bus.publish(AppEvent::Proxy(
            crate::shared::infrastructure::events::ProxyEvent::RequestCaptured {
                id: request_id.clone(),
                method: method.clone(),
                url: url.clone(),
            }
        ));

        // 创建历史记录条目
        let mut entry = HistoryEntry::new(request_id.clone(), method.clone(), url.clone())
            .with_http_version(http_version)
            .with_request(headers.clone(), body_bytes.clone());

        // 检查是否需要拦截
        if *intercept_enabled.read().await {
            logger.info(&ctx, format_args!("Request intercepted: {} {}", method, url));

            // 标记为被拦截
            entry = entry.mark_intercepted();

            // 保存到历史记录
            let _ = history_repo.save(&entry).await;

            // 发布历史记录添加事件
            let _ = event_bus.publish(AppEvent::History(
                crate::shared::infrastructure::events::HistoryEvent::EntryAdded { id: request_id.clone() }
            ));

            // 发布拦截事件
            let _ = event_bus.publish(AppEvent::Proxy(
                crate::shared::infrastructure::events::ProxyEvent::RequestIntercepted {
                    id: request_id.clone()
                }
            ));

            // 创建请求信息并加入拦截队列
            let request_info = RequestInfo::new(
                request_id.clone(),
                method.clone(),
                url.clone(),
            )
            .with_headers(headers.clone())
            .with_body(body_bytes.clone());

            // 加入拦截队列
            let _ = intercept_queue.enqueue(entry.clone(), request_info.clone()).await;

            // 创建 oneshot 通道用于等待用户操作
            let (response_tx, response_rx) = oneshot::channel();

            // 存储 sender 以便拦截操作处理器使用
            {
                let mut waiters = intercept_waiters.write().await;
                waiters.insert(request_id.clone(), response_tx);
            }

            // 等待用户操作
            match response_rx.await {
                Ok(Ok((response, modified_request))) => {
                    logger.info(&ctx, format_args!("Request {} completed after interception", request_id));

                    // 如果请求被修改，更新历史记录中的请求数据
                    if let Some(modified) = modified_request {
                        if let Ok(Some(mut entry)) = history_repo.get(&request_id).await {
                            entry.method = modified.method;
                            entry.url = modified.url;
                            entry.host = modified.host;
                            entry.path = modified.path;
                            entry.query_string = modified.query_string;
                            entry.request_headers = modified.headers;
                            entry.request_body = modified.body;
                            let _ = history_repo.update(&entry).await;
                        }
                    }

                    // 更新历史记录的响应信息（按照架构设计，统一在这里更新）
                    match Self::update_history_with_response(
                        &history_repo,
                        &event_bus,
                        &request_id,
                        response,
                    ).await {
                        Ok(updated_response) => {
                            return Ok(updated_response);
                        }
                        Err(e) => {
                            logger.error(&ctx, format_args!("Failed to update history for {}: {}", request_id, e));
                            return Err(e);
                        }
                    }
                }
                Ok(Err(err)) => {
                    logger.error(&ctx, format_args!("Request {} failed: {}", request_id, err));
                    return Err(err);
                }
                Err(_) => {
                    logger.info(&ctx, format_args!("Request {} dropped", request_id));

                    // 标记为被丢弃
                    let _ = history_repo.mark_dropped(request_id.clone()).await;

                    // 返回 404 响应（原来的逻辑）
                    return Ok(Response::builder()
                        .status(StatusCode::NOT_FOUND)
                        .body(http_body_util::Empty::new()
                            .map_err(|never| match never {})
                            .boxed())
                        .unwrap());
                }
            }
        } else {
            // 非拦截路径：保存到历史记录并直接转发
            // 保存到历史记录
            let _ = history_repo.save(&entry).await;

            // 发布历史记录添加事件
            let _ = event_bus.publish(AppEvent::History(
                crate::shared::infrastructure::events::HistoryEvent::EntryAdded { id: request_id.clone() }
            ));

            // 不拦截，直接转发
            let res = Self::execute_forward(&client, RequestInfo::new(
                request_id.clone(),
                method.clone(),
                url.clone(),
            ).with_headers(headers.clone()).with_body(body_bytes.clone())).await?;

            // 更新历史记录的响应信息（按照架构设计，统一在这里更新）
            match Self::update_history_with_response(
                &history_repo,
                &event_bus,
                &request_id,
                res,
            ).await {
                Ok(updated_response) => {
                    return Ok(updated_response);
                }
                Err(e) => {
                    logger.error(&ctx, format_args!("Failed to update history for non-intercepted request {}: {}", request_id, e));
                    return Err(e);
                }
            }
        }

    }

    /// 更新历史记录的响应信息
    /// 按照架构设计，这个函数在响应返回后统一更新历史记录，无论是否拦截
    /// 它会提取响应信息更新历史记录，然后重新构建响应返回
    async fn update_history_with_response(
        history_repo: &Arc<dyn HistoryRepository>,
        event_bus: &EventBus,
        request_id: &str,
        response: Response<BoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>>,
    ) -> Result<Response<BoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>>> {
        let _ctx = LogContext::new("services::proxy::update_history");

        // 收集响应 body
        let (res_parts, res_body) = response.into_parts();
        let res_body_bytes = res_body
            .collect()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to collect response body: {}", e))?
            .to_bytes()
            .to_vec();

        // 提取响应头
        let mut response_headers: IndexMap<String, String> = res_parts.headers.iter()
            .map(|(name, value)| {
                (name.as_str().to_string(), value.to_str().unwrap_or("").to_string())
            })
            .collect();

        // 移除 HTTP/2 响应伪头 :status（状态码已保存在 res_parts.status 中）
        response_headers.shift_remove(":status");

        // 标准化响应 headers 显示顺序
        crate::shared::http_utils::normalize_headers_order(&mut response_headers);

         // 更新历史记录
         if let Ok(Some(mut entry)) = history_repo.get(request_id).await {
             entry = entry.with_response(
                 res_parts.status.as_u16(),
                 response_headers.clone(),
                 res_body_bytes.clone(),
             );
             // 响应完成后，请求不再被拦截，将intercepted状态设置为false
             // 注意：这意味着我们无法区分"从未被拦截"和"曾经被拦截"的请求
             // 如果需要区分，需要添加was_intercepted字段
             entry.intercepted = false;

             let _ = history_repo.update(&entry).await;

            // 发布更新事件
            let _ = event_bus.publish(AppEvent::History(
                crate::shared::infrastructure::events::HistoryEvent::EntryUpdated { id: request_id.to_string() }
            ));
        }

        // 重新构建响应并返回
        let rebuilt_response = Response::builder()
            .status(res_parts.status)
            .version(res_parts.version);

        // 重新构建响应头
        let mut rebuilt_response = rebuilt_response;
        for (name, value) in res_parts.headers.iter() {
            rebuilt_response = rebuilt_response.header(name, value);
        }

        // 重新构建响应体
        let rebuilt_body = http_body_util::Full::new(Bytes::from(res_body_bytes))
            .map_err(|e| e.into())
            .boxed();

        let final_response = rebuilt_response.body(rebuilt_body)
            .map_err(|e| anyhow::anyhow!("Failed to rebuild response: {}", e))?;

        Ok(final_response)
    }

    /// 执行请求转发
    async fn execute_forward(
        client: &ProxyClient,
        request_info: RequestInfo,
    ) -> Result<Response<BoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>>, anyhow::Error> {
        // 构建请求
        let method: hyper::Method = request_info.method.parse()
            .map_err(|e| anyhow::anyhow!("Invalid method: {}", e))?;

        let uri: hyper::Uri = request_info.url.parse()
            .map_err(|e| anyhow::anyhow!("Invalid URL: {}", e))?;

        // 构建请求体 - 使用 BoxBody 统一类型
        let req_body: BoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>> = if request_info.body.is_empty() {
            http_body_util::Empty::<Bytes>::new()
                .map_err(|never| match never {})
                .boxed()
        } else {
            http_body_util::Full::new(Bytes::from(request_info.body.clone()))
                .map_err(|e| e.into())
                .boxed()
        };

        // 构建请求
        let mut req_builder = Request::builder();
        req_builder = req_builder.method(method);
        req_builder = req_builder.uri(uri);

        // 不应该转发的 headers（hop-by-hop headers）
        // https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers#hop-by-hop_headers
        const HOP_BY_HOP_HEADERS: &[&str] = &[
            "connection",
            "keep-alive",
            "proxy-connection",
            "transfer-encoding",
            "te",
            "trailer",
            "upgrade",
            "proxy-authenticate",
            "proxy-authorization",
        ];

        // 添加请求头（过滤掉 hop-by-hop headers）
        for (name, value) in &request_info.headers {
            let name_lower = name.to_lowercase();
            // 跳过 hop-by-hop headers
            if HOP_BY_HOP_HEADERS.iter().any(|h| name_lower == *h) {
                continue;
            }

            if let Ok(header_name) = hyper::header::HeaderName::from_bytes(name.as_bytes()) {
                if let Ok(header_value) = hyper::header::HeaderValue::from_str(value) {
                    req_builder = req_builder.header(header_name, header_value);
                }
            }
        }

        let req = req_builder.body(req_body)
            .map_err(|e| anyhow::anyhow!("Failed to build request: {}", e))?;

        // 发送请求
        let (res, _) = client.send_request(req).await
            .map_err(|e| anyhow::anyhow!("Failed to send request: {}", e))?;

        // 转换响应体类型
        let (parts, body) = res.into_parts();
        let body_bytes = body
            .collect()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to collect response body: {}", e))?
            .to_bytes();

        let response = Response::from_parts(parts, http_body_util::Full::new(body_bytes)
            .map_err(|e| e.into())
            .boxed());

        Ok(response)
    }
}

impl Clone for ProxyServiceImpl {
    fn clone(&self) -> Self {
        Self {
            logger: self.logger.clone(),
            event_bus: self.event_bus.clone(),
            history_repo: self.history_repo.clone(),
            listen_addr: self.listen_addr.clone(),
            listen_port: self.listen_port,
            intercept_enabled: self.intercept_enabled.clone(),
            is_running: self.is_running.clone(),
            task_handle: self.task_handle.clone(),
            intercept_queue: self.intercept_queue.clone(),
            root_issuer: self.root_issuer.clone(),
            cert_cache: self.cert_cache.clone(),
            client: self.client.clone(),
            ca_cert_pem: self.ca_cert_pem.clone(),
        }
    }
}

/// 将 Glob 模式转为正则并匹配
/// 支持 `*` 通配符（匹配任意字符序列），`.` 作为字面量处理
/// 无 `*` 时自动添加前后缀，保持与旧 `contains` 行为兼容
fn glob_match(pattern: &str, host: &str) -> bool {
    let mut regex_str = String::with_capacity(pattern.len() + 4);
    regex_str.push('^');
    for c in pattern.chars() {
        match c {
            '*' => regex_str.push_str(".*"),
            '.' => regex_str.push_str("\\."),
            c => {
                match c {
                    '+' | '?' | '^' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\\' => {
                        regex_str.push('\\');
                    }
                    _ => {}
                }
                regex_str.push(c);
            }
        }
    }
    regex_str.push('$');
    Regex::new(&regex_str)
        .map(|re| re.is_match(host))
        .unwrap_or(false)
}
