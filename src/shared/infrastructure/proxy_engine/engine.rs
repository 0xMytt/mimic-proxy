//! MITM 代理引擎模块
//!
//! 借鉴 http-mitm-proxy 的 MitmProxy，实现 HTTP/HTTPS 拦截代理

use anyhow::Result;
use http_body_util::{BodyExt, combinators::BoxBody};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Body, Incoming},
    server,
    service::{HttpService, service_fn},
};
use hyper_util::rt::{TokioExecutor, TokioIo};
use moka::sync::Cache;
use std::{sync::Arc, net::SocketAddr, future::Future};
use tokio::net::{TcpListener, TcpStream, ToSocketAddrs};
use tokio_rustls::rustls;

use crate::shared::infrastructure::{Logger, LogContext};
use super::tls::CertifiedKeyDer;
use super::client::ProxyClient;
use std::convert::Infallible;

/// 远程地址包装器
#[derive(Clone, Copy, Debug)]
pub struct RemoteAddr(pub SocketAddr);

/// MITM 代理引擎
pub struct MitmProxyEngine {
    /// CA 证书签发者（用于签发假证书）
    pub root_issuer: Option<Arc<rcgen::Issuer<'static, rcgen::KeyPair>>>,
    /// 证书缓存
    pub cert_cache: Option<Cache<String, CertifiedKeyDer>>,
    /// 日志记录器
    logger: Option<Arc<dyn Logger>>,
    /// 代理客户端
    client: ProxyClient,
}

impl MitmProxyEngine {
    /// 创建新的代理引擎
    ///
    /// # 参数
    /// - `root_issuer`: CA 证书签发者，如果为 None 则不解密 HTTPS
    /// - `cert_cache`: 证书缓存
    pub fn new(
        root_issuer: Option<Arc<rcgen::Issuer<'static, rcgen::KeyPair>>>,
        cert_cache: Option<Cache<String, CertifiedKeyDer>>,
    ) -> Self {
        Self {
            root_issuer,
            cert_cache,
            logger: None,
            client: ProxyClient::new().unwrap_or_default(),
        }
    }

    /// 设置日志记录器
    pub fn with_logger(mut self, logger: Arc<dyn Logger>) -> Self {
        self.logger = Some(logger.clone());
        self.client = self.client.with_logger(logger);
        self
    }

    /// 绑定到指定地址并启动代理服务器
    ///
    /// # 参数
    /// - `addr`: 绑定地址
    /// - `service`: HTTP 服务
    ///
    /// # 返回
    /// 返回一个 Future，运行代理服务器
    pub async fn bind<A: ToSocketAddrs, S>(
        self,
        addr: A,
        service: S,
    ) -> Result<impl Future<Output = ()>, std::io::Error>
    where
        S: HttpService<Incoming> + Clone + Send + 'static,
        S::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
        S::ResBody: Send + Sync + 'static,
        <S::ResBody as Body>::Data: Send,
        <S::ResBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
        S::Future: Send,
    {
        let listener = TcpListener::bind(addr).await?;

        if let Some(logger) = &self.logger {
            let addr_str = listener.local_addr()
                .map(|a| a.to_string())
                .unwrap_or_else(|e| format!("unknown: {}", e));
            logger.info(
                &LogContext::new("proxy::engine"),
                format_args!("Proxy server listening on {}", addr_str),
            );
        }

        let engine = Arc::new(self);

        Ok(async move {
            loop {
                let (stream, remote_addr) = match listener.accept().await {
                    Ok(conn) => conn,
                    Err(err) => {
                        if let Some(logger) = &engine.logger {
                            logger.warn(
                                &LogContext::new("proxy::engine"),
                                format_args!("Failed to accept connection: {}", err),
                            );
                        }
                        continue;
                    }
                };

                let service = service.clone();
                let engine = engine.clone();

                tokio::spawn(async move {
                    let engine_svc = engine.clone();
                    let svc = service;
                    if let Err(err) = server::conn::http1::Builder::new()
                        .preserve_header_case(true)
                        .title_case_headers(true)
                        .serve_connection(
                            TokioIo::new(stream),
                            service_fn(move |mut req| {
                                req.extensions_mut().insert(RemoteAddr(remote_addr));
                                Self::wrap_service(engine_svc.clone(), svc.clone()).call(req)
                            }),
                        )
                        .with_upgrades()
                        .await
                    {
                        if let Some(logger) = &engine.logger {
                            logger.error(
                                &LogContext::new("proxy::engine"),
                                format_args!("Error in proxy: {}", err),
                            );
                        }
                    }
                });
            }
        })
    }

