//! 终端模拟器 - 使用 alacritty_terminal 解析 ANSI 转义序列

use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::{Arc, Mutex};
use super::pty::PtySession;
use super::AnsiColorConfig;

// alacritty_terminal 相关导入
use alacritty_terminal::term::{Term, Config, test::TermSize};
use alacritty_terminal::event::VoidListener;
use alacritty_terminal::vte::ansi;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::vte::ansi::Color;
use alacritty_terminal::grid::Dimensions;

/// 终端单元格样式
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalCellStyle {
    /// 前景色（RGB）
    pub fg: Option<(u8, u8, u8)>,
    /// 背景色（RGB）
    pub bg: Option<(u8, u8, u8)>,
    /// 是否粗体
    pub bold: bool,
    /// 是否斜体
    pub italic: bool,
    /// 是否下划线
    pub underline: bool,
}

/// 终端单元格
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalCell {
    /// 字符
    pub c: char,
    /// 样式
    pub style: TerminalCellStyle,
    /// 位置
    pub point: Point<usize>,
}

/// 光标形状
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    /// 块状光标
    Block,
    /// 下划线光标
    Underline,
    /// 竖线光标
    Beam,
    /// 隐藏光标
    Hidden,
    /// 空心块状光标
    HollowBlock,
}

/// 光标信息
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalCursor {
    /// 光标位置（行，列）
    pub point: Point<usize>,
    /// 光标形状
    pub shape: CursorShape,
}

/// 终端内容（带样式和光标）
#[derive(Clone, Debug)]
pub struct TerminalContent {
    /// 每行的内容（按行索引存储）
    pub lines: Vec<Vec<TerminalCell>>,
    /// 光标信息
    pub cursor: Option<TerminalCursor>,
    /// 显示的行数（终端高度）
    pub screen_lines: usize,
}

/// 相对亮度 (sRGB 线性化后加权和)
fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    let linearize = |c: u8| {
        let s = c as f64 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b)
}

