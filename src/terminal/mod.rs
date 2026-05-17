pub mod emulator;
pub mod pty;

pub use emulator::*;

/// 终端 ANSI 配色方案
#[derive(Clone, Debug)]
pub struct AnsiColorConfig {
    /// 标准色 (0-7)
    pub black: (u8, u8, u8),
    pub red: (u8, u8, u8),
    pub green: (u8, u8, u8),
    pub yellow: (u8, u8, u8),
    pub blue: (u8, u8, u8),
    pub magenta: (u8, u8, u8),
    pub cyan: (u8, u8, u8),
    pub white: (u8, u8, u8),
    /// 亮色 (8-15)
    pub bright_black: (u8, u8, u8),
    pub bright_red: (u8, u8, u8),
    pub bright_green: (u8, u8, u8),
    pub bright_yellow: (u8, u8, u8),
    pub bright_blue: (u8, u8, u8),
    pub bright_magenta: (u8, u8, u8),
    pub bright_cyan: (u8, u8, u8),
    pub bright_white: (u8, u8, u8),
    /// 默认背景色 (对应 NamedColor::Background)
    pub background: (u8, u8, u8),
    /// 默认前景色 (对应 NamedColor::Foreground)
    pub foreground: (u8, u8, u8),
}

impl Default for AnsiColorConfig {
    fn default() -> Self {
        Self {
            black: (0, 0, 0),
            red: (194, 54, 33),
            green: (37, 188, 36),
            yellow: (173, 173, 39),
            blue: (73, 46, 225),
            magenta: (211, 56, 211),
            cyan: (51, 187, 200),
            white: (203, 204, 205),
            bright_black: (128, 128, 128),
            bright_red: (255, 0, 0),
            bright_green: (0, 255, 0),
            bright_yellow: (255, 255, 0),
            bright_blue: (0, 0, 255),
            bright_magenta: (255, 0, 255),
            bright_cyan: (0, 255, 255),
            bright_white: (255, 255, 255),
            background: (0, 0, 0),
            foreground: (203, 204, 205),
        }
    }
}

impl AnsiColorConfig {
    pub fn get(&self, index: usize) -> (u8, u8, u8) {
        match index {
            0 => self.black,
            1 => self.red,
            2 => self.green,
            3 => self.yellow,
            4 => self.blue,
            5 => self.magenta,
            6 => self.cyan,
            7 => self.white,
            8 => self.bright_black,
            9 => self.bright_red,
            10 => self.bright_green,
            11 => self.bright_yellow,
            12 => self.bright_blue,
            13 => self.bright_magenta,
            14 => self.bright_cyan,
            15 => self.bright_white,
            _ => self.white,
        }
    }
}
