//! 应用模块
//!
//! TUI 主循环 + 按键路由 + 渲染编排 + 后台事件监听

pub mod app;
pub mod event;
pub mod render;
pub mod handlers;
pub mod input_reader;
pub mod leader;

pub use app::run;
