//! 代理客户端模块
//!
//! 借鉴 http-mitm-proxy 的 DefaultClient，实现高性能的 HTTP 客户端

use anyhow::{Context, Result};
use bytes::Bytes;
use http_body_util::{BodyExt, Empty, combinators::BoxBody};
use hyper::{
    Request, Response, Uri, Version,
    body::{Body, Incoming},
    client,
};
use hyper_util::rt::{TokioExecutor, TokioIo};
use std::sync::Arc;
use tokio::net::TcpStream;
use tokio::sync::Mutex;

use crate::shared::infrastructure::Logger;

type DynError = Box<dyn std::error::Error + Send + Sync>;
type PooledBody = BoxBody<Bytes, DynError>;
type Http1Sender = hyper::client::conn::http1::SendRequest<PooledBody>;
type Http2Sender = hyper::client::conn::http2::SendRequest<PooledBody>;

/// 连接协议
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum ConnectionProtocol {
    Http1,
    Http2,
}

/// 连接池的键
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct ConnectionKey {
    host: String,
    port: u16,
    is_tls: bool,
    protocol: ConnectionProtocol,
}

impl ConnectionKey {
    fn new(host: String, port: u16, is_tls: bool, protocol: ConnectionProtocol) -> Self {
        Self {
            host,
            port,
            is_tls,
            protocol,
        }
    }

    fn from_uri(uri: &Uri, protocol: ConnectionProtocol) -> Result<Self, anyhow::Error> {
        let (host, port, is_tls) = host_port(uri)?;
        Ok(ConnectionKey::new(host, port, is_tls, protocol))
    }
}

/// 连接池
#[derive(Clone, Default)]
struct ConnectionPool {
    http1: Arc<Mutex<std::collections::HashMap<ConnectionKey, Vec<Http1Sender>>>>,
    http2: Arc<Mutex<std::collections::HashMap<ConnectionKey, Http2Sender>>>,
}

impl ConnectionPool {
    async fn take_http1(&self, key: &ConnectionKey) -> Option<Http1Sender> {
        let mut guard = self.http1.lock().await;
        let entry = guard.get_mut(key)?;
        while let Some(mut conn) = entry.pop() {
            if sender_alive_http1(&mut conn).await {
                return Some(conn);
            }
        }
        if entry.is_empty() {
            guard.remove(key);
        }
        None
    }

    async fn put_http1(&self, key: ConnectionKey, sender: Http1Sender) {
        let mut guard = self.http1.lock().await;
        guard.entry(key).or_default().push(sender);
    }

    async fn get_http2(&self, key: &ConnectionKey) -> Option<Http2Sender> {
        let mut guard = self.http2.lock().await;
        let mut sender = guard.get(key)?.clone();

        let alive = sender_alive_http2(&mut sender).await;

        if alive {
            Some(sender)
        } else {
            guard.remove(key);
            None
        }
    }

    async fn insert_http2_if_absent(&self, key: ConnectionKey, sender: Http2Sender) {
        let mut guard = self.http2.lock().await;
        guard.entry(key).or_insert(sender);
    }
}

async fn sender_alive_http1(sender: &mut Http1Sender) -> bool {
    std::future::poll_fn(|cx| sender.poll_ready(cx))
        .await
        .is_ok()
}

async fn sender_alive_http2(sender: &mut Http2Sender) -> bool {
    std::future::poll_fn(|cx| sender.poll_ready(cx))
        .await
        .is_ok()
}

/// 代理客户端
#[derive(Clone)]
pub struct ProxyClient {
    /// TLS 连接器（rustls）
    tls_connector_no_alpn: Arc<tokio_rustls::TlsConnector>,
    tls_connector_alpn_h2: Arc<tokio_rustls::TlsConnector>,

    /// 是否启用升级（WebSocket 等）
    pub with_upgrades: bool,

    /// 连接池
    pool: ConnectionPool,

    /// 日志记录器
    logger: Option<Arc<dyn Logger>>,
}

impl ProxyClient {
    /// 创建新的代理客户端
    pub fn new() -> Result<Self> {
        use std::sync::Arc;

        let mut root_cert_store = tokio_rustls::rustls::RootCertStore::empty();
        root_cert_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

        let tls_connector_no_alpn = tokio_rustls::rustls::ClientConfig::builder()
            .with_root_certificates(root_cert_store.clone())
            .with_no_client_auth();
        let mut tls_connector_alpn_h2 = tokio_rustls::rustls::ClientConfig::builder()
            .with_root_certificates(root_cert_store.clone())
            .with_no_client_auth();
        tls_connector_alpn_h2.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];

