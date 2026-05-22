# 架构重构方案

## 1. 目标结构

```
src/
│
├── core/                      ← 新增：无任何框架依赖的纯数据层
│   ├── mod.rs
│   ├── message.rs             HttpMessage (唯一跨层数据类型)
│   ├── session.rs             Session (history list + 拦截队列)
│   ├── editor_model.rs        EditorBuffer (文本缓冲区 + 结构化感知)
│   ├── events.rs              所有事件枚举定义 (通信契约)
│   └── http.rs                HTTP 工具 (解析、规范化、解压缩)
│
├── proxy/                     ← 从 features/proxy + infrastructure/proxy 合并
│   ├── mod.rs
│   ├── service.rs             ProxyService trait + ProxyCommand
│   ├── handler.rs             221 行 handle_request 拆分为小函数
│   ├── engine.rs              MITM 引擎 (TCP accept + TLS)
│   ├── client.rs              HTTP 转发客户端
│   ├── tls.rs                 CA + 证书
│   └── intercept.rs           拦截队列 (纯数据，无通道引用)
│
├── app/
│   └── app.rs                 TUI 主循环 (视图路由 + 渲染编排)
│
├── ui/
│   ├── mod.rs
│   ├── app_state.rs           ViewAction + AppState (替代 pending 标志)
│   │
│   ├── theme/                  ← NEW: 样式定义独立模块
│   │   ├── mod.rs             THEME 全局实例 + Theme 结构体
│   │   ├── palette.rs         色板 (Monokai Pro 基础色)
│   │   └── styles.rs          语义样式 (popup_bg, vim_cursor, http_header...)
│   │
│   ├── components/            通用 UI 组件
│   │   ├── mod.rs
│   │   ├── popup.rs           弹窗渲染 (border, bg, 布局)
│   │   ├── tabbar.rs          标签栏
│   │   ├── statusbar.rs       状态栏
│   │   ├── hex_viewer.rs      十六进制查看器 (从 shared/ 移入)
│   │   └── leader.rs          Leader 键引擎 (从 presentation/ 移入)
│   │
│   ├── views/                 各视图
│   │   ├── mod.rs
│   │   ├── history.rs
│   │   ├── details.rs
│   │   ├── intercept.rs
│   │   ├── replay.rs
│   │   ├── terminal.rs
│   │   ├── logs.rs
│   │   └── help.rs
│   │
│   ├── editor/                重构后的 VimEditor
│   │   ├── mod.rs             Editor 结构体 + 对外接口
│   │   ├── buffer.rs          文本缓冲区 (Vec<String>)
│   │   ├── cursor.rs          光标状态
│   │   ├── mode.rs            模式枚举 + 状态机
│   │   ├── search.rs          搜索状态
│   │   ├── undo.rs            撤销/重做
│   │   ├── completion.rs      补全 (含 completion_data.rs 数据)
│   │   ├── command.rs         : 命令
│   │   └── syntax/            语法高亮 (保留现状)
│   │
│   ├── events.rs              键盘事件系统 (Reader + Dispatcher 双线程)
│   └── handlers.rs            EventBus 监听 → 视图刷新
│
├── infrastructure/
│   ├── mod.rs
│   ├── eventbus.rs            EventBus 实现 (broadcast channel 包装)
│   ├── logging/               日志系统 (详见下方系统设计)
│   └── config/                配置管理
│
├── repository/
│   ├── mod.rs
│   └── history.rs             HistoryRepository trait + Memory 实现
│
├── terminal/                  不变
│   ├── mod.rs
│   ├── emulator.rs
│   └── pty.rs
│
└── models/                    废弃 → 合并到 core/
```

---

## 2. 三个未被覆盖的模块

### 2.1 样式系统 (Theme)

**现状**：`THEME` 全局静态 + 500 行 struct 在 `shared/infrastructure/theme/`。命名矛盾（既 shared 又 infrastructure）。

**问题**：
- 样式是 UI 层概念，不应该在 `shared/` 或 `infrastructure/`
- 全局 `THEME` 被所有模块直接引用，改一个颜色需要重新编译全工程
- 没有环境区分（只支持 Monokai Pro，不支持暗色/亮色切换）

