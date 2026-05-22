# MimicProxy 架构全景

## 1. 顶层结构

```
src/
├── main.rs             入口: CLI 解析 → 初始化 → 启动代理 → app::run()
├── lib.rs              模块声明
│
├── app/                TUI 主循环 (事件路由 + 渲染编排 + 后台监听)
├── features/           功能模块（每个独立 feature 一个子目录）
├── infrastructure/     基础设施 (日志、事件总线、配置、代理引擎、TLS)
├── models/             核心数据模型
├── presentation/       表示层 (事件系统、Leader 键、布局工具)
├── repository/         数据访问层 (仓储接口 + 内存实现)
├── services/           过渡层 (逐步废弃，优先走 features/)
├── shared/             跨功能共享 (主题、行输入、HTTP 工具、hex 查看器)
└── terminal/           终端仿真器 + PTY
```

---

## 2. 目录职责与实际偏差

| 目录 | 理论职责 | 实际情况 |
|------|----------|----------|
| `infrastructure/proxy/` | MITM 引擎 + TLS + 客户端 | 只有底层网络能力，无业务逻辑 — 职责纯粹 |
| `features/proxy/` | 代理业务逻辑 | 同时管启动/停止/拦截/历史记录/事件发布 — 上帝服务 |
| `services/` | 服务层 (过渡用) | 纯重导出，标记为废弃 |
| `presentation/` | 表示层 | 实际是 "辅助层"：事件循环线程、Leader 键、布局工具 |
| `app/` | 应用脊柱 | 真正的 "上帝协调器"：持有所有视图+服务 |
| `features/vim_editor/` | 编辑器 | 7000+ 行，30+ 字段 — 上帝对象 |
| `shared/infrastructure/` | 跨功能共享 | 主题 + 行输入，命名有误导性 (和 `infrastructure/` 同名) |

---

## 3. 模块依赖图

```
main.rs
  └─ app::run()
       ├─ EventBus (infrastructure/events/)
       ├─ LogStore (infrastructure/logging/)
       ├─ Logger   (infrastructure/logging/)
       ├─ ProxyService (features/proxy/) ───→ MitmProxyEngine (infrastructure/proxy/)
       │                                    ─→ ProxyClient (infrastructure/proxy/)
       │                                    ─→ HistoryRepository (repository/)  // 直接，绕过 Service
       ├─ TerminalService (features/terminal_view/) ─→ terminal/ (emulator + pty)
       └─ HistoryService (features/history/) ────────→ HistoryRepository (repository/)
```

**视图层级** (app.rs 持有 7+1 个视图):

```
TuiApp
├─ history_view    → HistoryView     (features/history/)
├─ details_view    → DetailsView     (features/details/)
├─ intercept_view  → InterceptView   (features/intercept/)
├─ replay_view     → ReplayView      (features/replay/)
├─ terminal_view   → TerminalView    (features/terminal_view/)
├─ logs_view       → LogsView        (features/logs/)
├─ help_view       → HelpView        (features/help/)
└─ clipboard_view  → ClipboardView   (features/clipboard/)
```

每个 View 都实现了 `shared/infrastructure/view.rs` 中的 `View` trait。

---

## 4. 初始化顺序 (main.rs)

```
第0阶段: CLI 解析 (clap)
第1阶段: 基础设施层
   1.1 日志系统: LogStore + AppLogger + tracing 桥接
   1.2 事件总线: EventBus (broadcast channel, 1000 容量)
   1.3 配置管理: ConfigManager
第2阶段: 数据访问层
   2.1 HistoryRepository (Memory, 1000 条)
   2.2 ConfigRepository (Memory)
第3阶段: 业务逻辑层
   3.1 ProxyService     ─── 依赖: Logger + EventBus + HistoryRepository
   3.2 TerminalService   ─── 依赖: Logger + EventBus
   3.3 HistoryService    ─── 依赖: Logger + EventBus + HistoryRepository
第4阶段: CLI 特殊命令 (export-ca, show-ca) → 可能提前退出
第5阶段: 表示层
   5.1 spawn proxy (后台任务)
   5.2 轮询 proxy 状态直到 Running (最多 2 秒)
   5.3 调用 app::run() → TuiApp::run()
```

**注意**: ProxyService 直接在构造函数中创建 CA + 缓存 + ProxyClient + InterceptQueue，不是在 `start()` 中。所以 `new()` 已经有副作用（生成 CA 证书）。

---

## 5. 通信架构 (四大通道)

