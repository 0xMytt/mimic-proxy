//! 拦截队列管理
//!
//! 管理被拦截的HTTP请求队列

use anyhow::Result;
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use crate::shared::models::{HistoryEntry, RequestInfo};
use crate::shared::infrastructure::{Logger, LogContext};

/// 拦截队列项
#[derive(Debug, Clone)]
pub struct InterceptedRequest {
    /// 历史记录条目
    pub entry: HistoryEntry,
    /// 请求信息
    pub request_info: RequestInfo,
}

/// 拦截操作结果
#[derive(Debug, Clone)]
pub enum InterceptAction {
    /// 转发请求
    Forward(RequestInfo),
    /// 丢弃请求
    Drop,
    /// 修改后转发
    ModifyAndForward(RequestInfo),
}

/// 拦截队列管理器
pub struct InterceptQueue {
    logger: Arc<dyn Logger>,
    /// 队列中的请求
    queue: Arc<RwLock<Vec<InterceptedRequest>>>,
    /// 当前正在处理的请求
    current: Arc<RwLock<Option<InterceptedRequest>>>,
    /// 操作发送器（用于通知代理继续处理）
    action_sender: mpsc::Sender<(String, InterceptAction)>,
    /// 操作接收器（用于代理服务订阅）
    action_receiver: Arc<tokio::sync::Mutex<Option<mpsc::Receiver<(String, InterceptAction)>>>>,
}

impl InterceptQueue {
    /// 创建新的拦截队列
    pub fn new(logger: Arc<dyn Logger>) -> Self {
        let (action_sender, action_receiver) = mpsc::channel(100);
        Self {
            logger,
            queue: Arc::new(RwLock::new(Vec::new())),
            current: Arc::new(RwLock::new(None)),
            action_sender,
            action_receiver: Arc::new(tokio::sync::Mutex::new(Some(action_receiver))),
        }
    }

    /// 添加被拦截的请求到队列
    pub async fn enqueue(&self, entry: HistoryEntry, request_info: RequestInfo) -> Result<()> {
        let ctx = LogContext::new("intercept_queue");
        let request = InterceptedRequest {
            entry,
            request_info,
        };

        let mut queue = self.queue.write().await;
        queue.push(request);

        self.logger.info(&ctx, format_args!(
            "Request enqueued for interception, queue size: {}",
            queue.len()
        ));

        Ok(())
    }

    /// 获取队列中的下一个请求
    pub async fn get_next(&self) -> Option<InterceptedRequest> {
        let mut queue = self.queue.write().await;
        if let Some(request) = queue.pop() {
            // 设置为当前处理中的请求
            let mut current = self.current.write().await;
            *current = Some(request.clone());
            Some(request)
        } else {
            None
        }
    }

    /// 获取队列中 seq_id 最小的请求
    pub async fn get_next_by_seq_id(&self) -> Option<InterceptedRequest> {
        let mut queue = self.queue.write().await;
        if queue.is_empty() {
            return None;
        }
        
        // 找到 seq_id 最小的请求
        let min_index = queue.iter()
            .enumerate()
            .min_by_key(|(_, req)| req.entry.seq_id)
            .map(|(idx, _)| idx);
        
        if let Some(index) = min_index {
            let request = queue.remove(index);
            // 设置为当前处理中的请求
            let mut current = self.current.write().await;
            *current = Some(request.clone());
            Some(request)
        } else {
            None
        }
    }

    /// 获取当前正在处理的请求
    pub async fn get_current(&self) -> Option<InterceptedRequest> {
        self.current.read().await.clone()
    }

    /// 转发当前请求（从 current 获取数据）
    pub async fn forward(&self) -> Result<()> {
        if let Some(request) = self.get_current().await {
            self.forward_request(&request).await
        } else {
            Ok(())
        }
    }

    /// 转发指定的请求（视图层使用自己持有的 current_request 直接调用）
    pub async fn forward_request(&self, request: &InterceptedRequest) -> Result<()> {
        let _ = self.action_sender.send((
            request.entry.id.clone(),
            InterceptAction::Forward(request.request_info.clone()),
        )).await;

        let mut current = self.current.write().await;
        *current = None;
        Ok(())
    }

    /// 丢弃当前请求（从 current 获取数据）
    pub async fn drop_request(&self) -> Result<()> {
        if let Some(request) = self.get_current().await {
            self.drop_request_data(&request).await
        } else {
            Ok(())
        }
    }

    /// 丢弃指定的请求（视图层使用自己持有的 current_request 直接调用）
    pub async fn drop_request_data(&self, request: &InterceptedRequest) -> Result<()> {
        let _ = self.action_sender.send((
            request.entry.id.clone(),
            InterceptAction::Drop,
        )).await;

        let mut current = self.current.write().await;
        *current = None;
        Ok(())
    }

    /// 转发修改后的请求
    pub async fn forward_modified(&self, request: RequestInfo) -> Result<()> {
        let id = request.id.clone();
        let _ = self.action_sender.send((
            id,
            InterceptAction::ModifyAndForward(request),
        )).await;

        let mut current = self.current.write().await;
        *current = None;
        Ok(())
    }

    /// 订阅操作通知（用于代理服务）
    /// 注意：只能调用一次，因为 receiver 会被移出
    pub async fn subscribe_actions(&self) -> Option<mpsc::Receiver<(String, InterceptAction)>> {
        let mut receiver_guard = self.action_receiver.lock().await;
        receiver_guard.take()
    }

}

impl Clone for InterceptQueue {
    fn clone(&self) -> Self {
        Self {
            logger: self.logger.clone(),
            queue: self.queue.clone(),
            current: self.current.clone(),
            action_sender: self.action_sender.clone(),
            action_receiver: Arc::new(tokio::sync::Mutex::new(None)), // 克隆时不共享 receiver
        }
    }
}