**目标结构**：

```
ui/theme/
├── mod.rs
│   pub static THEME: LazyLock<Theme> = LazyLock::new(|| Theme::monokai_pro());
│
│   pub struct Theme {
│       pub palette: Palette,          // 基础色板
│       pub popup: PopupStyles,        // 弹窗相关
│       pub editor: EditorStyles,      // 编辑器相关
│       pub tabs: TabStyles,           // 标签栏
│       pub http: HttpStyles,          // HTTP 语法高亮
│       pub status: StatusStyles,      // 状态栏
│       pub dialog: DialogStyles,      // 对话框
│       pub vim_cursor: CursorStyles,  // Vim 光标
│       pub list: ListStyles,          // 列表
│   }
│
├── palette.rs
│   pub struct Palette {
│       pub bg: Color,
│       pub surface0: Color, surface1: Color, surface2: Color, surface3: Color,
│       pub fg: Color, gray: Color,
│       pub red: Color, green: Color, yellow: Color, blue: Color,
│       pub magenta: Color, cyan: Color, orange: Color,
│   }
│
│   impl Palette {
│       pub const fn monokai_pro() -> Self { ... }
│       // 扩展方式：palette.light(), palette.dracula(), palette.one_dark()
│   }
│
└── styles.rs
    pub struct PopupStyles {
        pub bg: Color,
        pub border: Style,
        pub title: Style,
    }
    pub struct EditorStyles {
        pub cursor_normal: Color, cursor_insert: Color, cursor_select: Color,
        pub command_bg: Color,
        pub selection_bg: Color,
        pub line_number: Style,
    }
    // ...
```

**Theme 不再直接引用 ratatui `Style`**，只定义 `Color` + `Modifier` 组合，由 `ui/theme/styles.rs` 在构造时转成 `Style`。

### 2.2 事件总线系统 (EventBus)

**现状**：
- `infrastructure/events/mod.rs` 中同时定义了 EventBus 实现 *和* 所有事件类型
- 事件类型（`ProxyEvent`, `HistoryEvent`）散布在各功能模块的 `view.rs` 中
- Pub/Sub 模式没有明确的订阅者注册机制

**系统设计**：

```
事件类型定义（契约）:   core/events.rs
    ↓
事件总线实现（机制）:   infrastructure/eventbus.rs
    ↓
事件处理（订阅者）:    ui/handlers.rs
```

**`core/events.rs`** — 只定义类型，无实现：

```rust
// Proxy → UI 事件
pub enum ProxyEvent {
    Captured { id: String, method: String, url: String },
    Intercepted { id: String },
    Completed { id: String },
    InterceptStateChanged { enabled: bool },
    Stopped,
}

// Proxy → UI 的响应 (通过 ProxyCommand 的返回值，而非事件)
// pub enum ProxyResponse { ... }  ← 在 proxy/service.rs 中

// History → UI 事件
pub enum HistoryEvent {
    EntryAdded { id: String },
    EntryUpdated { id: String },
    EntryRemoved { id: String },
    Cleared,
}

// Terminal → UI 事件
pub enum TerminalEvent {
    Started,
    Stopped,
    Output { data: Vec<u8> },
}

// App 级事件 (组合)
pub enum AppEvent {
    Proxy(ProxyEvent),
    History(HistoryEvent),
    Terminal(TerminalEvent),
    Tick,
}
```

**`infrastructure/eventbus.rs`** — 纯实现，不知道事件类型具体含义：

```rust
pub struct EventBus {
    tx: broadcast::Sender<AppEvent>,
    capacity: usize,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self;
    pub fn publish(&self, event: AppEvent);     // 非阻塞
    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent>;
}
```

**`ui/handlers.rs`** — 事件订阅和视图刷新：

