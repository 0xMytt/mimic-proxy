//! tracing 集成层
//!
//! 将 tracing 日志桥接到统一的 Logger 接口

use tracing_subscriber::Layer;
use std::sync::Arc;
use crate::shared::infrastructure::logging::{Logger, LogLevel, LogContext};

/// TUI 日志层 - 捕获 tracing 日志并发送到 LogStore
pub struct TuiLogLayer {
    logger: Arc<dyn Logger>,
}

impl TuiLogLayer {
    pub fn new(logger: Arc<dyn Logger>) -> Self {
        Self { logger }
    }
}

impl<S> Layer<S> for TuiLogLayer
where
    S: tracing_core::Subscriber,
{
    fn on_event(
        &self,
        event: &tracing_core::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let meta = event.metadata();

        // 从模块路径创建 LogContext
        let module_path = meta.module_path().unwrap_or("unknown");
        let ctx = LogContext::from_module(module_path);

        // 提取日志消息
        let mut message = String::new();
        let mut visitor = MessageVisitor(&mut message);
        event.record(&mut visitor);

        if message.is_empty() {
            message = meta.name().to_string();
        }

        // 获取日志级别
        let level = LogLevel::from(*meta.level());

        // 根据级别调用相应的 logger 方法
        match level {
            LogLevel::Trace => self.logger.trace(&ctx, format_args!("{}", message)),
            LogLevel::Debug => self.logger.debug(&ctx, format_args!("{}", message)),
            LogLevel::Info => self.logger.info(&ctx, format_args!("{}", message)),
            LogLevel::Warn => self.logger.warn(&ctx, format_args!("{}", message)),
            LogLevel::Error => self.logger.error(&ctx, format_args!("{}", message)),
        }
    }
}

struct MessageVisitor<'a>(&'a mut String);

impl<'a> tracing::field::Visit for MessageVisitor<'a> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            *self.0 = format!("{:?}", value);
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            *self.0 = value.to_string();
        }
    }

    fn record_i64(&mut self, _field: &tracing::field::Field, _value: i64) {}
    fn record_u64(&mut self, _field: &tracing::field::Field, _value: u64) {}
    fn record_bool(&mut self, _field: &tracing::field::Field, _value: bool) {}
    fn record_f64(&mut self, _field: &tracing::field::Field, _value: f64) {}
    fn record_error(&mut self, _field: &tracing::field::Field, _value: &(dyn std::error::Error + 'static)) {}
}
