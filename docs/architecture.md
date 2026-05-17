# MimicProxy 架构设计

## 1. 架构概览

```
┌─────────────────────────────────────────────────────────────┐
│                        main.rs                              │
│  解析 CLI → 初始化基础设施 → 启动服务 → 调用 app::run()      │
└──────────────────┬──────────────────────────────────────────┘
                   │
┌──────────────────▼──────────────────────────────────────────┐
│                        app/                                 │
│  应用脊柱：TUI 主循环 + 按键路由 + 渲染编排 + 后台事件监听   │
│  src/app/                                                   │
│    app.rs       ← struct App（持有所有 feature 的视图+服务） │
│    event.rs     ← 按键分发到当前 feature view               │
│    render.rs    ← 布局编排，委托各 feature render()          │
│    handlers.rs  ← 后台监听 EventBus，触发视图刷新            │
└──┬──────────┬──────────┬──────────┬──────────┬──────────────┘
   │          │          │          │          │
   ▼          ▼          ▼          ▼          ▼
┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐ ┌──────────────────┐
│history│ │details│ │intercept│ │replay│ │   其他 feature   │
│      │ │      │ │        │ │      │ │ terminal_view/   │
│ view │ │ view │ │ view   │ │ view │ │ logs/            │
│ srv  │ │      │ │ +action│ │ +re- │ │ help/            │
│ repo │ │      │ │ handler│ │ play │ │                  │
└──┬───┘ └──┬───┘ └───┬────┘ └──┬───┘ └────────┬─────────┘
   │        │         │         │              │
   │        ▼         │         │              │
   │   ┌─────────┐    │         │              │
   │   │vim_editor│◄──┘─────────┘              │
   │   │ (共享)   │                            │
   │   └─────────┘                            │
   │        │                                 │
   │        ▼                                 │
   │   ┌──────────────────┐                   │
   │   │   shared/         │                   │
   │   │  models/          │                   │
   │   │  infrastructure/  │                   │
   │   │   ├ logging       │                   │
   │   │   ├ events        │                   │
   │   │   ├ config        │                   │
   │   │   ├ theme         │ ← THEME 下沉至此  │
   │   │   └ proxy_engine  │                   │
   │   │  repository/      │                   │
   │   │  http_utils/      │                   │
   │   └──────────────────┘                   │
   │        ▲                                 │
   │        │                                 │
   │   ┌────┴────┐                            │
   │   │ terminal │（PTY + 仿真器，独立模块）  │
   │   └─────────┘                            │
   └──────────────────────────────────────────┘
```

## 2. 目录结构（目标）

```
src/
  main.rs                    ← 程序入口
  lib.rs                     ← 公开 crate 接口

  app/                       ← TUI 编排层（应用脊柱）
    mod.rs                   ← pub async fn run(...)
    app.rs                   ← struct App，持有所有视图+服务
    event.rs                 ← 按键事件路由
    render.rs                ← 布局编排与渲染委托
    handlers.rs              ← 后台 EventBus 监听器

  shared/                    ← 跨功能共享基础
    models/
      mod.rs
      history.rs             ← HistoryEntry, HistoryFilter
      proxy.rs               ← ProxyStatus, RequestInfo, ResponseInfo, HttpExchange
    infrastructure/
      mod.rs
      logging/               ← Logger trait, LogStore, AppLogger, TuiLogLayer
      events/                ← EventBus, AppEvent
      config/                ← ConfigManager
      theme/                 ← THEME（所有颜色样式集中定义）
      proxy_engine/          ← MITM 代理底层实现（TLS 证书、连接转发）
    repository/
      mod.rs
      history.rs             ← HistoryRepository trait
      config.rs              ← ConfigRepository trait
    http_utils.rs            ← HTTP 工具函数（URL 构建、body 格式化等）

  terminal/                  ← 终端模拟核心（独立模块）
    mod.rs
    pty.rs                   ← portable-pty 封装
    emulator.rs              ← Alacritty 终端仿真器封装

  features/
    vim_editor/              ← 共享编辑器（被 details/intercept/replay 使用）
      mod.rs
      editor.rs              ← VimEditor 核心
      mode.rs                ← VimMode
      renderer.rs            ← EditorRenderer（ratatui 渲染，替代当前的 editor_renderer.rs）
      syntax/
        mod.rs               ← syntax_highlight 入口
        http.rs              ← HTTP 语法高亮
        json.rs / xml.rs / form.rs / plain.rs
      changes/
        mod.rs
        charset.rs
        changeset.rs
        range.rs
        textobject.rs
      motions.rs
      state_machine.rs
      command.rs
      status_bar.rs
      word_utils.rs
      jump_label.rs
      html_tag_utils.rs

    proxy/                   ← 代理服务
      mod.rs
      service.rs             ← ProxyService trait + ProxyServiceImpl
      intercept_queue.rs     ← InterceptQueue（拦截队列管理）
      client.rs              ← HTTP 客户端（转发请求）

    history/                 ← 历史记录
      mod.rs
      view.rs                ← HistoryView（列表显示 + 筛选弹窗）
      service.rs             ← HistoryService trait + HistoryServiceImpl

    details/                 ← HTTP 详情
      mod.rs
      view.rs                ← DetailsView（请求/响应查看）

    intercept/               ← 请求拦截
      mod.rs
      view.rs                ← InterceptView（拦截编辑界面）
      action.rs              ← 拦截操作类型（Forward/Drop/Modify）

    replay/                  ← 请求重放
      mod.rs
      view.rs                ← ReplayView（重放编辑界面）

    terminal_view/           ← 终端视图（薄层，调用 terminal/ 模块）
      mod.rs
      view.rs                ← TerminalView

    logs/                    ← 日志显示
      mod.rs
      view.rs                ← LogsView

    help/                    ← 帮助页面
      mod.rs
      view.rs                ← HelpView
```