```rust
pub async fn handle_proxy_events(
    mut rx: broadcast::Receiver<AppEvent>,
    app_state: &mut AppState,
    proxy: &dyn ProxyService,
) {
    while let Ok(event) = rx.recv().await {
        match event {
            AppEvent::Proxy(ProxyEvent::Captured { id, .. }) => {
                app_state.mark_history_stale();     // 标记刷新，延迟加载
            }
            AppEvent::Proxy(ProxyEvent::Intercepted { id }) => {
                app_state.switch_to_intercept(id);  // 自动切换到拦截视图
            }
            _ => {}
        }
    }
}
```

### 2.3 日志系统 (Logs)

**现状**：`infrastructure/logging/` 四个文件 + `features/logs/view.rs`。功能完整但日志系统的架构边界模糊。

**系统设计**：

```
写入端（谁产生日志）          存储端（缓冲）         读取端（谁消费日志）

ProxyService ─┐
VimEditor    ─┤
App          ─┤──→ Logger trait ──→ LogStore (环形缓冲区) ──→ LogsView (UI)
Terminal     ─┤                         ↑
其他         ─┘                   独立 OS 线程
                                   (mpsc channel 接收)
```

**内部结构**：

```
infrastructure/logging/
├── mod.rs             — Logger trait + log_warn! 等宏
├── store.rs           — LogStore (环形缓冲区, 最大 1000 条)
├── layer.rs           — TuiLogLayer (tracing 桥接)
└── impl.rs            — AppLogger (Logger trait 实现, 含模块过滤)

ui/views/logs.rs       — LogsView (读取 LogStore, 渲染列表)
```

**关键设计点**：

| 方面 | 当前 | 目标 |
|------|------|------|
| 缓冲 | LogStore 在 OS 线程中 | 不变，但 LogStore 改为 `Arc<RwLock<VecDeque>>` 减少线程切换 |
| 过滤 | 无（全量显示） | 全局级别 + 模块前缀覆盖 (详见下方) |
| 上下文 | `LogContext("module")` 字符串 | 不变，已是 `features::proxy::handler` 格式 |
| 异步 | 无（同步 Logger trait） | 不变（日志不应当 async） |
| Tracing 桥接 | TuiLogLayer | 不变 |

---

## 日志按模块过滤 (启动参数控制)

### 问题

```
--debug 开启后:
  [DEBUG][features::vim_editor::state_machine] handle_key_event enter
  [DEBUG][infrastructure::proxy::engine] wrap_service: new connection
  [DEBUG][features::proxy::handler] handle_request enter
  全部混在一起，无法聚焦特定模块
```

### CLI 参数

```rust
struct Cli {
    /// 全局 Debug (当前行为，兼容)
    #[arg(long)]
    debug: bool,

    /// 按模块过滤 Debug (逗号分隔)
    /// 例如: --debug-module proxy 或 --debug-module proxy,vim_editor
    /// 支持前缀匹配: proxy 匹配 proxy::handler、proxy::engine 等
    #[arg(long, value_name = "MODULE")]
    debug_module: Vec<String>,

    #[arg(long, num_args = 0..=1, default_missing_value = "mimic.log")]
    log_path: Option<String>,
}
```

**规则**：
- `--debug` 单独 → 全局 Debug (当前行为)
- `--debug-module proxy` 单独 → 全局 Info，只有 proxy 开 Debug
- `--debug --debug-module proxy` → 全局 Debug，但只显示 proxy 模块的
- 多个 `--debug-module` 可叠加
- 前缀匹配：`proxy` 匹配 `features::proxy::handler`、`features::proxy::engine` 等

### Logger 扩展

```rust
// infrastructure/logging/logger.rs
pub trait Logger: Send + Sync {
    // 其他方法不变 ...
    fn is_enabled(&self, level: LogLevel, ctx: &LogContext) -> bool;  // ← 增加 ctx
}

// infrastructure/logging/impl.rs
pub struct AppLogger {
    store: Arc<LogStore>,
    global_level: LogLevel,
    /// (module_prefix, level) — 模块级级别覆盖
    module_filters: Vec<(String, LogLevel)>,
}

impl AppLogger {
    fn effective_level(&self, ctx: &LogContext) -> LogLevel {
        for (prefix, level) in &self.module_filters {
            if ctx.module.starts_with(prefix) {
                return *level;
            }
        }
        self.global_level
    }
}

impl Logger for AppLogger {
    fn debug(&self, ctx: &LogContext, message: fmt::Arguments<'_>) {
        if self.is_enabled(LogLevel::Debug, ctx) {
            self.store.add(LogLevel::Debug, ctx.clone(), format!("{}", message));
        }
    }

    fn is_enabled(&self, level: LogLevel, ctx: &LogContext) -> bool {
        level as u8 >= self.effective_level(ctx) as u8
    }
}
```

