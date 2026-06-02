# MimicProxy - HTTP 代理 TUI 工具

类似 BurpSuite 的 HTTP 代理工具，带有终端用户界面（TUI）。

## 功能特性

- **HTTP/HTTPS 代理**：拦截和检查 HTTP 流量，支持 TLS MITM
- **历史记录跟踪**：以高级过滤查看所有捕获的请求
- **拦截模式**：在转发前手动检查和修改请求
- **请求重放**：构建和发送修改后的请求，支持 Vim 风格编辑器
- **嵌入式终端**：无需离开工具即可快速访问终端
- **Vim 风格编辑器**：使用 Vim 快捷键编辑 HTTP 请求
- **HTTP 语法高亮**：基于 tree-sitter 的语法感知编辑
- **主机绕过**：配置绕过拦截的主机列表

## 快速开始

### 编译

```bash
cargo build --release
```

### 运行

```bash
# 基本使用（默认端口 18080）
cargo run --release

# 自定义端口
cargo run --release -- --port 8080

# 启用调试日志
cargo run --release -- --debug

# 导出 CA 证书用于 HTTPS 拦截
cargo run --release -- --export-ca ca-cert.pem
```

### 配置浏览器

设置浏览器使用代理：`127.0.0.1:18080`

对于 HTTPS 拦截，需要安装 CA 证书：
1. 导出证书：`cargo run --release -- --export-ca ca-cert.pem`
2. 安装到"受信任的根证书颁发机构"

## 视图

应用程序包含 7 个主要视图：

| 视图 | 快捷键 | 说明 |
|------|--------|------|
| History | `1` | 捕获的 HTTP 请求列表 |
| Details | `2` | 请求/响应详情 |
| Intercept | `3` | 待检查的拦截请求 |
| Replay | `4` | 请求构建器和发送器 |
| Terminal | `5` | 嵌入式 PTY 终端 |
| Logs | `6` | 应用程序日志 |
| Help | `7` | 快捷键参考 |

## 快捷键

### 全局快捷键

| 按键 | 操作 |
|------|------|
| `Space+1-7` | 切换视图 |
| `Ctrl+Tab` | 循环切换视图 |
| `Space+i` | 切换拦截模式 |
| `Space+f` | 打开过滤器（History 视图） |
| `Space+p` | 编辑绕过主机 |
| `Space+r` | 发送到 Replay |
| `Space+?` | 显示帮助 |
| `q` | 退出（需确认） |

### History 视图

| 按键 | 操作 |
|------|------|
| `j/k` 或 `↑/↓` | 导航 |
| `Enter` | 查看详情 |
| `Space+f` | 打开过滤器 |
| `Space+p` | 绕过主机 |
| `Ctrl+C` | 清空历史 |

### Vim 编辑器（Details/Replay/Intercept）

| 模式 | 按键 | 操作 |
|------|------|------|
| 普通 | `h/j/k/l` | 导航 |
| 普通 | `i/I` | 进入插入模式 |
| 普通 | `a/A` | 进入追加模式 |
| 普通 | `v` | 进入可视模式 |
| 普通 | `c` | 修改 |
| 普通 | `d` | 删除 |
| 普通 | `y` | 复制 |
| 普通 | `p` | 粘贴 |
| 普通 | `u` | 撤销 |
| 普通 | `Ctrl+r` | 重做 |
| 普通 | `:` | 命令模式 |
| 普通 | `/` | 搜索 |
| 插入 | `Esc` | 返回普通模式 |
| 可视 | `o/O` | 切换锚点 |
| 命令 | `Enter` | 执行 |

### Intercept 视图

| 按键 | 操作 |
|------|------|
| `f` | 转发请求 |
| `d` | 丢弃请求 |
| `e` | 转发前编辑 |
| `Ctrl+r` | 发送到 Replay |

### Terminal 视图

| 按键 | 操作 |
|------|------|
| `s` | 启动终端 |
| `q` | 停止终端 |

## 架构

项目采用三层架构：

