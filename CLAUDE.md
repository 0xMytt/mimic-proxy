# MimicProxy - Claude AI 开发指南

## 项目背景

这是一个 HTTP 代理工具，尝试用 TUI 实现 BurpSuite。

### 核心模块

项目需要实现 7 个模块：
1. **History** - 显示捕获的 HTTP 通信列表
2. **Details** - 显示 HTTP 数据包的具体信息
3. **Intercept** - 拦截并编辑 HTTP 数据包（默认关闭）
4. **Replay** - 对 HTTP 数据包进行反复重放
5. **Terminal** - TUI 中的虚拟终端
6. **Logs** - 统一的日志显示系统
7. **Help** - 功能按键说明

前四个模块用于 HTTP 通信数据包代理和重放。

### 技术约束

1. **ratatui 版本**：锁在 0.27 版本（兼容性）
2. **多线程架构**：
   - Logs 日志系统：独立线程
   - Proxy 代理系统：独立线程
   - Terminal 系统：独立线程
   - 防止主业务阻塞

## 开发规范

### 1. 代码架构 - 三层式

```
表示层（UI / Presentation Layer）
    ↓
业务逻辑层（BLL / Service Layer）
    ↓
数据访问层（DAL / Persistence Layer）
```

- **Presentation Layer**：`src/presentation/`
- **Service Layer**：`src/services/`
- **Data Layer**：`src/models/`, `src/infrastructure/`

### 2. 统一接口规范

#### 日志接口
```rust
// 方式 1：直接调用
logger.warn(&LogContext::new("module"), format_args!("message {}", arg));

// 方式 2：使用宏
log_warn!(logger, log_ctx!("module"), "message {}", arg);
```

**禁止使用**：
- `eprintln!()`
- `println!()`
- `tracing::debug!()` / `tracing::warn!()` （除非在底层实现中）
- 借鉴代码库中的其他报错方式

#### 颜色样式
```rust
// 使用统一的 THEME
THEME.vim_method
THEME.http_header
THEME.string
// 等

// 禁止 RGB 硬编码
Style::default().fg(Color::Rgb(255, 0, 0)) // ❌
```

#### HTTP 数据包显示
```rust
// 所有 HTTP 数据包显示都调用 VimEditor
// 通过控制模式来限制编辑权限
editor.set_readonly(true); // Details/Replay 的 Respond
editor.set_editable(true); // Intercept/Replay 的 Request
```

### 3. 借鉴代码库

在 `Reference-implementation/` 目录下：
- `helix-master/` - 文本编辑器、语法高亮
- `alacritty-master/` - 终端实现
- `http-mitm-proxy-master/` - 代理逻辑

**原则**：如果有现成实现逻辑的，不要手工实现。

### 4. 禁止修改

- **VimEditor 的 Undo/Redo 代码**：不要修改

### 5. 报错处理规范

- **不要只管眼前的报错**，还要分析是否是之前的修改导致的
- **使用英文进行提示信息**（面向用户的）
- **使用中文进行汇报**（开发者之间的交流）

## 当前问题追踪

### 语法高亮问题

**现象**：HTTP 语法高亮不工作（无论是 headers 还是 body）

**可能原因**：
1. tree-sitter 解析失败
2. 高亮渲染逻辑问题
3. 语法对象未正确初始化

**排查方向**：
1. 检查 `HttpSyntax::new()` 是否返回有效对象
2. 检查 `editor_renderer.rs` 中的渲染逻辑
3. 检查 `VimEditor` 是否正确使用 `HttpSyntax`

**参考**：
- Helix 的语法高亮实现：`Reference-implementation/helix-master/`
- tree-sitter HTTP 语言：`tree-sitter-http` crate

## 开发注意事项

1. **修改前先测试**：确保修改前功能是正常的
2. **小步提交**：每次只改一个功能点，便于回滚
3. **查看借鉴代码**：遇到问题先看 helix/alacritty/http-mitm-proxy 的实现
4. **使用统一接口**：不要绕过封装直接调用底层 API