`is_enabled` 当前只在 `AppLogger` 内部自用，无外部调用者 — 改签名安全。

### main.rs 使用

```rust
let cli = Cli::parse();

let module_filters: Vec<(String, LogLevel)> = cli.debug_module.iter()
    .flat_map(|s| s.split(','))
    .map(|m| (m.trim().to_string(), LogLevel::Debug))
    .collect();

let global_level = if cli.debug {
    LogLevel::Debug
} else if !module_filters.is_empty() {
    LogLevel::Info  // 全局 Info，模块级 Debug 通过 filters 覆盖
} else {
    LogLevel::Info
};

let app_logger = Arc::new(AppLogger::new(
    log_store.clone(), global_level, module_filters,
));
```

### LogsView 显示优化

```rust
// 改前: [DEBUG] message
// 改后: [DEBUG][proxy::handler] message
Line::from(vec![
    Span::styled(format!("{:?}", entry.level), level_style),
    Span::raw(" "),
    Span::styled(format!("[{}]", entry.context.module), THEME.gray),  // ← 新增
    Span::raw(" "),
    Span::raw(&entry.message),
])
```

### 使用示例

```bash
# 只看 proxy 的调试日志
cargo run -- --debug-module proxy

# 同时看 proxy 和 vim_editor
cargo run -- --debug-module proxy,vim_editor

# 全局 Debug 但只看 proxy（其他模块 Debug 自动过滤）
cargo run -- --debug --debug-module proxy

# 传统行为
cargo run -- --debug
```

---

## 3. `http_utils` 和 `hex_viewer` 的归属

### http_utils

**当前**：`shared/http_utils.rs`（229 行）

**功能**：header 排序、gzip/deflate/brotli/zstd 解压、HTTP 格式解析

**使用者**：
- `features/proxy/service.rs` — 转发时解析/重建 HTTP
- `features/details/view.rs` — 展示 HTTP 报文
- `features/vim_editor/renderer.rs` — 渲染时构建 HTTP 消息
- `features/vim_editor/command.rs` — `:curl` 命令

**判断**：这是核心 HTTP 处理能力，不依赖 UI 也不依赖 Proxy。正确归属是 **`core/http.rs`**。

```diff
- shared/http_utils.rs
+ core/http.rs
```

### hex_viewer

**当前**：`shared/hex_viewer.rs`（108 行）

**功能**：字节数组 → 十六进制 + ASCII 对照格式，带行号

**使用者**：
- `features/details/view.rs` — 十六进制模式显示

**判断**：这是 UI 展示工具，不是核心数据能力。正确归属是 **`ui/components/hex_viewer.rs`**。

```diff
- shared/hex_viewer.rs
+ ui/components/hex_viewer.rs
```

### 剩下的 shared/

`shared/infrastructure/` 中的内容：

| 文件 | 去向 |
|------|------|
| `theme/` | → `ui/theme/` |
| `view.rs` (View trait) | → `ui/mod.rs` (或 `ui/app_state.rs`) |
| `line_input.rs` | → `ui/components/` 或 `ui/editor/` (编辑器的组件) |
| `models/` (重导出) | → 废弃 |
| `repository/` (重导出) | → 废弃 |

重构后 **`shared/` 目录消失**。

---

## 4. 三种依赖关系

```
core/    ← 零依赖，纯 Rust 标准库 + serde
                ↓
proxy/   ← 依赖 core/ + infrastructure/eventbus + repository/
                ↓
terminal ← 依赖 core/ (仅事件类型)
                ↓
ui/      ← 依赖 core/ + proxy/ + infrastructure/logging + terminal/
                ↓
app/     ← 只做连接：初始化各模块，运行主循环
```

