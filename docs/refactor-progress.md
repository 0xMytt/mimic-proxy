# 重构进度追踪

> 开始日期: 2026-05-21
> 参考: docs/refactor-plan.md

---

## 已完成

### P0 — core/ 模块创建
- [x] `core/message.rs` — HttpMessage struct
- [x] `core/events.rs` — 事件枚举
- [x] `core/http.rs` — HTTP 工具 (from shared/http_utils)
- [x] `core/mod.rs` — 模块注册
- [x] `core/` 注册在 `lib.rs` + `main.rs`

### P0b — http_utils → core/http
- [x] `shared/http_utils.rs` → `core/http.rs`
- [x] 所有 6 个消费者更新

### P1 — ui/theme/ 独立
- [x] `ui/theme/mod.rs` + `palette.rs` + `styles.rs`
- [x] 24 个引用 `shared::infrastructure::theme::THEME` → `ui::theme::THEME`

### P2 — old_state 元组 → EditorSnapshot
- [x] `EditorSnapshot` struct 替代 6 字段元组

### P3 — VimEditor pending 状态 → enum
- [x] `PendingState` enum: `None`, `Goto`, `SelectObject`, `FindChar`
- [x] 56 处引用更新

### P4 — View 返回值替代 pending 标志
- [x] `handle_input()` 返回 `ViewAction` (13 种变体)
- [x] 全部 8 个 view + app.rs 重写 dispatch

### P5 — Proxy 接口契约化
- [x] `ProxyCommand` + `ProxyResponse` + `ProxyService::command()`
- [x] `ProxyResponse::ForwardResult` 从 `Result<ResponseInfo>` 改为 `ResponseInfo`

### P6 — shared/ 解散
- [x] `hex_viewer.rs` → `ui/hex_viewer.rs`
- [x] `view.rs` → `ui/view.rs`
- [x] `line_input.rs` → `ui/line_input.rs`
- [x] `shared/` 目录删除

### P7 — 目录重组 (features/ 消除)
- [x] **P7a**: `infrastructure/events/` 拆分 → `core/events.rs` (类型) + `infrastructure/eventbus.rs` (EventBus 实现)
- [x] **P7b**: `infrastructure/proxy/` + `features/proxy/` → `proxy/` (顶层模块)
- [x] **P7c**: `features/{history,details,intercept,replay,terminal_view,help,logs}` → `ui/views/`
- [x] **P7d**: `features/vim_editor/` → `ui/editor/`
- [x] **P7e**: `features/clipboard/` → `clipboard/`; `features/codec/` → `codec/`
- [x] **P7f**: `features/` 目录 + `pub mod features;` 删除

### P7g — 事件系统整理
- [x] `presentation/events.rs` → `ui/events.rs`
- [x] `presentation/handlers.rs` → `ui/handlers.rs`
- [x] 旧文件删除，import 路径更新，编译通过

### 关机流程 (Shutdown)
- [x] `AppEvent::ShuttingDown` 变体新增
- [x] `ShutdownPhase` 状态机: `None` → `ConfirmDialog` → `Draining` → `ForceExit`
- [x] `ConfirmDialog` 字段替换为 `shutdown_phase`
- [x] 确认对话框按键处理适配新状态机
- [x] Ctrl+Q 在 Draining 阶段 → ForceExit
- [x] Draining 循环: stop proxy + terminal
- [x] `ui/handlers.rs` 添加 `ShuttingDown` 分支

---

## 进行中
- (无)

---

## 待办 (按计划顺序)

### P8 — VimEditor 子对象拆分 (完整)
- [x] `register.rs` — Registers + global_clipboard() (43 行)
- [x] `scroll.rs` — ScrollState + 视觉行计算 (114 行)
- [x] `buffer.rs` — EditorBuffer + 编辑操作 + insert_text_at/replace_range (222 行)
- [x] `operations.rs` — 编辑原语 + 剪贴板 + 可视选择 + 滚动协调 (新建, 321 行)
- [x] `accessors.rs` — getter/setter/视觉行计算 (新建, 142 行)
- [x] `undo.rs` — 撤销/重做 (新建, 137 行, 算法逻辑未修改)
- [x] `completion.rs` — 补充 CompletionState + 追加 VimEditor completion/syntax 方法 (185+155=340 行)
- [x] 测试移入 `tests/editor.rs` 集成测试
- `mod.rs` 从 ~1469 行缩减到 ~150 行（模块声明 + struct + 构造器 + 导出）
| 文件 | 行数 | 说明 |
|------|------|------|
| `mod.rs` | ~150 | 模块声明 + struct + 构造器 + 3 个构造方法 + 导出 |
| `operations.rs` | 321 | 编辑原语 + 剪贴板 + 可视选择 + `ensure_cursor_in_view` |
| `accessors.rs` | 142 | 全部 getter/setter + 视觉行计算包装 |
| `completion.rs` | 340 | `CompletionState` + `impl VimEditor` 补全/语法方法 |
| `buffer.rs` | 222 | `EditorBuffer` — 内容管理 + 编辑操作 |
| `scroll.rs` | 114 | `ScrollState` — 滚动 + 视觉行计算 |
| `undo.rs` | 137 | 撤销/重做树形模型 |
| `register.rs` | 43 | 寄存器 + 全局剪贴板 |
| `tests/editor.rs` | 260 | 集成测试 (12 个) |

### 后续
- 移除死代码 (~131 个 pre-existing dead_code 警告)
- 统一 `AppEvent` import 路径 (`core::events` vs `infrastructure::eventbus`)
- `services/mod.rs` 过渡层已清理 (仅保留 `TerminalService` + `InterceptQueue`/`InterceptAction`/`InterceptedRequest`)
- `presentation/` 目录已删除:
  - `leader.rs` → `ui/components/leader.rs`
  - `http_renderer.rs` → `ui/components/http_renderer.rs`
  - `layout_utils.rs` → `ui/components/layout_utils.rs`
  - `tui.rs` 消除 (直接用 `app::app::ViewType`)
  - `views/mod.rs` 消除 (直接用 `ui/views/` 或 `ui/components/`)
- `src/mod.rs` / `lib.rs` 中 `mod presentation;` 已移除
- 0 个 unused import 警告, 0 个编译错误
- 13/13 editor 集成测试通过
- 跑测试验证功能：`cargo test --test editor`
