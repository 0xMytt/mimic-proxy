//! 终端服务
//!
//! 负责虚拟终端的业务逻辑

use anyhow::Result;
use async_trait::async_trait;
use std::sync::Arc;
use crossterm::event::KeyEvent;
use crate::infrastructure::{Logger, LogContext, EventBus, AppEvent};
use crate::terminal::{TerminalEmulator, TerminalContent};

/// 终端服务接口
#[async_trait]
pub trait TerminalService: Send + Sync {
    /// 启动终端
    async fn start(&self) -> Result<String>;

    /// 停止终端
    async fn stop(&self) -> Result<()>;

    /// 检查终端是否激活
    async fn is_active(&self) -> bool;

    /// 处理按键事件
    async fn handle_key(&self, key: KeyEvent) -> Result<()>;

    /// 发送原始字节到 PTY
    async fn send_bytes(&self, data: Vec<u8>) -> Result<()>;

    /// 发送一行文本到 PTY
    async fn send_line(&self, line: String) -> Result<()>;

    /// 更新终端（读取 PTY 输出）
    ///
    /// 返回是否处理了新数据
    async fn update(&self) -> Result<bool>;

    /// 获取显示内容（带样式和光标）
    async fn buffer(&self) -> TerminalContent;

    /// 调整终端尺寸
    async fn resize(&self, rows: u16, cols: u16) -> Result<()>;
}

/// 终端服务实现
pub struct TerminalServiceImpl {
    logger: Arc<dyn Logger>,
    event_bus: EventBus,
    emulator: Arc<tokio::sync::Mutex<TerminalEmulator>>,
}

impl TerminalServiceImpl {
    /// 创建新的终端服务
    pub fn new(
        logger: Arc<dyn Logger>,
        event_bus: EventBus,
    ) -> Result<Self> {
        let emulator = TerminalEmulator::new()?;

        Ok(Self {
            logger,
            event_bus,
            emulator: Arc::new(tokio::sync::Mutex::new(emulator)),
        })
    }

    /// 获取终端模拟器引用（用于渲染）
    pub fn emulator(&self) -> Arc<tokio::sync::Mutex<TerminalEmulator>> {
        self.emulator.clone()
    }

    /// 设置 ANSI 配色方案
    pub fn set_ansi_colors(&self, config: crate::terminal::AnsiColorConfig) {
        let emulator = self.emulator.clone();
        tokio::spawn(async move {
            let mut emu = emulator.lock().await;
            emu.set_ansi_colors(config);
        });
    }
}

#[async_trait]
impl TerminalService for TerminalServiceImpl {
    async fn start(&self) -> Result<String> {
        let ctx = LogContext::new("services::terminal");

        self.logger.info(&ctx, format_args!("Starting terminal"));

        let mut emulator = self.emulator.lock().await;

        if emulator.is_active() {
            self.logger.warn(&ctx, format_args!("Terminal already active"));
            return Ok("Already active".to_string());
        }

        let shell_name = emulator.start()?;

        self.logger.info(&ctx, format_args!("Terminal started with {}", shell_name));

        // 发布启动事件
        let _ = self.event_bus.publish(AppEvent::Terminal(
            crate::infrastructure::events::TerminalEvent::Started {
                shell: shell_name.clone(),
            }
        ));

        Ok(shell_name)
    }

    async fn stop(&self) -> Result<()> {
        let ctx = LogContext::new("services::terminal");

        let mut emulator = self.emulator.lock().await;

        if !emulator.is_active() {
            self.logger.warn(&ctx, format_args!("Terminal not active"));
            return Ok(());
        }

        emulator.stop()?;

        self.logger.info(&ctx, format_args!("Terminal stopped"));

        // 发布停止事件
        let _ = self.event_bus.publish(AppEvent::Terminal(
            crate::infrastructure::events::TerminalEvent::Stopped
        ));

        Ok(())
    }

    async fn is_active(&self) -> bool {
        self.emulator.lock().await.is_active()
    }

    async fn handle_key(&self, key: KeyEvent) -> Result<()> {
        let mut emulator = self.emulator.lock().await;
        emulator.handle_key_event(key)?;
        Ok(())
    }

    async fn send_bytes(&self, data: Vec<u8>) -> Result<()> {
        self.emulator.lock().await.send_bytes(&data)
    }

    async fn send_line(&self, line: String) -> Result<()> {
        self.emulator.lock().await.send_line(&line)
    }

    async fn update(&self) -> Result<bool> {
        let mut emulator = self.emulator.lock().await;
        emulator.update()
    }

    async fn buffer(&self) -> TerminalContent {
        self.emulator.lock().await.buffer()
    }

    async fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        let mut emulator = self.emulator.lock().await;
        emulator.resize(rows, cols)
    }
}

impl Clone for TerminalServiceImpl {
    fn clone(&self) -> Self {
        Self {
            logger: self.logger.clone(),
            event_bus: self.event_bus.clone(),
            emulator: self.emulator.clone(),
        }
    }
}