**注意**：`ui/` 依赖 `proxy/`（通过 `ProxyService` trait），不依赖 `proxy/` 的具体实现。运行时靠依赖注入。

---

## 5. 全局常量的处理

| 当前 | 问题 | 目标 |
|------|------|------|
| `THEME` in `shared/infrastructure/theme` | 位置错误 | → `ui/theme/` |
| `global_clipboard()` in vim_editor/mod.rs | 编辑器持有一个全局剪贴板 | → `ui/editor/clipboard.rs` |
| `HttpSyntax::new()` 每次都 re-parse | 性能差 | → 增量更新（已有，但入口不统一） |

---

## 6. 退出机制 (Graceful Shutdown)

### 现状

```
Ctrl+Q → ConfirmDialog → Yes → running = false
                                  ↓
                              主循环退出
                                  ↓
                          shutdown_flag = true (后台任务轮询)
                          events.shutdown() (键盘线程)
                          terminal.cleanup() (raw mode 恢复)
                                  ↓
                          main() 返回, 所有 Arc drop
```

问题：proxy 不关、后台任务靠轮询、无资源排空、无强制退出。

### 目标：分级退出

```
阶段 0: 触发
  Ctrl+Q → ConfirmDialog (询问用户)
  Ctrl+Q+Ctrl+Q → 强制退出 (跳过排空)

阶段 1: 准备退出 (通知各模块)
  → AppEvent::ShuttingDown (广播给所有模块)
  → 各模块进入"不再接受新工作"状态
    - Proxy: 停止 accept 新连接
    - VimEditor: 提示保存 (如果有 modified)
    - Terminal: flush PTY 缓冲区

阶段 2: 排空 (等待进行中的工作完成)
  → proxy_service.drain(timeout) — 等待 in-flight 请求完成
  → editor.check_unsaved() — 如果有未保存，弹保存确认
  → 超时后强制进入阶段 3

阶段 3: 停止
  → proxy_service.stop() (Abort task handle + 发布 Stopped)
  → terminal_service.stop() (Kill PTY 进程)
  → events.shutdown() (键盘线程)
  → terminal.cleanup() (恢复终端)
```

### 核心数据结构

```rust
// core/events.rs — 新增 ShuttingDown 事件
pub enum AppEvent {
    Proxy(ProxyEvent),
    History(HistoryEvent),
    Terminal(TerminalEvent),
    Tick,
    ShuttingDown,  // ← 新增: 广播给所有模块准备退出
}
```

```rust
// proxy/service.rs — 增加 drain
pub trait ProxyService: Send + Sync {
    async fn command(&self, cmd: ProxyCommand) -> Result<ProxyResponse>;
    // ↑ 所有操作统一入口 (含 start/stop)

    // drain 是同步等待，不是取消
    // timeout: 最多等多久
    async fn drain(&self, timeout: Duration) -> Result<()>;
}
```

```rust
// ui/app_state.rs — 退出状态机
pub enum ShutdownPhase {
    None,                     // 正常运行
    ConfirmDialog,            // 等待用户确认
    Draining { started_at: Instant },  // 排空中
    ForceExit,                // 用户要求强制退出
}
```

### 详细流程

```
用户按 Ctrl+Q
  │
  ├── ShutdownPhase = ConfirmDialog
  │      ↓
  │  渲染 ConfirmDialog (Yes/No)
  │      ↓
  │  用户选 Yes
  │      │
  │      ├── Phase = Draining
  │      │   publish(AppEvent::ShuttingDown)
  │      │   ↓
  │      │  【后台任务收到后】
  │      │   Proxy: 停止 accept, 标记 no_new_requests
  │      │   Terminal: flush 输出
  │      │   ↓
  │      │  【主循环】
  │      │   proxy.drain(5s).await  — 等正在处理的请求完成
  │      │   terminal.stop().await  — kill PTY
  │      │   ↓
  │      │  ┌── 5s 超时? ──→ ForceExit
  │      │  └── 正常完成 ──→ Phase = None → 退出主循环
  │      │
  │      └── 用户选 No → Phase = None (继续运行)
  │
  └── Ctrl+Q 在 ConfirmDialog 中按第二次 → ForceExit (跳过排空)
```