```
┌──────────────────────────────────────────────────────────────┐
│                     TuiApp (主线程)                           │
│                                                              │
│  ┌──────────┐  ┌──────────────┐  ┌───────────────────────┐  │
│  │ 事件系统  │  │  Leader 引擎  │  │  7 个 View 实例       │  │
│  │ events.rs │  │  leader.rs   │  │  (各含 VimEditor)     │  │
│  └─────┬────┘  └──────┬───────┘  └───────────┬───────────┘  │
│        │              │                      │              │
└────────┼──────────────┼──────────────────────┼──────────────┘
         │              │                      │
   ① EventBus     ② Leader 组合          ③ mpsc + Arc
  (broadcast)     (App 内路由)           (拦截操作)
         │                                      │
         ▼                                      ▼
  ┌──────────────┐                     ┌──────────────────┐
  │ ProxyService │                     │ InterceptQueue   │
  │ (后台线程)    │                     │ (Arc 共享)       │
  └──────────────┘                     └──────────────────┘
         │
   ④ oneshot channel (阻塞请求直到用户操作)
```

### 通道说明

| 通道 | 机制 | 方向 | 用途 |
|------|------|------|------|
| ① EventBus | `broadcast` | proxy → UI | 请求被捕获/拦截/拦截状态变化 的通知 |
| ② mpsc | `mpsc` | UI → proxy | 用户操作拦截请求 (转发/丢弃/修改) |
| ③ Arc | 直接共享 | UI ↔ proxy | InterceptQueue 被直接注入到 InterceptView |
| ④ oneshot | `oneshot` | proxy → UI | 挂起被拦截请求，等用户操作后再恢复 |

**问题**: ③ 和 ④ 耦合过紧。③ 让 UI 直接操作 proxy 内部队列。④ 是等待用户操作的必要机制，但暴露了太多实现细节。

---

## 6. 数据流: HTTP 请求完整路径

```
浏览器                          MimicProxy
  │                                │
  │─── HTTP 请求 ─────────────────→│
  │                                │
  │                     MitmProxyEngine::wrap_service (接收 TCP)
  │                                │
  │                     handle_request (218 行核心函数)
  │                       ├── 解析请求行 + headers
  │                       ├── 构建 HistoryEntry + 保存到 repo
  │                       ├── 发布 ProxyEvent::RequestCaptured (EventBus)
  │                       ├── 检查 Intercept 是否启用
  │                       │    ├── 否 → ProxyClient 转发 → 返回响应
  │                       │    └── 是 → InterceptQueue.enqueue()
  │                       │            └── oneshot::Receiver.await (阻塞!)
  │                       │                等用户操作 ...
  │                       │                ├── Forward   → ProxyClient 转发 → 返回
  │                       │                ├── Drop      → 空响应
  │                       │                └── Modify    → 用修改后的请求转发
  │                       ├── 发布 HistoryEvent::EntryUpdated (更新响应)
  │                       └── 返回响应
  │                                │
  │◄──── HTTP 响应 ───────────────│
```

### 数据模型关系

```
HistoryEntry
├── id, seq_id, timestamp, title
├── method, url, host, path, query_string
├── http_version, status, content_type, content_length
├── request_headers: IndexMap, request_body: String
├── response_headers: IndexMap, response_body: String
├── intercepted: bool, dropped: bool
│
├── RequestInfo (models/proxy.rs)  ← handle_request 中构建
│   ├── method, url, host, port, path
│   ├── headers: IndexMap
│   └── body: Vec<u8>
│
└── ResponseInfo (models/proxy.rs) ← forward_request 中构建
    ├── status, status_text, http_version
    ├── headers: IndexMap
    └── body: Vec<u8>
```

RequestInfo/ResponseInfo 和 HistoryEntry 之间有字段重叠，但没有强制的一致性要求。

---

## 7. UI 架构

### 事件循环 (app.rs)

```
loop {
    1. 接收键盘事件 (from presentation/events.rs 双线程架构)
       ├── Reader 线程: crossterm::event::read() (阻塞)
       └── Dispatcher 线程: 100ms 超时 → send 给主循环
    
    2. 接收 EventBus 事件 (非阻塞 try_recv)
       ├── ProxyEvent → 刷新对应视图
       └── HistoryEvent → 刷新历史列表
    
    3. 处理终端操作 (Start/Stop/SendToPty)
    
    4. Leader 键定时器 (500ms 超时)
    
    5. 渲染: terminal.draw(|f| { self.draw(f) })
       └── draw(): TabBar → 当前 View → 对话框 → 剪贴板
}
```

### 渲染流程

```
TuiApp::draw()
├── 标签栏 (TabBar): 7 个 Tab, 当前高亮
├── 内容区: 当前 View::render(f, content_area)
│   ├── HistoryView: 列表 + 过滤弹窗
│   ├── DetailsView: 双面板 (请求/响应) + 十六进制切换
│   ├── InterceptView: 单面板 VimEditor + 操作按钮
│   ├── ReplayView: 双面板 (请求编辑 + 响应只读) + 发送按钮
│   ├── TerminalView: 终端仿真器渲染
│   ├── LogsView: 日志列表
│   └── HelpView: 帮助文本
├── 对话框 (confirm_dialog) → 覆盖渲染
└── 剪贴板面板 (clipboard_view) → 覆盖渲染
```