        Ok(Self {
            tls_connector_no_alpn: Arc::new(tokio_rustls::TlsConnector::from(Arc::new(
                tls_connector_no_alpn,
            ))),
            tls_connector_alpn_h2: Arc::new(tokio_rustls::TlsConnector::from(Arc::new(
                tls_connector_alpn_h2,
            ))),
            with_upgrades: false,
            pool: ConnectionPool::default(),
            logger: None,
        })
    }

    /// 设置日志记录器
    pub fn with_logger(mut self, logger: Arc<dyn Logger>) -> Self {
        self.logger = Some(logger);
        self
    }

    fn tls_connector(&self, http_version: Version) -> &tokio_rustls::TlsConnector {
        match http_version {
            Version::HTTP_2 => &self.tls_connector_alpn_h2,
            _ => &self.tls_connector_no_alpn,
        }
    }

    /// 发送请求并返回响应
    pub async fn send_request<B>(
        &self,
        req: Request<B>,
    ) -> Result<
        (
            Response<Incoming>,
            Option<tokio::task::JoinHandle<Result<(), hyper::Error>>>,
        ),
        anyhow::Error,
    >
    where
        B: Body<Data = Bytes> + Send + Sync + 'static,
        B::Data: Send,
        B::Error: Into<DynError>,
    {
        let target_uri = req.uri().clone();

        let mut send_request = if req.version() == Version::HTTP_2 {
            match ConnectionKey::from_uri(&target_uri, ConnectionProtocol::Http2) {
                Ok(pool_key) => {
                    if let Some(conn) = self.pool.get_http2(&pool_key).await {
                        SendRequest::Http2(conn)
                    } else {
                        self.connect(req.uri(), req.version(), Some(pool_key))
                            .await?
                    }
                }
                Err(err) => {
                    if let Some(logger) = &self.logger {
                        use crate::shared::infrastructure::LogContext;
                        logger.warn(
                            &LogContext::new("proxy::client"),
                            format_args!("ConnectionKey::from_uri failed for HTTP/2 ({}): continuing without pool", err),
                        );
                    }
                    self.connect(req.uri(), req.version(), None).await?
                }
            }
        } else {
            match ConnectionKey::from_uri(&target_uri, ConnectionProtocol::Http1) {
                Ok(pool_key) => {
                    if let Some(conn) = self.pool.take_http1(&pool_key).await {
                        SendRequest::Http1(conn)
                    } else {
                        self.connect(req.uri(), req.version(), Some(pool_key))
                            .await?
                    }
                }
                Err(err) => {
                    if let Some(logger) = &self.logger {
                        use crate::shared::infrastructure::LogContext;
                        logger.warn(
                            &LogContext::new("proxy::client"),
                            format_args!("ConnectionKey::from_uri failed for HTTP/1 ({}): continuing without pool", err),
                        );
                    }
                    self.connect(req.uri(), req.version(), None).await?
                }
            }
        };

        let (req_parts, req_body) = req.into_parts();
        let boxed_req = Request::from_parts(req_parts.clone(), to_boxed_body(req_body));

        let res = send_request.send_request(boxed_req).await?;

        if res.status() == hyper::StatusCode::SWITCHING_PROTOCOLS {
            let (res_parts, res_body) = res.into_parts();

            let client_request = Request::from_parts(req_parts, Empty::<Bytes>::new());
            let server_response = Response::from_parts(res_parts.clone(), Empty::<Bytes>::new());

            let upgrade = if self.with_upgrades {
                Some(tokio::task::spawn(async move {
                    let _client = hyper::upgrade::on(client_request).await?;
                    let _server = hyper::upgrade::on(server_response).await?;

                    Ok(())
                }))
            } else {
                tokio::task::spawn(async move {
                    let client = hyper::upgrade::on(client_request).await?;
                    let server = hyper::upgrade::on(server_response).await?;

                    let _ = tokio::io::copy_bidirectional(
                        &mut TokioIo::new(client),
                        &mut TokioIo::new(server),
                    )
                    .await;

                    Ok::<_, hyper::Error>(())
                });
                None
            };

            Ok((Response::from_parts(res_parts, res_body), upgrade))
        } else {
            match send_request {
                SendRequest::Http1(sender) => {
                    if let Ok(pool_key) =
                        ConnectionKey::from_uri(&target_uri, ConnectionProtocol::Http1)
                    {
                        self.pool.put_http1(pool_key, sender).await;
                    }
                }
                SendRequest::Http2(_) => {
                    // HTTP/2 连接池保留共享发送器；无需操作
                }
            }
            Ok((res, None))
        }
    }

    async fn connect(
        &self,
        uri: &Uri,
        http_version: Version,
        key: Option<ConnectionKey>,
    ) -> Result<SendRequest, anyhow::Error> {
        let (host, port, is_tls) = host_port(uri)?;

        let tcp = TcpStream::connect((host.as_str(), port)).await?;
        // 某些服务器需要此设置
        let _ = tcp.set_nodelay(true);

        if is_tls {
            let tls = self
                .tls_connector(http_version)
                .connect(
                    host.to_string()
                        .try_into()
                        .map_err(|_| anyhow::anyhow!("Invalid host: {}", host))?,
                    tcp,
                )
                .await
                .with_context(|| format!("TLS connect failed for {}", uri))?;

            let is_h2 = tls.get_ref().1.alpn_protocol() == Some(b"h2");

            if is_h2 {
                let (sender, conn) = client::conn::http2::Builder::new(TokioExecutor::new())
                    .handshake(TokioIo::new(tls))
                    .await
                    .with_context(|| format!("HTTP/2 handshake failed for {}", uri))?;

                tokio::spawn(conn);

                if let Some(ref k) = key {
                    if matches!(k.protocol, ConnectionProtocol::Http2) {
                        self.pool
                            .insert_http2_if_absent(k.clone(), sender.clone())
                            .await;
                    }
                }

                Ok(SendRequest::Http2(sender))
            } else {
                let (sender, conn) = client::conn::http1::Builder::new()
                    .preserve_header_case(true)
                    .title_case_headers(true)
                    .handshake(TokioIo::new(tls))
                    .await
                    .with_context(|| format!("HTTP/1 handshake failed for {}", uri))?;

                tokio::spawn(conn.with_upgrades());

                Ok(SendRequest::Http1(sender))
            }
        } else {
            let (sender, conn) = client::conn::http1::Builder::new()
                .preserve_header_case(true)
                .title_case_headers(true)
                .handshake(TokioIo::new(tcp))
                .await
                .with_context(|| format!("HTTP/1 handshake failed for {}", uri))?;
            tokio::spawn(conn.with_upgrades());
            Ok(SendRequest::Http1(sender))
        }
    }
}