### 后台任务改造

**当前**：后台任务靠轮询 `shutdown_flag`。

```rust
// 当前 (app.rs)
let shutdown_flag = self.shutdown_flag.clone();
tokio::spawn(async move {
    loop {
        if shutdown_flag.load(Ordering::Relaxed) { break; }
        // ... work ...
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
});
```

**目标**：后台任务监听 `ShuttingDown` 事件 + CancellationToken。

```rust
// 目标
let mut rx = event_bus.subscribe();
let cancel = CancellationToken::new();
let cancel_clone = cancel.clone();

tokio::spawn(async move {
    loop {
        tokio::select! {
            _ = cancel_clone.cancelled() => {
                // 收到取消信号，准备退出
                // 可以在这里做清理（flush、close 等）
                break;
            }
            Ok(AppEvent::ShuttingDown) = rx.recv() => {
                // 收到准备退出通知，停止接受新工作
                cancel_clone.cancel();
                break;
            }
            // ... 正常 work ...
        }
    }
});

// 主循环退出时:
cancel.cancel();
```

如果没有 `CancellationToken`（需要 tokio 的 `tokio-util`），可以用 `oneshot::channel` 替代：

```rust
let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();

tokio::spawn(async move {
    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,  // 收到信号退出
            // ... work ...
        }
    }
});

// 主循环退出时:
let _ = shutdown_tx.send(());
```

### 文件影响

| 文件 | 改动 |
|------|------|
| `core/events.rs` | 新增 `AppEvent::ShuttingDown` |
| `app/app.rs` | 退出状态机：ConfirmDialog → Draining → ForceExit |
| `app/app.rs` | 主循环退出前调 `proxy.drain()` + `terminal.stop()` |
| `proxy/service.rs` | 新增 `drain(timeout)` 方法 |
| `proxy/service.rs` | `stop()` 改为走 `ProxyCommand::Stop` 统一入口 |
| `proxy/engine.rs` | 监听 ShuttingDown → 停止 accept |
| 后台任务 | oneshot/cancellation 信号替代轮询 |

---

## 7. 更新后的迁移步骤

| 阶段 | 内容 | 文件影响 | 风险 |
|------|------|----------|------|
| **P0** | `core/` 创建：`message.rs`, `events.rs`, `http.rs` | 新建，不影响既有代码 | 低 |
| **P1** | `ui/theme/` 创建：从 `shared/infrastructure/theme/` 搬入 | 引用替换 | 低 |
| **P2** | VimEditor: `old_state` 元组 → `EditorSnapshot` struct | `mod.rs`, `undo.rs` | 低 |
| **P3** | VimEditor: pending 状态 → `ModeState` 枚举 | `state_machine.rs` | 中 |
| **P4** | View 返回值代替 pending 标志 | `app.rs` + 所有 view | 中 |
| **P5** | Proxy 接口契约化：`ProxyCommand` → 去掉 InterceptQueue 注入 | `app.rs`, `intercept/` | 中 |
| **P6** | `shared/` 解散：`hex_viewer` → `ui/components/`, `view.rs` → `ui/` | 引用的文件 | 低 |
| **P7** | 目录重组：`features/` → `ui/`, `infrastructure/proxy` → `proxy/` | 全工程 | 低 |
| **P8** | VimEditor 子对象拆分 | `mod.rs` → 10+ 文件 | 高 |

**调整后分批**：

```
第一批 (安全, 可见收益):
  P0 + P1 + P2 + P6   → 数据核心 + 主题分离 + 编辑器清理
  约 2 天

第二批 (行为改动):
  P3 + P4 + P5        → pending 标志消失 + Proxy 接口契约化
  约 2-3 天

第三批 (整理):
  P7 + P8             → 目录重组 + 子对象拆分
  约 2 天
```
