//! 统一颜色主题
//!
//! 所有 TUI 视图的颜色从此入口获取，确保全局一致性。

use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders};
use once_cell::sync::Lazy;

/// 全局主题实例
pub static THEME: Lazy<Theme> = Lazy::new(Theme::default);

/// 统一颜色主题
#[derive(Debug, Clone)]
pub struct Theme {
    // ========== 通用 UI ==========
    /// 全局背景颜色 (黑色)
    pub bg: Color,
    /// 区块标题 (Blue + Bold)
    pub title: Style,
    /// 区块边框 (Cyan)
    pub border: Style,
    /// 字段标签 (Gray)
    pub label: Style,
    /// 字段值 (White)
    pub value: Style,
    /// 高亮提示、操作说明 (Yellow)
    pub highlight: Style,
    /// 快捷键按键 (White + Bold)
    pub shortcut_key: Style,
    /// 帮助视图快捷键按键 (Black fg + Yellow bg)
    pub help_keycap: Style,
    /// 次要/截断文本 (DarkGray)
    pub secondary: Style,
    /// 不可见字符视觉标记 (极暗灰)
    pub marker: Style,

    // ========== 标签栏 ==========
    /// 当前标签页 (Black fg + Cyan bg)
    pub tab_active: Style,
    /// 非当前标签页 (White fg)
    pub tab_inactive: Style,
    /// 标签栏边框 (Cyan)
    pub tab_border: Style,

    // ========== 选中 & 拦截 ==========
    /// 选中行 (Black fg + White bg)
    pub selected_bg: Style,
    /// 选中 + 被拦截行 (Black fg + Red bg)
    pub intercepted_selected: Style,
    /// 被拦截未选中 (Red fg)
    pub intercepted_fg: Style,
    /// 文本选中高亮背景色 (深灰色，用于编辑器内文本选择)
    pub selection_bg: Color,
    /// 光标高亮背景色 (比弹窗背景更亮，用于Checkbox光标)
    pub cursor_highlight_bg: Color,
    /// 补全弹窗选中项背景色
    pub completion_selected: Style,
    /// 补全匹配前缀高亮色
    pub completion_highlight: Style,

    // ========== 状态指示 ==========
    /// 运行中 (Green + Bold)
    pub status_running: Style,
    /// 已停止 (Red + Bold)
    pub status_stopped: Style,
    /// 状态栏 — Proxy 标签 (Cyan)
    pub statusbar_proxy: Style,
    /// 状态栏 — Intercept 标签 (Yellow)
    pub statusbar_intercept: Style,

    // ========== 弹窗 ==========
    /// 弹窗背景色（比默认背景色亮）
    pub popup_bg: Color,
    /// 弹窗边框（Cyan）
    pub popup_border: Style,
    /// 弹窗标题（Blue + Bold）
    pub popup_title: Style,
    /// 弹窗内容样式（白色前景）
    pub popup_text: Style,
    /// 弹窗选中项背景色
    pub popup_selected_bg: Color,

    // ========== 确认对话框 ==========
    /// 对话框边框 (Yellow)
    pub dialog_border: Style,
    /// 确认按钮选中态 (Black fg + Green bg)
    pub dialog_confirm: Style,
    /// 取消按钮选中态 (Black fg + Red bg)
    pub dialog_cancel: Style,
    /// 对话框消息 (White)
    pub dialog_text: Style,
    /// 对话框快捷键提示 (Gray)
    pub dialog_hint: Style,
    /// 确认按钮非选中态 (Green fg)
    pub dialog_confirm_inactive: Style,
    /// 取消按钮非选中态 (Red fg)
    pub dialog_cancel_inactive: Style,

    // ========== Vim 模式背景色 ==========
    pub vim_command_bg: Color,

    // ========== Vim 光标颜色 ==========
    pub vim_cursor_normal: Color,
    pub vim_cursor_insert: Color,
    pub vim_cursor_select: Color,
    pub vim_cursor_command: Color,

    // ========== 跳转标签 ==========
    /// 跳转标签文字 (Normal 光标背景色 + Bold)
    pub jump_label: Style,