## 3. 核心原则

### 3.1 单向依赖

```
shared/ ← 任何 feature 可依赖
terminal/ ← 只有 terminal_view 和 proxy（TLS）依赖
features/ ← 平级，互不依赖
app/ ← 依赖所有 feature 的公开接口，不被任何 feature 依赖
```

### 3.2 VimEditor — 专用于 HTTP 的编辑器，不必过度解耦

VimEditor 内部持有 `HttpSyntax`（tree-sitter HTTP 解析器），在 `load_content()` 时自动解析。这是**有意为之的设计决策**，原因：

1. **该程序只编辑 HTTP 内容** — 没有非 HTTP 场景需要 VimEditor，过度抽象无收益
2. **省掉调用方传参** — 每个 view 都要构造 `HttpSyntax` 再传入，纯属重复劳动
3. **同步解析简化代码** — `load_content` 内部一步完成，调用方不需要关心"何时解析"

VimEditor 对 HTTP 的耦合是**合理的领域耦合**，保持现状即可。它不需要像 `terminal/` 那样完全无依赖。

### 3.3 Feature 内部文件命名规范

每个 feature 内部按文件区分职责，不再分层：

```
features/proxy/
  service.rs    ← 业务逻辑
  intercept_queue.rs  ← 该 feature 专属数据结构
  client.rs     ← 网络通信

features/history/
  view.rs       ← UI 渲染 + 用户交互
  service.rs    ← 业务逻辑

features/vim_editor/
  editor.rs     ← 核心编辑器逻辑
  renderer.rs   ← UI 渲染（依赖 ratatui）
  syntax/       ← 语法高亮
  changes/      ← 文本变更操作
```

### 3.3 功能间通信走 EventBus

禁止 feature A 直接调用 feature B 的内部方法。跨功能通信统一通过 `EventBus` 发布/订阅 `AppEvent`：

```
proxy → publish ProxyEvent::RequestCaptured → EventBus
                                               ↓
                               app/handlers.rs → history view 刷新列表
```

### 3.4 Feature 通过 Service Trait 暴露接口

共享给其他 feature 的功能通过 trait 暴露，具体实现隐藏：

```rust
// features/proxy/service.rs
#[async_trait]
pub trait ProxyService: Send + Sync {
    async fn start(&self) -> Result<()>;
    async fn intercept_request(&self, entry: HistoryEntry);
    // ...
}
```

`app/` 持有 `Arc<dyn ProxyService>`，不知道具体实现。

## 4. 七项改造注意事项

### 4.1 THEME 下沉（⚠️ 最高优先级）

**现状**：`services/syntax_highlight/*.rs` 直接 `use crate::presentation::theme::THEME`，造成层次违反。

**改造**：将 `THEME` 移到 `shared/infrastructure/theme/`，所有引用改为 `crate::shared::infrastructure::theme::THEME`。

**涉及文件**：
- `src/presentation/theme.rs` → `src/shared/infrastructure/theme/mod.rs`
- `src/services/syntax_highlight/*.rs` → 改引用路径
- `src/presentation/editors/editor_renderer.rs` → 改引用路径
- `src/presentation/views/*.rs` → 改引用路径
- `src/presentation/views/help.rs` → 改引用路径

### 4.2 VimEditor 聚合到单一 feature（⚠️ 高复杂度）

**现状**：VimEditor 的代码分散在 `services/editor/`、`services/syntax_highlight/`、`presentation/editors/` 三个目录。

**改造**：合并到 `features/vim_editor/`。保持内部 `HttpSyntax` 紧耦合不变，只做物理目录合并。