/// WCAG 对比度
fn contrast_ratio(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> f64 {
    let l1 = relative_luminance(fg.0, fg.1, fg.2);
    let l2 = relative_luminance(bg.0, bg.1, bg.2);
    let lighter = l1.max(l2);
    let darker = l1.min(l2);
    (lighter + 0.05) / (darker + 0.05)
}

/// 当 fg 与 bg 对比度不足时，自动选择白色或黑色作为前景色
fn ensure_contrast(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> (u8, u8, u8) {
    if contrast_ratio(fg, bg) >= 3.0 {
        return fg;
    }
    // 选黑或白中对比度更好的那个
    let white: (u8, u8, u8) = (255, 255, 255);
    let black: (u8, u8, u8) = (0, 0, 0);
    if contrast_ratio(white, bg) >= contrast_ratio(black, bg) { white } else { black }
}

impl TerminalCellStyle {
    /// 从 alacritty_terminal Cell 创建样式
    fn from_cell(cell: &Cell, ansi_colors: &AnsiColorConfig) -> Self {
        // 处理前景色
        let fg = color_to_rgb(cell.fg, ansi_colors);

        // 处理背景色
        let bg = color_to_rgb(cell.bg, ansi_colors);

        // 自动对比度：当 fg 和 bg 都已知且对比度不足时翻转 fg
        let fg = match (fg, bg) {
            (Some(f), Some(b)) => Some(ensure_contrast(f, b)),
            (f, _) => f,
        };

        use alacritty_terminal::term::cell::Flags;
        TerminalCellStyle {
            fg,
            bg,
            bold: cell.flags.contains(Flags::BOLD),
            italic: cell.flags.contains(Flags::ITALIC),
            underline: cell.flags.contains(Flags::UNDERLINE),
        }
    }
}

/// 将 alacritty_terminal 的颜色转换为 RGB
fn color_to_rgb(color: Color, ansi_colors: &AnsiColorConfig) -> Option<(u8, u8, u8)> {
    match color {
        Color::Named(named) => {
            let idx = named as usize;
            Some(match idx {
                0..=15 => ansi_colors.get(idx),
                256 => ansi_colors.foreground,  // NamedColor::Foreground
                257 => ansi_colors.background,  // NamedColor::Background
                _ => ansi_colors.get(7),
            })
        }
        Color::Spec(rgb) => {
            Some((rgb.r, rgb.g, rgb.b))
        }
        Color::Indexed(_) => None,
    }
}

/// 转换光标形状
fn cursor_shape_from_alacritty(shape: alacritty_terminal::vte::ansi::CursorShape) -> CursorShape {
    match shape {
        alacritty_terminal::vte::ansi::CursorShape::Block => CursorShape::Block,
        alacritty_terminal::vte::ansi::CursorShape::Underline => CursorShape::Underline,
        alacritty_terminal::vte::ansi::CursorShape::Beam => CursorShape::Beam,
        alacritty_terminal::vte::ansi::CursorShape::Hidden => CursorShape::Hidden,
        alacritty_terminal::vte::ansi::CursorShape::HollowBlock => CursorShape::HollowBlock,
    }
}

// // 写入调试日志到文件（已禁用）
// fn debug_log(msg: &str) {
//     if let Ok(mut file) = OpenOptions::new()
//         .append(true)
//         .create(true)
//         .open("debug_terminal.log")
//     {
//         let _ = writeln!(file, "{}", msg);
//         let _ = file.flush();
//     }
// }

/// 终端模拟器
pub struct TerminalEmulator {
    pty: PtySession,
    term: Arc<Mutex<Term<VoidListener>>>,
    parser: Mutex<ansi::Processor>,
    active: bool,
    width: usize,
    height: usize,
    ansi_colors: AnsiColorConfig,
}

impl TerminalEmulator {
    /// 创建新的终端模拟器
    pub fn new() -> Result<Self> {
        let width = 80;
        let height = 24;
        let size = TermSize::new(width, height);
        let config = Config::default();
        let term = Term::new(config, &size, VoidListener);

        Ok(Self {
            pty: PtySession::new()?,
            term: Arc::new(Mutex::new(term)),
            parser: Mutex::new(ansi::Processor::new()),
            active: false,
            width,
            height,
            ansi_colors: AnsiColorConfig::default(),
        })
    }

    /// 设置 ANSI 配色方案
    pub fn set_ansi_colors(&mut self, config: AnsiColorConfig) {
        self.ansi_colors = config;
    }

    /// 启动终端，返回使用的 shell 名称
    pub fn start(&mut self) -> Result<String> {
        self.active = true;
        let shell_name = self.pty.spawn()?;
        tracing::info!("Terminal emulator started with {}", shell_name);
        Ok(shell_name)
    }

    /// 停止终端
    pub fn stop(&mut self) -> Result<()> {
        self.active = false;
        self.pty.close()?;
        tracing::info!("Terminal emulator stopped");
        Ok(())
    }

    /// 是否活动
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// 调整终端尺寸
    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<()> {
        if self.width as u16 == cols && self.height as u16 == rows {
            return Ok(());
        }

        self.width = cols as usize;
        self.height = rows as usize;

        // 调整PTY尺寸
        self.pty.resize(rows, cols)?;

        // 调整alacritty终端尺寸
        let size = TermSize::new(self.width, self.height);
        let mut term = self.term.lock().unwrap();
        term.resize(size);

        // debug_log(&format!("Terminal resized to {}x{}", cols, rows));
        Ok(())
    }

    /// 处理键盘输入
    ///
    /// 借鉴 alacritty 的 key → byte 转换逻辑：
    /// - Ctrl+<letter> → 控制码 (0x01-0x1A)，类似 alacritty 的 text_with_all_modifiers()
    /// - Alt+<char> → ESC + char
    /// - 其他按键 → 标准终端转义序列
    pub fn handle_key_event(&mut self, event: KeyEvent) -> Result<()> {
        if !self.active {
            return Ok(());
        }

        // 只处理按键按下事件，忽略释放和重复事件
        if event.kind != crossterm::event::KeyEventKind::Press {
            return Ok(());
        }

        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        let alt = event.modifiers.contains(KeyModifiers::ALT);

        match event.code {
            // Ctrl+<letter> → 控制码 (0x01–0x1A)
            // 如 Ctrl+A → 0x01, Ctrl+C → 0x03 (SIGINT), Ctrl+D → 0x04 (EOF)
            KeyCode::Char(c) if ctrl && c.is_ascii_alphabetic() => {
                let code = (c.to_ascii_uppercase() as u8) - b'A' + 1;
                self.pty.send_bytes(&[code])?;
            }

            // Alt+<char> → ESC + char (alacritty 的 alt_send_esc)
            KeyCode::Char(c) if alt => {
                self.pty.send_bytes(b"\x1b")?;
                self.pty.send_char(c)?;
            }

            // 普通字符
            KeyCode::Char(c) => {
                self.pty.send_char(c)?;
            }

            // Enter
            KeyCode::Enter => {
                self.pty.send_bytes(b"\r")?;
            }

            // Tab
            KeyCode::Tab => {
                self.pty.send_bytes(b"\t")?;
            }

            // Backspace (发送 0x7f = DEL，这是大多数终端使用的)
            KeyCode::Backspace => {
                self.pty.send_bytes(&[0x7f])?;
            }

            // Delete (发送 ESC [ 3 ~)
            KeyCode::Delete => {
                self.pty.send_bytes(&[0x1b, b'[', b'3', b'~'])?;
            }

            // 方向键
            KeyCode::Up => {
                self.pty.send_bytes(&[0x1b, b'[', b'A'])?; // ESC [ A
            }
            KeyCode::Down => {
                self.pty.send_bytes(&[0x1b, b'[', b'B'])?; // ESC [ B
            }
            KeyCode::Right => {
                self.pty.send_bytes(&[0x1b, b'[', b'C'])?; // ESC [ C
            }
            KeyCode::Left => {
                self.pty.send_bytes(&[0x1b, b'[', b'D'])?; // ESC [ D
            }

            _ => {}
        }

        Ok(())
    }

    /// 更新屏幕内容（从 PTY 读取输出）
    ///
    /// 返回是否处理了新数据（可用于调用者决定是否需要刷新缓存）
    pub fn update(&mut self) -> Result<bool> {
        if !self.active {
            return Ok(false);
        }

        // 读取 PTY 输出
        let output = self.pty.read_output()?;
        if !output.is_empty() {
            let mut term = self.term.lock().unwrap();
            let mut parser = self.parser.lock().unwrap();

            // 使用 vte::ansi::Processor 处理字节输入
            for byte in output.as_bytes() {
                parser.advance(&mut *term, *byte);
            }
            return Ok(true);
        }

        Ok(false)
    }

    /// 获取显示内容（带样式和光标）
    ///
    /// 返回所有行，包括滚动历史（scrollback）和当前可见行。
    /// - lines[0..history_size] = 历史行（最旧的在最前）
    /// - lines[history_size..] = 当前可见行
    /// - 可见行的 point 使用视口坐标（0..screen_lines），历史行的 point 使用 >= screen_lines 的偏移量以避免与光标冲突
    pub fn buffer(&self) -> TerminalContent {
        let term = self.term.lock().unwrap();
        let grid = term.grid();
        let screen_lines = grid.screen_lines();
        let total_lines = grid.total_lines();
        let history_size = total_lines - screen_lines;

        // 获取光标信息（从 renderable_content 获取，与当前实现一致）
        let renderable = term.renderable_content();
        let display_offset = renderable.display_offset;
        let cursor = if renderable.cursor.shape != alacritty_terminal::vte::ansi::CursorShape::Hidden {
            let cursor_point = renderable.cursor.point;
            if let Some(viewport_point) = alacritty_terminal::term::point_to_viewport(display_offset, cursor_point) {
                Some(TerminalCursor {
                    point: viewport_point,
                    shape: cursor_shape_from_alacritty(renderable.cursor.shape),
                })
            } else {
                None
            }
        } else {
            None
        };

        let mut lines: Vec<Vec<TerminalCell>> = Vec::with_capacity(total_lines);

        // 1. 历史行（grid 行号 < 0）
        for i in 0..history_size {
            let grid_line = -(history_size as i32) + i as i32;
            let row = &grid[Line(grid_line)];
            let mut cells = Vec::new();
            // 使用 >= screen_lines 的偏移量，确保不与光标坐标冲突
            let point_line = screen_lines + i;
            for col in 0..grid.columns() {
                let cell = &row[Column(col)];
                // 跳过宽字符占位格，避免渲染多余空格
                use alacritty_terminal::term::cell::Flags;
                if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                cells.push(TerminalCell {
                    c: cell.c,
                    style: TerminalCellStyle::from_cell(cell, &self.ansi_colors),
                    point: Point { line: point_line, column: Column(col) },
                });
            }
            lines.push(cells);
        }

        // 2. 可见行（grid 行号 >= 0）
        for i in 0..screen_lines {
            let row = &grid[Line(i as i32)];
            let mut cells = Vec::new();
            for col in 0..grid.columns() {
                let cell = &row[Column(col)];
                // 跳过宽字符占位格
                use alacritty_terminal::term::cell::Flags;
                if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                cells.push(TerminalCell {
                    c: cell.c,
                    style: TerminalCellStyle::from_cell(cell, &self.ansi_colors),
                    point: Point { line: i, column: Column(col) },
                });
            }
            lines.push(cells);
        }

        TerminalContent { lines, cursor, screen_lines }
    }

    /// 发送原始字节到 PTY
    pub fn send_bytes(&self, data: &[u8]) -> Result<()> {
        self.pty.send_bytes(data)
    }

    /// 发送一行文本到 PTY
    pub fn send_line(&self, line: &str) -> Result<()> {
        self.pty.send_line(line)
    }
}

impl Default for TerminalEmulator {
    fn default() -> Self {
        Self::new().expect("Failed to create terminal emulator")
    }
}