    // ========== HTTP 渲染 ==========
    /// HTTP 版本号通用 (Yellow)
    pub http_version: Style,
    /// HTTP/1.1 版本号独特颜色 (Magenta)
    pub http_version_11: Style,
    /// Header 名称 (Cyan)
    pub http_header_name: Style,
    /// Header 分隔符 ": " (DarkGray)
    pub http_header_sep: Style,
    /// Header 值 (White)
    pub http_header_value: Style,
    /// URL 路径 (White)
    pub http_url_path: Style,
    /// URL 参数名称 (CYAN)
    pub http_url_param_name: Style,
    /// URL 参数值 (Yellow)
    pub http_url_param_value: Style,
    /// URL 参数分隔符 & (Gray)
    pub http_url_sep: Style,

    // ========== 语法高亮 ==========
    /// HTTP 方法 (GET/POST/etc)
    pub vim_method: Style,
    /// HTTP URL
    pub http_url: Style,
    /// HTTP Header (通用)
    pub http_header: Style,
    /// 常量值
    pub constant: Style,
    /// 数字
    pub number: Style,
    /// 字符串
    pub string: Style,
    /// 注释
    pub comment: Style,

    // ========== Body 语法高亮 ==========
    /// Body 暗灰色（标点符号）
    pub body_dark_gray: Color,
    /// Body 亮灰色（数字、布尔值、属性名）
    pub body_light_gray: Color,
    /// Body 白色（字符串、标签名）
    pub body_white: Color,

    // ========== 日志级别 ==========
    /// Error 级别 (Red)
    pub log_error: Style,
    /// Warn 级别 (Yellow)
    pub log_warn: Style,
    /// Info 级别 (Green)
    pub log_info: Style,
    /// Debug 级别 (DarkGray)
    pub log_debug: Style,
    /// Trace 级别 (DarkGray)
    pub log_trace: Style,

    // ========== Hex 转储 ==========
    /// 偏移地址 (DarkGray)
    pub hex_offset: Style,
    /// 十六进制字节 (Cyan)
    pub hex_byte: Style,
    /// ASCII 可打印字符 (White)
    pub hex_ascii: Style,
    /// ASCII 不可打印字符 (DarkGray)
    pub hex_ascii_dot: Style,
    /// Hex header 字节 (黄色)
    pub hex_header: Style,
    /// Hex 光标选中 header 字节 (黄色背景 + 背景色前景)
    pub hex_cursor_header: Style,
    /// Hex 光标选中 body 字节 (蓝色背景 + 背景色前景)
    pub hex_cursor_body: Style,
    /// Hex ASCII 光标字符 (红色背景 + 背景色前景)
    pub hex_ascii_cursor: Style,

    // ========== 终端视图 ==========
    /// 聚焦时边框 (Cyan)
    pub term_border_focus: Style,
    /// 失焦时边框 (DarkGray)
    pub term_border_blur: Style,
    /// 终端光标 (White)
    pub term_cursor: Style,
    pub term_focus_indicator: Style,

    // ========== 终端 ANSI 16色 ==========
    /// ANSI Black (0)
    pub ansi_black: Color,
    /// ANSI Red (1)
    pub ansi_red: Color,
    /// ANSI Green (2)
    pub ansi_green: Color,
    /// ANSI Yellow (3)
    pub ansi_yellow: Color,
    /// ANSI Blue (4)
    pub ansi_blue: Color,
    /// ANSI Magenta (5)
    pub ansi_magenta: Color,
    /// ANSI Cyan (6)
    pub ansi_cyan: Color,
    /// ANSI White (7)
    pub ansi_white: Color,
    /// ANSI BrightBlack (8)
    pub ansi_bright_black: Color,
    /// ANSI BrightRed (9)
    pub ansi_bright_red: Color,
    /// ANSI BrightGreen (10)
    pub ansi_bright_green: Color,
    /// ANSI BrightYellow (11)
    pub ansi_bright_yellow: Color,
    /// ANSI BrightBlue (12)
    pub ansi_bright_blue: Color,
    /// ANSI BrightMagenta (13)
    pub ansi_bright_magenta: Color,
    /// ANSI BrightCyan (14)
    pub ansi_bright_cyan: Color,
    /// ANSI BrightWhite (15)
    pub ansi_bright_white: Color,
}

