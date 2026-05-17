/// Vim 模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VimMode {
    Normal,
    Insert,
    Select,
    Command,
}

impl VimMode {
    /// 获取当前模式指示器字符串
    pub fn indicator(&self) -> &'static str {
        match self {
            VimMode::Normal => "NORMAL",
            VimMode::Insert => "INSERT",
            VimMode::Select => "SELECT",
            VimMode::Command => "COMMAND",
        }
    }
}