**要点**：
- `EditorRenderer` 从 `presentation/editors/editor_renderer.rs` 移入 `features/vim_editor/renderer.rs`
- 编辑逻辑（`VimEditor`, `VimMode`, `Transaction`, `Range` 等）从 `services/editor/` 移入
- 语法高亮（`http.rs`, `json.rs`, `xml.rs` 等—注意 `syntax_http.rs` 是基础的 HTTP 解析器，子高亮器是 body 按 Content-Type 二次高亮）从 `services/syntax_highlight/` 移入
- VimEditor 依赖 `shared/infrastructure/theme`（THEME 颜色值），不依赖任何其他 feature
- **Undo/Redo 代码禁止修改**（按 CLAUDE.md 规范）
- 分步进行，每步可编译：先移 `syntax_highlight`，再移 `editor` 逻辑，再移 `renderer`

### 4.3 InterceptQueue 归属（⚠️ 循环依赖风险）

**风险**：InterceptQueue 如果放入 `features/intercept/`，会造成：

```
features/proxy/ → features/intercept/InterceptQueue → features/proxy/ProxyService  ← 循环 ❌
```

**方案**：InterceptQueue **必须归属 proxy feature**。它是代理基础设施的一部分，不是拦截界面的代码。

```
features/proxy/
  service.rs          ← ProxyService
  intercept_queue.rs  ← InterceptQueue（被 proxy 和 intercept view 共用，但归属 proxy）
  client.rs
```

Intercept view 通过 `Arc<dyn ProxyService>` 的公开方法来操作 InterceptQueue（如 `proxy_service.forward_request(id)`），不走直接引用。

### 4.4 http_utils 去重

**现状**：`src/services/http_utils.rs` 被 Details、Intercept、Replay、History 四个 view 共用。

**改造**：直接移入 `shared/http_utils.rs`。无依赖问题。

### 4.5 EditorRenderer 随 VimEditor 移动

**现状**：`EditorRenderer` 在 `presentation/editors/`，与 VimEditor 核心逻辑分离。

**改造**：移入 `features/vim_editor/renderer.rs`。与 VimEditor 核心一起移动，保持它们之间的内部耦合不变。不产生循环依赖，因为 VimEditor 不反向依赖 renderer。

### 4.6 View trait 定义位置

**现状**：`src/presentation/views/mod.rs` 定义了 `trait View`。

**改造**：将 `trait View` 放入 `shared/infrastructure/` 或保留在 `app/` 中（所有 feature view 都会实现它）。

**建议**：放在 `shared/infrastructure/view.rs`，让所有 feature 可以引入但又不会造成 feature 之间的耦合。

### 4.7 改造后的 import 变化

以 intercept view 为例，改造前后的 import 对比：

```rust
// 改造前（分散在各层）
use crate::models::RequestInfo;
use crate::services::{InterceptQueue, VimEditor, VimMode, http_utils};
use crate::presentation::theme::THEME;
use crate::presentation::views::{View, HttpRenderer, layout_utils};
use crate::presentation::editors::EditorRenderer;

// 改造后（全部来自 feature 或 shared）
use crate::shared::models::RequestInfo;
use crate::shared::http_utils;
use crate::shared::infrastructure::theme::THEME;
use crate::shared::infrastructure::view::View;
use crate::features::proxy::InterceptQueue;  // ← InterceptQueue 归属 proxy
use crate::features::vim_editor::{VimEditor, VimMode, EditorRenderer};
use crate::features::intercept::views::{InterceptResult};
```

改造后的 imports 路径变长，但**所属关系更清晰**——看到一个 import 就知道依赖哪个 feature。

## 5. 改造步骤建议

```
Phase 1: 创建目录结构
  mkdir src/{app,shared/{models,infrastructure/{theme},repository},features/{vim_editor,proxy,history,details,intercept,replay,terminal_view,logs,help}}

Phase 2: 基础设施不动，只调整引用
  ① THEME 下沉 → shared/infrastructure/theme/
  ② http_utils 下沉 → shared/
  ③ View trait 下沉 → shared/infrastructure/
  ④ 调整所有 use 路径

Phase 3: 功能模块移动（按依赖先后）
  ① vim_editor（优先移动，因为被多个功能依赖）
  ② proxy（含 InterceptQueue）
  ③ history → details → intercept → replay
  ④ terminal_view → logs → help

Phase 4: 提取 app/
  ① 从 tui.rs 提取 TuiApp → app/app.rs
  ② 提取渲染逻辑 → app/render.rs
  ③ 提取按键分发 → app/event.rs
  ④ 提取后台处理器 → app/handlers.rs

Phase 5: 验证
  ① cargo build 通过
  ② 功能测试
```

## 6. 不变量

改造过程中以下内容**禁止变化**：

| 内容 | 原因 |
|------|------|
| VimEditor Undo/Redo 代码 | CLAUDE.md 明确禁止修改 |
| 日志接口（`logger.warn()`, `log_warn!` 等） | 现有代码大量依赖 |
| EventBus 接口（`publish()`, `subscribe()`） | 跨功能通信的契约 |
| ratatui 版本锁定 0.27 | 兼容性约束 |
| CA 证书逻辑（`proxy_engine/`） | 安全相关，不应在架构调整中修改 |