impl Default for Theme {
    fn default() -> Self {
        // Monokai Pro Octagon palette
        const BG: Color = Color::Rgb(22, 24, 33);
        const SURFACE3: Color = Color::Rgb(58, 61, 75);
        const GREY: Color = Color::Rgb(83, 87, 99);      // base4  #535763
        const GREY_L: Color = Color::Rgb(105, 109, 119); // base5  #696d77
        const GREY_L2: Color = Color::Rgb(118, 123, 129); // base6 #767b81
        const TEXT: Color = Color::Rgb(234, 242, 241);   // base8  #eaf2f1
        const RED: Color = Color::Rgb(255, 101, 122);    // #ff657a
        const ORANGE: Color = Color::Rgb(255, 155, 94);  // #ff9b5e
        const YELLOW: Color = Color::Rgb(255, 215, 109); // #ffd76d
        const GREEN: Color = Color::Rgb(186, 215, 97);   // #bad761
        const BLUE: Color = Color::Rgb(156, 209, 187);   // #9cd1bb
        const PURPLE: Color = Color::Rgb(195, 154, 201); // #c39ac9
        const CYAN: Color = Color::Rgb(100, 100, 255);   // #6464FF

        Self {
            // ===== 通用 UI =====
            bg: BG,
            title: Style::default()
                .fg(BLUE).add_modifier(Modifier::BOLD),
            border: Style::default()
                .fg(BLUE),
            label: Style::default()
                .fg(GREY_L),
            value: Style::default()
                .fg(TEXT),
            highlight: Style::default()
                .fg(YELLOW),
            shortcut_key: Style::default()
                .fg(TEXT).add_modifier(Modifier::BOLD),
            help_keycap: Style::default()
                .fg(BG).bg(YELLOW),
            secondary: Style::default()
                .fg(GREY),
            marker: Style::default()
                .fg(GREY_L),

            // ===== 标签栏 =====
            tab_active: Style::default()
                .fg(TEXT).bg(SURFACE3),
            tab_inactive: Style::default()
                .fg(GREY_L2),
            tab_border: Style::default()
                .fg(BLUE),

            // ===== 选中 & 拦截 =====
            selected_bg: Style::default()
                .fg(TEXT).bg(SURFACE3),
            intercepted_selected: Style::default()
                .fg(BG).bg(RED),
            intercepted_fg: Style::default()
                .fg(RED),
            selection_bg: SURFACE3,
            cursor_highlight_bg: GREY_L2,  // 比弹窗背景 SURFACE3 更亮，用于光标高亮
            completion_selected: Style::default()
                .fg(BG).bg(GREEN),
            completion_highlight: Style::default()
                .fg(YELLOW).add_modifier(Modifier::BOLD),

            // ===== 状态指示 =====
            status_running: Style::default()
                .fg(GREEN).add_modifier(Modifier::BOLD),
            status_stopped: Style::default()
                .fg(RED).add_modifier(Modifier::BOLD),
            statusbar_proxy: Style::default()
                .fg(BLUE),
            statusbar_intercept: Style::default()
                .fg(YELLOW),

            // ===== 弹窗 =====
            popup_bg: SURFACE3,
            popup_border: Style::default()
                .fg(BLUE),
            popup_title: Style::default()
                .fg(BLUE).add_modifier(Modifier::BOLD),
            popup_text: Style::default()
                .fg(TEXT),
            popup_selected_bg: GREEN,

            // ===== 确认对话框 =====
            dialog_border: Style::default()
                .fg(YELLOW),
            dialog_confirm: Style::default()
                .fg(SURFACE3).bg(GREEN).add_modifier(Modifier::BOLD),
            dialog_cancel: Style::default()
                .fg(SURFACE3).bg(RED).add_modifier(Modifier::BOLD),
            dialog_text: Style::default()
                .fg(TEXT),
            dialog_hint: Style::default()
                .fg(GREY_L),
            dialog_confirm_inactive: Style::default()
                .fg(GREEN),
            dialog_cancel_inactive: Style::default()
                .fg(RED),

            // ===== Vim 模式 =====
            vim_command_bg: YELLOW,

            // ===== Vim 光标 =====
            vim_cursor_normal: RED,
            vim_cursor_insert: TEXT,
            vim_cursor_select: GREEN,
            vim_cursor_command: TEXT,

            // ===== 跳转标签 =====
            jump_label: Style::default()
                .fg(RED).add_modifier(Modifier::BOLD),

            // ===== HTTP 渲染 =====
            http_version: Style::default()
                .fg(YELLOW),
            http_version_11: Style::default()
                .fg(RED),
            http_header_name: Style::default()
                .fg(BLUE),
            http_header_sep: Style::default()
                .fg(GREY),
            http_header_value: Style::default()
                .fg(TEXT),
            http_url_path: Style::default()
                .fg(TEXT),
            http_url_param_name: Style::default()
                .fg(CYAN),
            http_url_param_value: Style::default()
                .fg(YELLOW),
            http_url_sep: Style::default()
                .fg(GREY),

            // ===== 语法高亮 =====
            vim_method: Style::default()
                .fg(GREEN),
            http_url: Style::default()
                .fg(BLUE),
            http_header: Style::default()
                .fg(BLUE),
            constant: Style::default()
                .fg(YELLOW),
            number: Style::default()
                .fg(ORANGE),
            string: Style::default()
                .fg(GREEN),
            comment: Style::default()
                .fg(GREY_L),

            // ===== Body 语法高亮 =====
            body_dark_gray: Color::Rgb(80, 80, 80),
            body_light_gray: Color::Rgb(160, 160, 160),
            body_white: Color::Rgb(220, 220, 220),

            // ===== 日志级别 =====
            log_error: Style::default()
                .fg(RED),
            log_warn: Style::default()
                .fg(YELLOW),
            log_info: Style::default()
                .fg(GREEN),
            log_debug: Style::default()
                .fg(GREY_L),
            log_trace: Style::default()
                .fg(GREY),

            // ===== Hex 转储 =====
            hex_offset: Style::default()
                .fg(GREY_L),
            hex_byte: Style::default()
                .fg(BLUE),
            hex_ascii: Style::default()
                .fg(TEXT),
            hex_ascii_dot: Style::default()
                .fg(GREY_L),
            hex_header: Style::default()
                .fg(YELLOW),
            hex_cursor_header: Style::default()
                .bg(YELLOW)
                .fg(BG),
            hex_cursor_body: Style::default()
                .bg(BLUE)
                .fg(BG),
            hex_ascii_cursor: Style::default()
                .bg(RED)
                .fg(BG),

            // ===== 终端 =====
            term_border_focus: Style::default()
                .fg(BLUE),
            term_border_blur: Style::default()
                .fg(GREY),
            term_cursor: Style::default()
                .fg(TEXT),
            term_focus_indicator: Style::default()
                .fg(BLUE),

            // ===== 终端 ANSI 16色 =====
            ansi_black: BG,
            ansi_red: RED,
            ansi_green: GREEN,
            ansi_yellow: YELLOW,
            ansi_blue: BLUE,
            ansi_magenta: PURPLE,
            ansi_cyan: Color::Rgb(51, 187, 200),
            ansi_white: TEXT,
            ansi_bright_black: GREY,
            ansi_bright_red: Color::Rgb(255, 85, 85),
            ansi_bright_green: Color::Rgb(144, 212, 80),
            ansi_bright_yellow: Color::Rgb(255, 235, 130),
            ansi_bright_blue: Color::Rgb(130, 200, 200),
            ansi_bright_magenta: Color::Rgb(220, 140, 220),
            ansi_bright_cyan: Color::Rgb(80, 220, 220),
            ansi_bright_white: Color::Rgb(255, 255, 255),
        }
    }
}