    /// 包装服务，添加 HTTPS 拦截功能
    pub fn wrap_service<S>(
        proxy: Arc<Self>,
        service: S,
    ) -> impl HttpService<
        Incoming,
        ResBody = BoxBody<<S::ResBody as Body>::Data, Box<dyn std::error::Error + Send + Sync>>,
        Future: Send,
    >
    where
        S: HttpService<Incoming> + Clone + Send + 'static,
        S::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
        S::ResBody: Send + Sync + 'static,
        <S::ResBody as Body>::Data: Send,
        <S::ResBody as Body>::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
        S::Future: Send,
    {
        service_fn(move |mut req| {
            let proxy = proxy.clone();
            let mut service = service.clone();

            async move {
                if req.method() == Method::CONNECT {
                    // https
                    let Some(connect_authority) = req.uri().authority().cloned() else {
                        if let Some(logger) = &proxy.logger {
                            logger.error(
                                &LogContext::new("proxy::engine"),
                                format_args!("Bad CONNECT request: {}, Reason: Invalid Authority", req.uri()),
                            );
                        }
                        return Ok(no_body(StatusCode::BAD_REQUEST)
                            .map(|b| {
                                b.map_err(|never: Infallible| -> Box<dyn std::error::Error + Send + Sync> {
                                    match never {}
                                })
                                .boxed()
                            }));
                    };

                    tokio::spawn(async move {
                        let remote_addr: Option<RemoteAddr> = req.extensions_mut().remove();
                        let client = match hyper::upgrade::on(req).await {
                            Ok(client) => client,
                            Err(err) => {
                                if let Some(logger) = &proxy.logger {
                                    logger.error(
                                        &LogContext::new("proxy::engine"),
                                        format_args!("Failed to upgrade CONNECT request for {}: {}", connect_authority, err),
                                    );
                                }
                                return;
                            }
                        };
                        if let Some(server_config) =
                            proxy.server_config(connect_authority.host().to_string(), true)
                        {
                            let server_config = match server_config {
                                Ok(server_config) => server_config,
                                Err(err) => {
                                    if let Some(logger) = &proxy.logger {
                                        logger.error(
                                            &LogContext::new("proxy::engine"),
                                            format_args!("Failed to create server config for {}: {}", connect_authority.host(), err),
                                        );
                                    }
                                    return;
                                }
                            };
                            let server_config = Arc::new(server_config);
                            let tls_acceptor = tokio_rustls::TlsAcceptor::from(server_config);
                            let client = match tls_acceptor.accept(TokioIo::new(client)).await {
                                Ok(client) => client,
                                Err(err) => {
                                    if let Some(logger) = &proxy.logger {
                                        logger.error(
                                            &LogContext::new("proxy::engine"),
                                            format_args!("Failed to accept TLS connection for {}: {}", connect_authority.host(), err),
                                        );
                                    }
                                    return;
                                }
                            };
                            let proxy_for_f = proxy.clone();
                            let f = move |mut req: Request<_>| {
                                let connect_authority = connect_authority.clone();
                                let mut service = service.clone();
                                let proxy = proxy_for_f.clone();

                                async move {
                                    if let Some(remote_addr) = remote_addr {
                                        req.extensions_mut().insert(remote_addr);
                                    }
                                    inject_authority(&mut req, connect_authority.clone(), proxy.logger.as_ref());
                                    service.call(req).await
                                }
                            };
                            let res = if client.get_ref().1.alpn_protocol() == Some(b"h2") {
                                server::conn::http2::Builder::new(TokioExecutor::new())
                                    .serve_connection(TokioIo::new(client), service_fn(f))
                                    .await
                            } else {
                                server::conn::http1::Builder::new()
                                    .preserve_header_case(true)
                                    .title_case_headers(true)
                                    .serve_connection(TokioIo::new(client), service_fn(f))
                                    .with_upgrades()
                                    .await
                            };

                            if let Err(err) = res {
                                if let Some(logger) = &proxy.logger {
                                    logger.debug(
                                        &LogContext::new("proxy::engine"),
                                        format_args!("Connection closed: {}", err),
                                    );
                                }
                            }
                        } else {
                            let mut server =
                                match TcpStream::connect(connect_authority.as_str()).await {
                                    Ok(server) => server,
                                    Err(err) => {
                                        if let Some(logger) = &proxy.logger {
                                            logger.error(
                                                &LogContext::new("proxy::engine"),
                                                format_args!("Failed to connect to {}: {}", connect_authority, err),
                                            );
                                        }
                                        return;
                                    }
                                };
                            let _ = tokio::io::copy_bidirectional(
                                &mut TokioIo::new(client),
                                &mut server,
                            )
                            .await;
                        }
                    });

                    Ok(Response::new(
                        http_body_util::Empty::new()
                            .map_err(|never: Infallible| -> Box<dyn std::error::Error + Send + Sync> {
                                match never {}
                            })
                            .boxed(),
                    ))
                } else {
                    // http
                    service.call(req).await.map(|res| {
                        res.map(|b| {
                            b.map_err(|e| -> Box<dyn std::error::Error + Send + Sync> {
                                e.into()
                            })
                            .boxed()
                        })
                    })
                }
            }
        })
    }

