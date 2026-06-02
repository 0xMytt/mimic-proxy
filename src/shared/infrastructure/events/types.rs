//! 跨模块事件类型定义（通信契约）

/// 应用级事件
#[derive(Debug, Clone)]
pub enum AppEvent {
    Proxy(ProxyEvent),
    Terminal(TerminalEvent),
    History(HistoryEvent),
    Help(HelpEvent),
}

/// 帮助弹窗事件
#[derive(Debug, Clone)]
pub enum HelpEvent {
    DismissPopup,
}

/// 代理事件
#[derive(Debug, Clone)]
pub enum ProxyEvent {
    Started { addr: String },
    Stopped,
    RequestCaptured { id: String, method: String, url: String },
    RequestIntercepted { id: String },
    InterceptStateChanged { enabled: bool },
}

/// 终端事件
#[derive(Debug, Clone)]
pub enum TerminalEvent {
    Started { shell: String },
    Stopped,
}

/// 历史记录事件
#[derive(Debug, Clone)]
pub enum HistoryEvent {
    EntryAdded { id: String },
    EntryUpdated { id: String },
    EntryRemoved { id: String },
    Cleared,
}