impl Theme {
    pub fn get_method_color(&self, method: &str) -> Color {
        match method {
            "GET" => self.ansi_green,
            "POST" => self.ansi_yellow,
            "PUT" | "HEAD" => self.ansi_blue,
            "DELETE" => self.ansi_red,
            "PATCH" | "TRACE" => self.ansi_magenta,
            "OPTIONS" => self.value.fg.unwrap_or(self.ansi_white),
            "CONNECT" => self.ansi_green,
            _ => self.value.fg.unwrap_or(self.ansi_white),
        }
    }

    pub fn get_method_style(&self, method: &str) -> Style {
        Style::default().fg(self.get_method_color(method))
    }

    pub fn get_status_color(&self, status: u16) -> Color {
        match status {
            200..=299 => self.ansi_green,
            300..=399 => self.ansi_yellow,
            400..=499 => self.ansi_red,
            500..=599 => self.ansi_magenta,
            _ => self.ansi_bright_black,
        }
    }

    pub fn get_status_style(&self, status: u16) -> Style {
        Style::default().fg(self.get_status_color(status))
    }

    pub fn get_log_level_color(&self, level: &crate::shared::infrastructure::logging::LogLevel) -> Color {
        match level {
            crate::shared::infrastructure::logging::LogLevel::Error => self.log_error.fg.unwrap_or(self.ansi_red),
            crate::shared::infrastructure::logging::LogLevel::Warn => self.log_warn.fg.unwrap_or(self.ansi_yellow),
            crate::shared::infrastructure::logging::LogLevel::Info => self.log_info.fg.unwrap_or(self.ansi_green),
            crate::shared::infrastructure::logging::LogLevel::Debug => self.log_debug.fg.unwrap_or(self.ansi_bright_black),
            crate::shared::infrastructure::logging::LogLevel::Trace => self.log_trace.fg.unwrap_or(self.ansi_bright_black),
        }
    }

