//! PTY (伪终端) 会话管理

use anyhow::{Result, Context};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize, Child};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::sync::mpsc;

/// PTY 会话
pub struct PtySession {
    master: Option<Box<dyn MasterPty + Send>>,
    writer: Option<Arc<Mutex<Box<dyn Write + Send>>>>,
    reader_handle: Option<thread::JoinHandle<()>>,
    writer_handle: Option<thread::JoinHandle<()>>,
    child: Option<Box<dyn Child + Send>>,
    output_buffer: Arc<Mutex<Vec<u8>>>,
    input_sender: Option<mpsc::Sender<Vec<u8>>>,
    running: bool,
}

impl PtySession {
    /// 创建新的 PTY 会话
    pub fn new() -> Result<Self> {
        Ok(Self {
            master: None,
            writer: None,
            reader_handle: None,
            writer_handle: None,
            child: None,
            output_buffer: Arc::new(Mutex::new(Vec::new())),
            input_sender: None,
            running: false,
        })
    }

    /// 启动 PTY，返回使用的 shell 名称
    pub fn spawn(&mut self) -> Result<String> {
        let pty_size = PtySize {
            rows: 40,   // 默认高度，会被resize调整
            cols: 120,  // 默认宽度，会被resize调整
            pixel_width: 0,
            pixel_height: 0,
        };

        let pty_system = native_pty_system();
        let pty_pair = pty_system.openpty(pty_size)?;

        // 构建命令 - Windows 优先使用 pwsh.exe，回退到 cmd.exe
        let (child, shell_name): (Box<dyn Child + Send>, String) = if cfg!(windows) {
            // Windows: 先尝试 PowerShell，失败后回退到 cmd
            let mut pwsh_cmd = CommandBuilder::new("pwsh.exe");
            pwsh_cmd.arg("-NoLogo"); // 不显示 PowerShell 启动信息

            // 尝试使用 PowerShell
            match pty_pair.slave.spawn_command(pwsh_cmd) {
                Ok(child) => {
                    tracing::info!("Started PTY with pwsh.exe (PowerShell)");
                    (child, "pwsh.exe (PowerShell)".to_string())
                }
                Err(e) => {
                    // PowerShell 失败，回退到 cmd.exe
                    tracing::warn!("pwsh.exe not available: {}, falling back to cmd.exe", e);
                    let mut cmd_cmd = CommandBuilder::new("cmd.exe");
                    cmd_cmd.arg("/Q"); // 安静模式
                    let child = pty_pair.slave.spawn_command(cmd_cmd)
                        .context("Failed to spawn cmd.exe")?;
                    tracing::info!("Started PTY with cmd.exe (Command Prompt)");
                    (child, "cmd.exe (Command Prompt)".to_string())
                }
            }
        } else {
            // Unix: 使用 bash
            let mut bash_cmd = CommandBuilder::new("bash");
            bash_cmd.arg("-l"); // 登录 shell
            let child = pty_pair.slave.spawn_command(bash_cmd)
                .context("Failed to spawn bash")?;
            tracing::info!("Started PTY with bash");
            (child, "bash".to_string())
        };

        let writer = pty_pair.master.take_writer()?;
        let reader = pty_pair.master.try_clone_reader()?;

        let output_buffer = Arc::new(Mutex::new(Vec::new()));
        let output_buffer_clone = output_buffer.clone();

        // 启动读取线程
        let reader_handle = thread::spawn(move || {
            let mut reader = reader;
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut buffer = output_buffer_clone.lock().unwrap();
                        buffer.extend_from_slice(&buf[..n]);
                    }
                    Err(_) => break,
                }
            }
        });

        // 创建通道用于异步写入
        let (input_sender, input_receiver) = mpsc::channel::<Vec<u8>>();
        let writer_arc: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(Box::new(writer)));
        let writer_arc_clone = writer_arc.clone();

        // 启动写入线程
        let writer_handle = thread::spawn(move || {
            // 使用阻塞接收，循环处理所有待写入的数据
            while let Ok(data) = input_receiver.recv() {
                if let Ok(mut w) = writer_arc_clone.lock() {
                    let _ = w.write_all(&data);
                    let _ = w.flush();
                }
            }
            // 通道关闭，线程结束
        });

        self.running = true;
        self.master = Some(pty_pair.master);
        self.writer = Some(writer_arc);
        self.reader_handle = Some(reader_handle);
        self.writer_handle = Some(writer_handle);
        self.child = Some(child);
        self.output_buffer = output_buffer;
        self.input_sender = Some(input_sender);

        tracing::info!("PTY session started successfully");
        Ok(shell_name)
    }

    /// 发送字节（通过异步通道，不阻塞）
    pub fn send_bytes(&self, data: &[u8]) -> Result<()> {
        if !self.running {
            return Ok(());
        }

        // 通过通道发送，不阻塞
        if let Some(sender) = &self.input_sender {
            let _ = sender.send(data.to_vec());
        }
        Ok(())
    }

    /// 发送字符
    pub fn send_char(&self, c: char) -> Result<()> {
        let mut buf = [0u8; 4];
        let s = c.encode_utf8(&mut buf);
        self.send_bytes(s.as_bytes())
    }

    /// 发送行
    pub fn send_line(&self, line: &str) -> Result<()> {
        self.send_bytes(line.as_bytes())?;
        self.send_bytes(b"\r\n")
    }

    /// 读取输出
    pub fn read_output(&self) -> Result<String> {
        let mut buffer = self.output_buffer.lock().unwrap();
        let output = String::from_utf8_lossy(&buffer).to_string();
        buffer.clear();
        Ok(output)
    }

    /// 关闭 PTY
    pub fn close(&mut self) -> Result<()> {
        if !self.running {
            return Ok(());
        }

        self.running = false;

        // 发送 Ctrl+C
        let _ = self.send_bytes(&[0x03]);

        // 关闭写入通道（这会导致写入线程退出）
        drop(self.input_sender.take());
        self.input_sender = None;

        // 等待写入线程结束
        if let Some(handle) = self.writer_handle.take() {
            let _ = handle.join();
        }

        // 等待 reader 线程结束
        if let Some(handle) = self.reader_handle.take() {
            let _ = handle.join();
        }

        // 强制杀死子进程
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
        }

        tracing::info!("PTY session closed");
        Ok(())
    }

    /// 是否运行中
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// 调整 PTY 尺寸
    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<()> {
        if let Some(master) = &self.master {
            let size = PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            };
            master.resize(size)?;
            tracing::debug!("PTY resized to {}x{}", rows, cols);
        }
        Ok(())
    }
}

impl Default for PtySession {
    fn default() -> Self {
        Self::new().expect("Failed to create PTy session")
    }
}