enum SendRequest {
    Http1(Http1Sender),
    Http2(Http2Sender),
}

impl SendRequest {
    async fn send_request(
        &mut self,
        mut req: Request<PooledBody>,
    ) -> Result<Response<Incoming>, hyper::Error> {
        match self {
            SendRequest::Http1(sender) => {
                if req.version() == hyper::Version::HTTP_2 {
                    if let Some(authority) = req.uri().authority().cloned() {
                        match authority.as_str().parse::<hyper::header::HeaderValue>() {
                            Ok(host_value) => {
                                req.headers_mut().insert(hyper::header::HOST, host_value);
                            }
                            Err(err) => {
                                tracing::warn!(
                                    "Failed to parse authority '{}' as HOST header: {}",
                                    authority,
                                    err
                                );
                            }
                        }
                    }
                }
                if let Err(err) = remove_authority(&mut req) {
                    tracing::error!("Failed to remove authority from URI: {}", err);
                }
                sender.send_request(req).await
            }
            SendRequest::Http2(sender) => {
                if req.version() != hyper::Version::HTTP_2 {
                    req.headers_mut().remove(hyper::header::HOST);
                }
                sender.send_request(req).await
            }
        }
    }
}

fn remove_authority<B>(req: &mut Request<B>) -> Result<(), hyper::http::uri::InvalidUriParts> {
    let mut parts = req.uri().clone().into_parts();
    parts.scheme = None;
    parts.authority = None;
    *req.uri_mut() = Uri::from_parts(parts)?;
    Ok(())
}

fn to_boxed_body<B>(body: B) -> PooledBody
where
    B: Body<Data = Bytes> + Send + Sync + 'static,
    B::Data: Send,
    B::Error: Into<DynError>,
{
    body.map_err(|err| err.into()).boxed()
}

fn host_port(uri: &Uri) -> Result<(String, u16, bool), anyhow::Error> {
    let host = uri
        .host()
        .ok_or_else(|| anyhow::anyhow!("Invalid host in URI: {}", uri))?
        .to_string();
    let is_tls = uri.scheme() == Some(&hyper::http::uri::Scheme::HTTPS);
    let port = uri.port_u16().unwrap_or(if is_tls { 443 } else { 80 });
    Ok((host, port, is_tls))
}

impl Default for ProxyClient {
    fn default() -> Self {
        Self::new().unwrap_or_else(|err| {
            panic!("Failed to create ProxyClient: {}", err);
        })
    }
}