```
表示层（UI）
    ↓
业务逻辑层（Service）
    ↓
数据访问层（Data）
```

### 目录结构

```
src/
├── main.rs                    # 入口
├── app/                       # TUI 应用
│   ├── app.rs                # 主循环和协调
│   ├── event.rs              # 事件处理
│   ├── handlers.rs           # UI 事件处理器
│   ├── leader.rs             # Leader 键引擎
│   ├── render.rs             # 渲染协调
│   └── input_reader.rs       # 输入事件流
├── features/                 # 功能模块
│   ├── clipboard/            # 剪贴板集成
│   ├── codec/                # 文本编解码
│   ├── details/              # 请求/响应详情视图
│   ├── help/                 # 帮助系统
│   ├── history/              # 请求历史
│   ├── intercept/            # 请求拦截
│   ├── logs/                 # 日志视图
│   ├── proxy/                # HTTP 代理服务
│   ├── replay/               # 请求重放
│   ├── terminal_view/        # 嵌入式终端
│   └── vim_editor/           # Vim 风格文本编辑器
├── shared/                   # 共享工具
│   ├── http_utils/           # HTTP 解析/渲染
│   ├── infrastructure/       # 核心基础设施
│   │   ├── events/          # 事件总线
│   │   ├── logging/         # 日志系统
│   │   ├── proxy_engine/    # MITM 代理引擎
│   │   ├── theme/           # 颜色主题
│   │   └── view.rs          # View trait
│   ├── models/              # 数据模型
│   └── repository/          # 数据访问层
└── docs/                    # 文档
```

## 命令行选项

| 选项 | 说明 |
|------|------|
| `--debug` | 启用 DEBUG 级别日志 |
| `--log-path[=FILE]` | 输出日志到文件（默认：mimic.log） |
| `--new-ca` | 重新生成 CA 证书 |
| `--export-ca PATH` | 导出 CA 证书到文件 |
| `--show-ca` | 显示 CA 证书信息 |
| `--port PORT` | 指定代理端口（默认：18080） |
| `--auto-format` | 在 Replay 视图中启用自动格式化 |

## HTTP 语法高亮

Vim 编辑器支持由 tree-sitter 驱动的 HTTP 语法高亮：
- HTTP 方法以颜色高亮显示
- Headers 具有正确的语法
- Body 内容基于 Content-Type 高亮
- URL 路径和查询字符串高亮

## 过滤功能

History 视图支持高级过滤：
- **文本过滤**：搜索 URL、路径、方法
- **主机过滤**：按主机过滤（逗号分隔的 OR 逻辑）
- **参数过滤**：过滤查询参数
- **大小过滤**：最小/最大响应大小
- **方法过滤**：复选框选择（GET、POST 等）
- **状态过滤**：按状态范围（2xx、3xx、4xx、5xx）
- **MIME 过滤**：按内容类型（HTML、Script、Images 等）
- **扩展名过滤**：按文件扩展名显示/隐藏

## 绕过主机

配置绕过拦截的主机：
- 在 History 视图中按 `Space+p`
- 添加 glob 模式如 `*.google.com`
- 切换每个条目的启用/禁用状态

## 技术栈

- **UI 框架**：ratatui 0.27
- **HTTP**：hyper，支持 HTTP/2
- **TLS/MITM**：rustls，动态生成证书
- **语法**：tree-sitter 解析 HTTP
- **终端**：portable-pty 嵌入式终端
- **异步运行时**：tokio

## 开发规范

项目遵循三层架构和统一的开发规范：

### 统一接口

- **日志接口**：使用 `logger.warn(&LogContext::new("module"), format_args!("message"))`
- **颜色样式**：使用 `THEME.vim_method`、`THEME.http_header` 等
- **HTTP 编辑**：所有 HTTP 数据包显示都调用 VimEditor

### 代码借鉴

参考实现位于 `Reference-implementation/` 目录：
- `helix-master/` - 文本编辑器、语法高亮
- `alacritty-master/` - 终端实现
- `http-mitm-proxy-master/` - 代理逻辑

## 许可证

MIT
