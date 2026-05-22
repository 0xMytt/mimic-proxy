//! 共享仓储模块
//!
//! 提供数据持久化和访问的抽象接口

pub mod history;
pub mod config;

pub use history::*;
pub use config::*;
