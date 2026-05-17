//! 全局剪切板管理器
//!
//! 跨 VimEditor 实例共享，保留 30 条 yank 历史 + 30 条系统剪贴板历史

use std::sync::{Mutex, OnceLock};

const MAX_HISTORY: usize = 30;

/// 全局剪切板管理器
pub struct GlobalClipboardManager {
    /// 当前激活的剪切板内容（上栏展示，p/P 粘贴此内容）
    pub active: String,
    /// Yank 历史（最新在前，最多 30 条）
    pub history: Vec<String>,
    /// 系统剪贴板历史（最新在前，最多 30 条）
    pub system_history: Vec<String>,
}

impl GlobalClipboardManager {
    fn new() -> Self {
        Self {
            active: String::new(),
            history: Vec::with_capacity(MAX_HISTORY),
            system_history: Vec::with_capacity(MAX_HISTORY),
        }
    }

    /// 添加一条 yank 记录到历史，并设为激活
    pub fn push(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        if self.history.first().map_or(false, |h| h == &text) {
            self.active = text;
            return;
        }
        self.active = text.clone();
        self.history.insert(0, text);
        if self.history.len() > MAX_HISTORY {
            self.history.truncate(MAX_HISTORY);
        }
    }

    /// 设置激活内容（从历史或系统剪贴板选取）
    pub fn set_active(&mut self, text: String) {
        self.active = text;
    }

    /// 添加一条系统剪贴板记录
    pub fn push_system(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        if self.system_history.first().map_or(false, |h| h == &text) {
            return;
        }
        self.system_history.insert(0, text);
        if self.system_history.len() > MAX_HISTORY {
            self.system_history.truncate(MAX_HISTORY);
        }
    }
}

/// 获取全局剪切板管理器单例
pub(crate) fn global_clipboard_manager() -> &'static Mutex<GlobalClipboardManager> {
    static M: OnceLock<Mutex<GlobalClipboardManager>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(GlobalClipboardManager::new()))
}
