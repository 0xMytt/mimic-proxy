use crate::shared::infrastructure::logging::{LogLevel, LogContext};
use std::sync::{Arc, RwLock};
use std::fmt;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

/// 日志条目
#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: u64,
    pub level: LogLevel,
    pub context: LogContext,
    pub message: String,
}

/// 日志存储
///
/// 拥有独立的日志线程（mimic-logger），所有日志写入通过 channel 发送到该线程处理。
/// 日志线程负责：写入文件、维护内存缓冲区、更新快照供 Logs 视图读取。
///
/// 三个线程域完全分离：
/// - Proxy 线程：tokio runtime 处理 HTTP 代理
/// - TUI 线程：主 tokio task 处理 ratatui 渲染
/// - Logger 线程：独立 OS 线程处理日志 I/O
pub struct LogStore {
    sender: Option<Sender<LogEntry>>,
    snapshot: Arc<RwLock<Vec<LogEntry>>>,
    thread_handle: Option<thread::JoinHandle<()>>,
}

impl LogStore {
    /// 创建新的日志存储并启动日志线程
    ///
    /// - `max_entries`: 内存缓冲区最大条目数
    /// - `log_path`: 可选的日志文件路径（None = 不写文件）
    pub fn new(max_entries: usize, log_path: Option<&str>) -> Self {
        let (sender, receiver) = mpsc::channel::<LogEntry>();
        let snapshot: Arc<RwLock<Vec<LogEntry>>> =
            Arc::new(RwLock::new(Vec::with_capacity(max_entries)));
        let snap = snapshot.clone();

        let file = log_path.and_then(|path| {
            match OpenOptions::new().create(true).append(true).open(path) {
                Ok(f) => Some(f),
                Err(e) => {
                    eprintln!("[WARN] Failed to open log file '{}': {}", path, e);
                    None
                }
            }
        });

        let handle = thread::Builder::new()
            .name("mimic-logger".into())
            .spawn(move || {
                let mut buffer: Vec<LogEntry> = Vec::with_capacity(max_entries);
                let mut file = file;

                let mut flush_counter: u8 = 0;

                while let Ok(entry) = receiver.recv() {
                    if let Some(ref mut f) = file {
                        let _ = writeln!(
                            f,
                            "[{}][{:>5}][{}] {}",
                            entry.timestamp,
                            entry.level,
                            entry.context.module,
                            entry.message
                        );
                        flush_counter = flush_counter.wrapping_add(1);
                        if flush_counter % 10 == 0 {
                            let _ = f.flush();
                        }
                    }

                    buffer.push(entry);
                    if buffer.len() > max_entries {
                        buffer.remove(0);
                    }

                    if let Ok(mut s) = snap.write() {
                        *s = buffer.clone();
                    }
                }

                if let Some(ref mut f) = file {
                    let _ = f.flush();
                }
            })
            .expect("failed to spawn logging thread");

        Self {
            sender: Some(sender),
            snapshot,
            thread_handle: Some(handle),
        }
    }

    /// 添加日志条目（非阻塞，通过 channel 发送到日志线程）
    pub fn add(&self, level: LogLevel, context: LogContext, message: String) {
        let entry = LogEntry {
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            level,
            context,
            message,
        };

        if let Some(ref sender) = self.sender {
            let _ = sender.send(entry);
        }
    }

    /// 获取当前所有日志条目（从快照读取）
    pub fn entries(&self) -> Vec<LogEntry> {
        self.snapshot.read().unwrap().clone()
    }
}

impl Drop for LogStore {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
    }
}

/// Logger 实现
pub struct AppLogger {
    store: Arc<LogStore>,
    min_level: LogLevel,
}

impl AppLogger {
    pub fn new(store: Arc<LogStore>, min_level: LogLevel) -> Self {
        Self { store, min_level }
    }
}

impl crate::shared::infrastructure::logging::Logger for AppLogger {
    fn trace(&self, ctx: &LogContext, message: fmt::Arguments<'_>) {
        if self.is_enabled(LogLevel::Trace) {
            self.store.add(LogLevel::Trace, ctx.clone(), format!("{}", message));
        }
    }

    fn debug(&self, ctx: &LogContext, message: fmt::Arguments<'_>) {
        if self.is_enabled(LogLevel::Debug) {
            self.store.add(LogLevel::Debug, ctx.clone(), format!("{}", message));
        }
    }

    fn info(&self, ctx: &LogContext, message: fmt::Arguments<'_>) {
        if self.is_enabled(LogLevel::Info) {
            self.store.add(LogLevel::Info, ctx.clone(), format!("{}", message));
        }
    }

    fn warn(&self, ctx: &LogContext, message: fmt::Arguments<'_>) {
        if self.is_enabled(LogLevel::Warn) {
            self.store.add(LogLevel::Warn, ctx.clone(), format!("{}", message));
        }
    }

    fn error(&self, ctx: &LogContext, message: fmt::Arguments<'_>) {
        if self.is_enabled(LogLevel::Error) {
            self.store.add(LogLevel::Error, ctx.clone(), format!("{}", message));
        }
    }

    fn is_enabled(&self, level: LogLevel) -> bool {
        level as u8 >= self.min_level as u8
    }
}