    /// 获取或生成指定主机的证书
    fn get_certified_key(&self, host: String) -> Option<CertifiedKeyDer> {
        self.root_issuer.as_ref().and_then(|root_issuer| {
            let issuer = root_issuer.clone();
            if let Some(cache) = self.cert_cache.as_ref() {
                cache
                    .try_get_with(host.clone(), move || {
                        super::tls::generate_cert(host, &issuer)
                    })
                    .map_err(|err| {
                        if let Some(logger) = &self.logger {
                            logger.error(
                                &LogContext::new("proxy::engine"),
                                format_args!("Failed to generate certificate for host: {}", err),
                            );
                        }
                    })
                    .ok()
            } else {
                super::tls::generate_cert(host, &issuer)
                    .map_err(|err| {
                        if let Some(logger) = &self.logger {
                            logger.error(
                                &LogContext::new("proxy::engine"),
                                format_args!("Failed to generate certificate for host: {}", err),
                            );
                        }
                    })
                    .ok()
            }
        })
    }

    /// 为指定主机创建 TLS 服务器配置
    fn server_config(
        &self,
        host: String,
        h2: bool,
    ) -> Option<Result<rustls::ServerConfig, rustls::Error>> {
        if let Some(cert) = self.get_certified_key(host) {
            let config = rustls::ServerConfig::builder()
                .with_no_client_auth()
                .with_single_cert(
                    vec![rustls::pki_types::CertificateDer::from(cert.cert_der)],
                    rustls::pki_types::PrivateKeyDer::Pkcs8(
                        rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_der),
                    ),
                );

            Some(if h2 {
                config.map(|mut server_config| {
                    server_config.alpn_protocols = vec!["h2".into(), "http/1.1".into()];
                    server_config
                })
            } else {
                config
            })
        } else {
            None
        }
    }

}

fn no_body<D>(status: StatusCode) -> Response<http_body_util::Empty<D>> {
    let mut res = Response::new(http_body_util::Empty::new());
    *res.status_mut() = status;
    res
}

fn inject_authority<B>(request_middleman: &mut Request<B>, authority: hyper::http::uri::Authority, logger: Option<&Arc<dyn Logger>>) {
    let mut parts = request_middleman.uri().clone().into_parts();
    parts.scheme = Some(hyper::http::uri::Scheme::HTTPS);
    if parts.authority.is_none() {
        parts.authority = Some(authority.clone());
    }

    match hyper::http::uri::Uri::from_parts(parts) {
        Ok(uri) => *request_middleman.uri_mut() = uri,
        Err(err) => {
            if let Some(logger) = logger {
                logger.error(
                    &LogContext::new("proxy::engine"),
                    format_args!("Failed to inject authority '{}' into URI: {}", authority, err),
                );
            }
            // Keep the original URI if injection fails
        }
    }
}
