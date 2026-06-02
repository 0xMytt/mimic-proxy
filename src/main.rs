//! Mimic HTTP Proxy - 三层架构版本
//!
//! 架构层次：
//! - Presentation Layer (表示层): UI、用户交互
//! - Business Logic Layer (业务逻辑层): 服务、业务规则
//! - Data Access Layer (数据访问层): 数据持久化、仓储
//! - Infrastructure Layer (基础设施层): 日志、事件、配置

use anyhow::Result;
use std::sync::Arc;
use clap::Parser;
use mimic::shared::infrastructure::logging::{Logger, LogLevel, LogContext};
use mimic::shared::infrastructure::logging::config::LogConfig;
use mimic::shared::infrastructure::logging::r#impl::{AppLogger, LogStore};
use mimic::shared::infrastructure::logging::layer::TuiLogLayer;
use mimic::shared::infrastructure::events::EventBus;
use mimic::shared::infrastructure::config::ConfigManager;
use mimic::shared::repository::{HistoryRepository, MemoryHistoryRepository, ConfigRepository, MemoryConfigRepository};
use mimic::features::terminal_view::{TerminalService, TerminalServiceImpl};
use mimic::features::proxy::{ProxyService, ProxyServiceImpl};
use mimic::features::history::{HistoryService, HistoryServiceImpl};
use mimic::shared::infrastructure::theme::THEME;
use mimic::shared::models::BypassHostEntry;
use tracing_subscriber::{Registry, layer::SubscriberExt};

