//! 事件处理
//!
//! 处理 Crossterm 事件并转换为应用事件
//!
//! 架构设计（解决 Windows 输入法导致 event::read() 阻塞的问题）：
//!
//! ┌──────────────────────────────────────────────────────────────┐
//! │  Reader Thread (1个)  │  Dispatcher Thread (1个)  │  Main  │
//! │  event::read() 循环   │  recv_timeout(100ms)     │  Loop  │
//! │     ↓                 │     ↓                     │   ↑    │
//! │  raw_tx.send(evt)     │  tx.send(KeyEvent)        │  rx    │
//! └──────────────────────────────────────────────────────────────┘
//!
//! 如果 Reader 因 IME 阻塞在 event::read() 上，Dispatcher 会在 100ms
//! 后超时继续运行。Reader 恢复后事件自动恢复，UI 不会卡死。
//!
//! 看门狗：若连续 50 次超时（约 5 秒），推定 Reader 被 IME 阻塞，输出警告。

use crossterm::event::{self, Event as CrosstermEvent, KeyEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::shared::infrastructure::{Logger, LogContext};

/// 终端事件
#[derive(Debug, Clone)]
pub enum TerminalEvent {
    /// 键盘输入
    Input(KeyEvent),
    /// 终端粘贴（bracketed paste）
    Paste(String),
    /// 定时器
    Tick,
}

/// 事件处理器
pub struct Events {
    rx: mpsc::Receiver<TerminalEvent>,
    shutdown_flag: Arc<AtomicBool>,
}

impl Events {
    /// 创建新的事件处理器
    pub fn new(logger: Arc<dyn Logger>) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = LogContext::new("app::input_reader");
        let shutdown_flag = Arc::new(AtomicBool::new(false));

        // ========== 启动事件系统（双线程架构）==========
        thread::spawn({
            let shutdown_flag = shutdown_flag.clone();
            move || {
                while !shutdown_flag.load(Ordering::Relaxed) {
                    // 每次 Reader 死亡后重启（外层循环）
                    let (raw_tx, raw_rx) = mpsc::channel::<CrosstermEvent>();
                    let logger = logger.clone();

                    // ---- Reader 线程：只管读，可能被 IME 阻塞 ----
                    let reader_logger = logger.clone();
                    let reader_ctx = ctx.clone();
                    let reader_shutdown = shutdown_flag.clone();
                    thread::spawn(move || {
                        while !reader_shutdown.load(Ordering::Relaxed) {
                            // 防御 panic
                            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                match event::read() {
                                    Ok(evt) => {
                                        // 发送事件到 Dispatcher；如果通道已关闭（Dispatcher 重启），忽略
                                        let _ = raw_tx.send(evt);
                                    }
                                    Err(_) => {
                                        thread::sleep(Duration::from_millis(10));
                                    }
                                }
                            }));

                            if let Err(e) = result {
                                reader_logger.warn(&reader_ctx, format_args!("reader panicked, restarting its loop: {:?}", e));
                                thread::sleep(Duration::from_millis(100));
                            }
                        }
                    });

                    // ---- Dispatcher 线程：超时接收，转发 KeyEvent ----
                    let mut timeout_count: u32 = 0;
                    let mut watchdog_triggered = false;
                    let dispatcher_logger = logger.clone();
                    let dispatcher_ctx = ctx.clone();
                    loop {
                        // 检查退出标志
                        if shutdown_flag.load(Ordering::Relaxed) {
                            dispatcher_logger.info(&dispatcher_ctx, format_args!("dispatcher: shutdown flag set, exiting"));
                            return;
                        }

                        match raw_rx.recv_timeout(Duration::from_millis(100)) {
                            Ok(evt) => {
                                timeout_count = 0;
                                watchdog_triggered = false;
                                if let CrosstermEvent::Key(key) = evt {
                                    if tx.send(TerminalEvent::Input(key)).is_err() {
                                        // 主循环已退出，停止 Dispatch
                                        dispatcher_logger.info(&dispatcher_ctx, format_args!("dispatcher: main loop exited, stopping"));
                                        return;
                                    }
                                } else if let CrosstermEvent::Paste(text) = evt {
                                    if tx.send(TerminalEvent::Paste(text)).is_err() {
                                        dispatcher_logger.info(&dispatcher_ctx, format_args!("dispatcher: main loop exited, stopping"));
                                        return;
                                    }
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                timeout_count += 1;
                                // 看门狗：连续 50 次超时（~5 秒）推定 Reader 被 IME 阻塞
                                if timeout_count >= 50 && !watchdog_triggered {
                                    dispatcher_logger.warn(&dispatcher_ctx, format_args!("watchdog: reader appears blocked (IME?); main loop continues"));
                                    watchdog_triggered = true;
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => {
                                dispatcher_logger.warn(&dispatcher_ctx, format_args!("reader thread disconnected, restarting..."));
                                thread::sleep(Duration::from_millis(100));
                                break; // 跳出内层循环，外层循环重启 Reader
                            }
                        }
                    }
                }
            }
        });

        Self { rx, shutdown_flag }
    }

    /// 设置关闭标志（用于程序退出时通知事件系统线程退出）
    pub fn shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::Relaxed);
    }

    /// 尝试获取下一个事件（非阻塞）
    pub fn try_recv(&self) -> Result<TerminalEvent, mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}
