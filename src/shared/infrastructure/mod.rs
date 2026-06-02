//! 基础设施模块
//!
//! 包含跨功能共享的基础设施：日志、事件、配置、代理、主题等

pub mod theme;
pub mod view;
pub mod line_input;
pub mod logging;
pub mod events;
pub mod config;
pub mod proxy_engine;

pub use view::{View, PanelFocus};
pub use logging::{Logger, LogContext};
pub use events::{AppEvent, EventBus, HelpEvent};