### 按键路由

```
TuiApp::handle_key_event()
├── 剪贴板面板激活 → 转发给 ClipboardView
├── 确认对话框激活 → 转发给 ConfirmDialog
├── Ctrl+Q → 显示退出确认
├── Ctrl+Tab → 切换视图
├── Space → Leader 引擎激活 (除非 should_suppress_leader)
├── 数字键 1-7 → 直接切换视图
└── 其他 → handle_view_input(current, event)
               └── current View::handle_input(event)
```

### View trait

```rust
pub trait View {
    fn render(&self, f: &mut Frame, area: Rect);          // 必须
    fn handle_input(&mut self, event: KeyEvent) -> AnyhowResult<()>;  // 必须
    fn name(&self) -> &str { "unnamed" }                  // 可选
    fn needs_focus(&self) -> bool { true }                 // 可选
    fn toggle_help(&mut self) {}                           // 可选
}
```

View 的实现各自在 handle_input 中处理自己的按键。通过 "pending 标志" 与 TuiApp 通信:

| 标志 | 视图 | 含义 |
|------|------|------|
| `pending_next_entry` | Details | 切换到下一条历史记录 |
| `pending_prev_entry` | Details | 切换到上一条历史记录 |
| `pending_replay` | History/Intercept | 将当前请求发到 Replay 视图 |
| `pending_clear` | History | 清空历史记录 |

---

## 8. 事件系统 (EventBus)

### 事件类型

```rust
pub enum AppEvent {
    Proxy(ProxyEvent),
    Terminal(TerminalEvent),
    History(HistoryEvent),
}

pub enum ProxyEvent {
    Started { addr: String },
    Stopped,
    RequestCaptured { id: String, method: String, url: String },
    RequestIntercepted { id: String },
    InterceptStateChanged { enabled: bool },
}

pub enum TerminalEvent {
    Started,
    Stopped,
    Output { data: Vec<u8> },
}

pub enum HistoryEvent {
    EntryAdded(HistoryEntry),
    EntryUpdated { id: String, entry: HistoryEntry },
    EntryRemoved(String),
    Cleared,
}
```

### 谁发布谁订阅

| 事件 | 发布者 | 订阅者 (UiEventHandler) |
|------|--------|------------------------|
| ProxyEvent::Started | ProxyService | — (无关) |
| ProxyEvent::Stopped | ProxyService | — (无关) |
| ProxyEvent::RequestCaptured | ProxyService | 刷新 HistoryView 缓存 |
| ProxyEvent::RequestIntercepted | ProxyService | 切换到 InterceptView |
| ProxyEvent::InterceptStateChanged | ProxyService | 更新 intercept_enabled_cache |
| HistoryEvent::EntryAdded | ProxyService (直接写 repo) | 刷新 HistoryView |
| HistoryEvent::EntryUpdated | ProxyService | 刷新 HistoryView |
| HistoryEvent::EntryRemoved | HistoryService | 刷新 HistoryView |
| HistoryEvent::Cleared | HistoryService | 刷新 HistoryView |
| TerminalEvent::Output | TerminalService | — (terminal_view 直接读取) |

**问题**: HistoryEvent 本该由 HistoryService 统一发布，但 ProxyService 绕过 HistoryService 直接写 HistoryRepository 并自行发布事件。

---

## 9. 视图与 VimEditor 的关系

| 视图 | VimEditor 实例 | 模式 | 用途 |
|------|---------------|------|------|
| History | 无 | — | 纯列表，无编辑器 |
| Details | `request_editor` + `response_editor` | 只读 | 展示 HTTP 请求/响应 |
| Intercept | `editor` | 可编辑 | 修改被拦截的请求 |
| Replay | `editor` | 请求: 可编辑, 响应: 只读 | 重放请求 |
| Terminal | 无 (alacritty 终端仿真器) | — | 虚拟终端 |

---

## 10. 架构数据

| 指标 | 值 |
|------|-----|
| 总 .rs 文件数 | 103 |
| 总代码行数 | ~21,000 |
| 最大模块 | vim_editor (~7,000 行, 26 文件) |
| 第二大模块 | proxy (~1,500 行, 6 文件) |
| 跨模块通信机制数 | 4 (EventBus + mpsc + oneshot + Arc 直接访问) |
| 视图数 | 7 (+ 剪贴板弹窗, + 对话框) |
| VimEditor 字段数 | 30+ |
| 代理服务字段数 | 13 |
| 依赖层数 (main→leaf) | 5 层 |