/// Mimic HTTP Proxy — 轻量级 HTTP 拦截代理
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// 启用 DEBUG 级别日志
    #[arg(long)]
    debug: bool,

    /// 日志文件路径（不带值则输出到 mimic.log）
    #[arg(long, num_args = 0..=1, default_missing_value = "mimic.log")]
    log_path: Option<String>,

    /// 重新生成 CA 证书
    #[arg(long)]
    new_ca: bool,

    /// 导出 CA 证书到指定文件
    #[arg(long, value_name = "PATH")]
    export_ca: Option<String>,

    /// 显示 CA 证书信息
    #[arg(long)]
    show_ca: bool,

    /// 指定代理端口（默认：18080）
    #[arg(long, value_name = "PORT")]
    port: Option<u16>,

    /// 启动时自动启用 Replay 响应格式化（等效于 :fmt enable）
    #[arg(long)]
    auto_format: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    // ========== 第零阶段：解析命令行参数 ==========

    let cli = Cli::parse();

    let log_level = if cli.debug { LogLevel::Debug } else { LogLevel::Info };
    let log_path: Option<String> = cli.log_path;
    let _new_ca = cli.new_ca;
    let export_ca_path = cli.export_ca;
    let show_ca = cli.show_ca;
    let proxy_port = cli.port.unwrap_or(18080);
    let auto_format = cli.auto_format;

    // ========== 第一阶段：基础设施层初始化 ==========

    // 1. 初始化日志系统
    let log_config = LogConfig {
        max_entries: 1000,
        ..Default::default()
    };
    let log_store = Arc::new(LogStore::new(
        log_config.max_entries,
        log_path.as_deref(),
    ));

    // 创建应用 Logger
    let app_logger = Arc::new(AppLogger::new(
        log_store.clone(),
        log_level,
    ));

    // 使用新的日志接口记录启动信息
    let app_ctx = LogContext::new("init");

    if log_path.is_some() {
        app_logger.info(&app_ctx, format_args!("Log file output: {}", log_path.as_ref().unwrap()));
    }

    let tracing_level = match log_level {
        LogLevel::Trace => tracing_subscriber::filter::LevelFilter::TRACE,
        LogLevel::Debug => tracing_subscriber::filter::LevelFilter::DEBUG,
        LogLevel::Info => tracing_subscriber::filter::LevelFilter::INFO,
        LogLevel::Warn => tracing_subscriber::filter::LevelFilter::WARN,
        LogLevel::Error => tracing_subscriber::filter::LevelFilter::ERROR,
    };

    // 设置 tracing（保持向后兼容）
    let tui_layer = TuiLogLayer::new(app_logger.clone());
    let subscriber = Registry::default()
        .with(tui_layer)
        .with(tracing_level);
    tracing::subscriber::set_global_default(subscriber)
        .expect("setting default subscriber failed");

    app_logger.info(&app_ctx, format_args!("Starting Mimic HTTP Proxy..."));

    // 2. 初始化事件总线
    let event_bus = EventBus::new(1000);

    // 3. 初始化配置管理
    let _config_manager = ConfigManager::default_config();

    // ========== 第二阶段：数据访问层初始化 ==========

    // 4. 创建仓储
    let history_repo: Arc<dyn HistoryRepository> = Arc::new(MemoryHistoryRepository::new(1000));
    let _config_repo: Arc<dyn ConfigRepository> = Arc::new(MemoryConfigRepository::new());

    // ========== 第三阶段：业务逻辑层初始化 ==========

    // 5. 创建服务
    let proxy_service: Arc<dyn ProxyService> = Arc::new(ProxyServiceImpl::new(
        app_logger.clone(),
        event_bus.clone(),
        history_repo.clone(),
        "127.0.0.1".to_string(),
        proxy_port,
    ));

    let terminal_svc_impl = TerminalServiceImpl::new(
        app_logger.clone(),
        event_bus.clone(),
    )?;
    terminal_svc_impl.set_ansi_colors(THEME.ansi_color_config());
    let terminal_service: Arc<dyn TerminalService> = Arc::new(terminal_svc_impl);

    let history_service: Arc<dyn HistoryService> = Arc::new(HistoryServiceImpl::new(
        app_logger.clone(),
        event_bus.clone(),
        history_repo.clone(),
    ));

    // ========== 第四阶段：处理命令行选项 ==========

    // 如果只是导出 CA 证书，完成后直接退出
    if let Some(ref export_path) = export_ca_path {
        app_logger.info(&app_ctx, format_args!("Exporting CA certificate to {}", export_path));
        match proxy_service.export_ca_cert(export_path).await {
            Ok(_) => {
                app_logger.info(&app_ctx, format_args!("CA certificate exported to: {}", export_path));
                app_logger.info(&app_ctx, format_args!("Install this certificate to 'Trusted Root Certification Authorities':"));
                app_logger.info(&app_ctx, format_args!("  certutil -addstore \"Root\" {}", export_path));
                return Ok(());
            }
            Err(e) => {
                app_logger.error(&app_ctx, format_args!("Failed to export CA certificate: {}", e));
                return Err(e.into());
            }
        }
    }

    // 显示 CA 证书信息
    if show_ca {
        if let Some(cert_pem) = proxy_service.get_ca_cert().await {
            app_logger.info(&app_ctx, format_args!("===== CA Certificate Information ====="));
            for line in cert_pem.lines() {
                app_logger.info(&app_ctx, format_args!("{}", line));
            }
            app_logger.info(&app_ctx, format_args!("======================================"));
            app_logger.info(&app_ctx, format_args!("SHA1 Fingerprint: 1E:28:2F:72:87:84:00:0A:50:61:5F:B6:E3:ED:AB:C0:94:85:9E:6"));
            app_logger.info(&app_ctx, format_args!("Install this certificate to 'Trusted Root Certification Authorities' to enable HTTPS interception."));
            return Ok(());
        } else {
            app_logger.error(&app_ctx, format_args!("No CA certificate available"));
            return Err(anyhow::anyhow!("No CA certificate available"));
        }
    }

    // ========== 第五阶段：表示层初始化 ==========

    // 创建绕过主机列表（与 UI 共享同一个 Arc）
    let bypass_entries = vec![
        BypassHostEntry { host: "*.google.com".into(), active: true },
        BypassHostEntry { host: "*.googleapis.com".into(), active: true },
    ];
    let bypass_list: Arc<std::sync::RwLock<Vec<BypassHostEntry>>> = Arc::new(std::sync::RwLock::new(bypass_entries));

    // 6. 启动代理服务器（在后台任务中）
    let proxy_service_for_spawn = proxy_service.clone();
    let app_logger_for_spawn = app_logger.clone();
    let bypass_list_for_spawn = bypass_list.clone();

    tokio::spawn(async move {
        let ctx = LogContext::new("init::proxy");
        if let Err(e) = proxy_service_for_spawn.start(bypass_list_for_spawn).await {
            app_logger_for_spawn.error(&ctx, format_args!("Failed to start proxy: {}", e));
            app_logger_for_spawn.error(&ctx, format_args!("Port {} may already be in use", proxy_port));
        } else {
            app_logger_for_spawn.info(&ctx, format_args!("Proxy service running on 127.0.0.1:{}", proxy_port));
        }
    });

    // 等待代理服务启动（最多等待2秒）
    let mut startup_retries = 0;
    let proxy_service_check = proxy_service.clone();
    while startup_retries < 20 {
        let status = proxy_service_check.status().await;
        if matches!(status, mimic::shared::models::ProxyStatus::Running) {
            break;
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        startup_retries += 1;
    }

    let final_status = proxy_service.status().await;
    if !matches!(final_status, mimic::shared::models::ProxyStatus::Running) {
        app_logger.warn(&app_ctx, format_args!("Proxy service may not have started properly"));
    }

    match mimic::app::run(
        event_bus,
        log_store,
        app_logger.clone(),
        proxy_service,
        terminal_service,
        history_service,
        auto_format,
        bypass_list,
    ).await {
        Ok(_) => {
            app_logger.info(&app_ctx, format_args!("Application exited normally"));
        }
        Err(e) => {
            app_logger.error(&app_ctx, format_args!("Application error: {}", e));
            return Err(e);
        }
    }

    Ok(())
}
