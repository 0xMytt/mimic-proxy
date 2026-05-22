# 架构债务记录

## 1. VimEditor — 上帝编辑对象

### 字段膨胀

`VimEditor` 目前 30+ 字段，承担了过多职责：

| 类别 | 字段 | 问题 |
|------|------|------|
| 核心状态 | `content`, `cursor_row`, `cursor_col`, `mode` | 正常，但和 `scroll_*`、`visual_start` 混在一起 |
| 搜索 | `search_matches`, `current_match_index` | 可拆为 `SearchState` |
| 滚动 | `scroll_row`, `scroll_col`, `viewport_*` | 可拆为 `ScrollState` |
| 语法 | `http_syntax` | 可拆为 `SyntaxState` |
| 历史/撤销 | `history`, `current_revision`, `old_state` | 正常，但 `old_state` 是元组炸弹 |
| 各种 pending | `pending_goto`, `helix_select_prefix`, `text_object_prefix`, `find_char_state`, `jump_label_mode`, `leader_state`, `pending_keys` | 可合并为 `PendingState` 枚举 |
| 杂项 | `registers`, `modified`, `action_feedback`, `read_only`, `last_edit_position`, `completion`, `clipboard_ring` | 缺乏内聚分组 |

### `old_state` 元组炸弹

```rust
old_state: Option<(
    Vec<String>,           // content
    usize,                 // cursor_row
    usize,                 // cursor_col
    Option<(usize, usize)>,// visual_start
    Vec<(usize,usize,usize)>, // search_matches
    Option<usize>,         // current_match_index
)>,
```

加一个字段要改 6 处。应该用 `Snapshot` 结构体代替，或直接复用 `Revision`。

### pending 状态泛滥

6 个独立字段管理互斥的等待状态，没有统一的生命周期管理：

```rust
pending_goto: bool,
helix_select_prefix: bool,
text_object_prefix: Option<char>,
find_char_state: Option<FindCharState>,
jump_label_mode: JumpLabelMode,
leader_state: LeaderState,
```

应该合并为：

```rust
enum PendingState {
    None,
    Goto,
    HelixSelect { prefix: char },
    FindChar(FindCharState),
    JumpLabel(JumpLabelMode),
    Leader(LeaderState),
}
```

### Space 逻辑双份

`app.rs` 和 `state_machine.rs` 都拦截 Space 键，靠 `should_suppress_leader` 协调。两边的条件不一致导致 Insert 模式下 Space 被 Leader 吞掉（已修，但架构问题仍在）。

### 补全硬塞

Completion 字段和方法散落在 `mod.rs`（字段）、`state_machine.rs`（按键处理）、`renderer.rs`（渲染），应该抽取为独立的 `CompletionEngine`。

### 渲染器紧耦合

`EditorRenderer` 直接接收整个 `&VimEditor` 来渲染，无法独立测试。应定义 `RenderContext` 传递必要数据。

---

## 2. Proxy — 上帝服务 + 通信混乱

### `ProxyServiceImpl` 职责过载

844 行的结构体承担 6 个独立职责，没有拆分：

| 职责 | 说明 |
|------|------|
| 生命周期管理 | start/stop/is_running |
| HTTP 请求处理 | handle_request 218 行 |
| 历史记录 | 绕过 HistoryService 直接写 HistoryRepository |
| 拦截编排 | oneshot 等待器管理 |
| 事件发布 | 直接调用 event_bus.publish |
| CA 证书管理 | get_ca_cert/export_ca_cert |

应拆分为 `ProxyLifecycle`、`RequestHandler`、`HistoryCoordinator`、`InterceptionService`。

### 通信架构混乱

四条通道混用，没有统一抽象：

```
# 通道 1: EventBus (broadcast) — 单向通知
ProxyServiceImpl → EventBus → TuiApp

# 通道 2: mpsc — 用户操作回传
InterceptQueue → mpsc → ProxyService 后台任务

# 通道 3: oneshot — 请求阻塞
handle_request → oneshot::Sender → 用户操作后 resume

# 通道 4: Arc 直接访问 (有问题!)
app.rs → proxy_service.get_intercept_queue()
       → InterceptQueue → InterceptView (直接注入，绕过所有接口)
```

**直接注入问题**：UI 层获取 `InterceptQueue` 后注入到 `InterceptView`，视图直接调用 `queue.forward_request()` 和 `queue.drop_request_data()`，完全绕过 `ProxyService` 接口。拦截操作的唯一路径应该走 `ProxyService.forward_request()` 和 `ProxyService.drop_request()`。

### 函数过长

| 函数 | 行数 | 问题 |
|------|------|------|
| `handle_request` | 218 | 同时处理拦截/非拦截两条路径，参数 8 个 |
| `MitmProxyEngine::wrap_service` | ~160 | 一个闭包处理 CONNECT+TLS+HTTP/1.1+HTTP/2，7 层嵌套 |
| `ProxyServiceImpl::start` | ~146 | 8 个独立 `.clone()` 喂给后台闭包 |

### 重复代码

- **Header 处理**：`handle_request` 和 `update_history_with_response` 都以完全相同的模式提取 header、移除伪头、规范化
- **连接池**：HTTP/1 和 HTTP/2 各有一套几乎相同的 `HashMap` + `take`/`put`/`get`/`insert` 方法
- **InterceptQueue 方法**：`forward()` / `drop_request()` 和 `forward_request()` / `drop_request_data()` 做同一件事

### 违反层架构

```
ProxyServiceImpl ──→ HistoryRepository (直接)
                    ↑
                    应该走 → HistoryService → HistoryRepository
```

UI 中的 `intercept_enabled_cache` 是 Proxy 状态的副本，应只由 `ProxyService.is_intercept_enabled()` 驱动。

### 优雅关闭缺失

- `stop()` 只是 `handle.abort()`，活跃连接被直接切断
- engine 的 `accept` 循环没有关闭信号
- 没有连接排空、没有正在处理的请求完成等待

### 锁定问题

- `InterceptQueue` 嵌套获取 `queue` 锁再获取 `current` 锁
- mpsc 发送可能在通道满时阻塞，在持有锁的情况下
- app.rs 大量使用 `try_read`/`try_write`，竞争时静默降级可能导致视图不同步

---

## 3. 建议重构优先级

| 优先级 | 范围 | 改动 | 风险 |
|--------|------|------|------|
| P0 | VimEditor | `old_state` → `Snapshot` 结构体 | 低（局部替换） |
| P0 | VimEditor | pending 状态 → `PendingState` 枚举 | 中（影响 state_machine 流程） |
| P1 | Proxy | `handle_request` 拆成小函数 | 中（218 行无测试保护） |
| P1 | Proxy | 拦截路径走 `ProxyService` 接口 | 高（涉及 UI 和 Proxy 的交互方式） |
| P2 | VimEditor | Completion 抽取独立引擎 | 低 |
| P2 | Proxy | 连接池去重 | 低 |
| P3 | Proxy | EventBus + mpsc + oneshot 统一抽象 | 高 |
| P3 | VimEditor | `RenderContext` 替代 `&VimEditor` | 中 |
| P3 | Proxy | 优雅关闭 | 中 |