    pub fn get_log_level_style(&self, level: &crate::shared::infrastructure::logging::LogLevel) -> Style {
        Style::default().fg(self.get_log_level_color(level))
    }

    /// 创建统一的弹窗样式（无边框）
    pub fn popup_block(&self) -> Block<'static> {
        Block::default()
            .style(Style::default().bg(self.popup_bg))
    }

    /// 创建统一的带边框弹窗样式
    pub fn popup_bordered_block(&self) -> Block<'static> {
        Block::default()
            .borders(Borders::ALL)
            .border_style(self.popup_border)
            .style(Style::default().bg(self.popup_bg))
    }

    /// 获取终端 ANSI 配色方案
    pub fn ansi_color_config(&self) -> crate::terminal::AnsiColorConfig {
        use crate::terminal::AnsiColorConfig;
        fn to_rgb(c: Color) -> (u8, u8, u8) {
            match c {
                Color::Rgb(r, g, b) => (r, g, b),
                _ => (0, 0, 0),
            }
        }
        AnsiColorConfig {
            black: to_rgb(self.ansi_black),
            red: to_rgb(self.ansi_red),
            green: to_rgb(self.ansi_green),
            yellow: to_rgb(self.ansi_yellow),
            blue: to_rgb(self.ansi_blue),
            magenta: to_rgb(self.ansi_magenta),
            cyan: to_rgb(self.ansi_cyan),
            white: to_rgb(self.ansi_white),
            bright_black: to_rgb(self.ansi_bright_black),
            bright_red: to_rgb(self.ansi_bright_red),
            bright_green: to_rgb(self.ansi_bright_green),
            bright_yellow: to_rgb(self.ansi_bright_yellow),
            bright_blue: to_rgb(self.ansi_bright_blue),
            bright_magenta: to_rgb(self.ansi_bright_magenta),
            bright_cyan: to_rgb(self.ansi_bright_cyan),
            bright_white: to_rgb(self.ansi_bright_white),
            background: to_rgb(self.ansi_black),
            foreground: to_rgb(self.ansi_white),
        }
    }
}
