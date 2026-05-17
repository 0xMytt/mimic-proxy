# mimic - HTTP Proxy TUI Tool

A BurpSuite-like HTTP proxy tool with a Terminal User Interface (TUI).

## Features

- **HTTP/HTTPS Proxy**: Intercept and inspect HTTP traffic
- **History Tracking**: View all captured requests in a list
- **Intercept Mode**: Manually inspect and modify requests before forwarding
- **Request Replay**: Construct and send modified requests
- **Embedded Terminal**: Quick terminal access without leaving the tool

## View Design Preview

You can preview the view design by running the example:

```bash
cargo run --example preview_views
```

### View Overview

```
┌─────────────────────────────────────────────────────────────────┐
│  mimic - HTTP Proxy                     [Intercept: OFF] [Term] │
├─────────────────────────────────────────────────────────────────┤
│ ┌─────────────┬───────────────────────────────────────────────┐ │
│ │ History     │  Active View (varies by selection)            │ │
│ │             │                                               │ │
│ │ ▶ GET /api  │  - Request/Response Details                  │ │
│ │ ▶ POST /log │  - Intercepted Request                        │ │
│ │   GET /js   │  - Request Builder                            │ │
│ │   GET /css  │  - Embedded Terminal                           │ │
│ │             │                                               │ │
│ └─────────────┴───────────────────────────────────────────────┘ │
│ ┌─────────────────────────────────────────────────────────────┐ │
│ │ [i]Intercept [t]Terminal [r]Replay [q]Quit [Space]Proxy    │ │
│ └─────────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────┘
```

### Views

1. **HistoryView** (左侧列表)
   - 颜色编码方法: GET=绿色, POST=黄色, DELETE=红色
   - 状态码颜色: 2xx=绿色, 3xx=黄色, 4xx=红色, 5xx=紫色
   - 支持过滤、上下导航

2. **DetailsView** (详情页)
   - 分页显示请求/响应 (Tab切换)
   - 完整 headers 和 body
   - 支持滚动查看长内容

3. **InterceptView** (拦截页)
   - 显示被拦截的请求
   - 操作选项: Forward (f), Drop (d), Edit (e)
   - 可直接编辑请求内容

4. **ReplayView** (重放页)
   - 字段编辑: Method, URL, Headers, Body
   - 帮助面板显示快捷键
   - 发送修改后的请求

5. **TerminalView** (终端页)
   - 内嵌 PTY 终端
   - 命令流量自动被捕获
   - 支持滚动查看输出

## Keyboard Shortcuts

### Global
| Key | Action |
|-----|--------|
| `i` | Toggle intercept mode |
| `t` | Open/close terminal |
| `r` | Open replay view |
| `q` | Quit |
| `Space` | Toggle proxy |
| `Esc` | Return to history |
| `Enter` | View details |
| `↑/↓` | Navigate history |

### Details View
| Key | Action |
|-----|--------|
| `Tab` | Switch request/response |
| `↑/↓` | Scroll content |

### Intercept View
| Key | Action |
|-----|--------|
| `f` | Forward request |
| `d` | Drop request |
| `e` | Edit request |
| `←/→` | Select action |

### Replay View
| Key | Action |
|-----|--------|
| `e` | Edit current field |
| `Enter` | Send request |
| `Tab` | Next field |
| `?` | Toggle help |

### Terminal View
| Key | Action |
|-----|--------|
| `s` | Start terminal |
| `q` | Stop terminal |
| `Ctrl+C` | Force stop |
| `?` | Toggle help |

## Building

```bash
cargo build --release
```

## Running

```bash
cargo run --release
```

## Project Structure

```
mimic/
├── src/
│   ├── main.rs              # Entry point
│   ├── lib.rs               # Library exports
│   ├── proxy/               # HTTP proxy core
│   │   ├── listener.rs      # Socket listener
│   │   ├── handler.rs       # Request handler
│   │   ├── tls.rs           # HTTPS/TLS support
│   │   └── intercept.rs     # Intercept control logic
│   ├── tui/                 # Terminal UI
│   │   ├── app.rs           # Application state & main loop
│   │   ├── ui.rs            # UI rendering
│   │   ├── events.rs        # Event handling
│   │   ├── views/           # UI views
│   │   │   ├── history.rs   # History list view
│   │   │   ├── details.rs   # Request/response details
│   │   │   ├── intercept.rs # Intercept view
│   │   │   ├── replay.rs    # Request builder
│   │   │   └── terminal.rs  # Embedded terminal
│   │   └── widgets/
│   │       └── editor.rs    # HTTP request editor widget
│   ├── history/             # Request history storage
│   │   ├── entry.rs         # History entry structure
│   │   └── store.rs         # In-memory storage
│   ├── replay/              # Request replay functionality
│   │   ├── builder.rs       # Request builder
│   │   └── sender.rs        # Request sender
│   ├── terminal/            # Embedded terminal
│   │   ├── emulator.rs      # Terminal emulator
│   │   └── pty.rs           # PTY session management
│   └── shared/              # Shared types
│       ├── message.rs       # Proxy-TUI communication
│       └── intercept_state.rs # Intercept state management
├── examples/
│   └── preview_views.rs     # View design preview
└── Cargo.toml
```

## Current Status

- ✅ Framework complete
- ✅ All views implemented with rendering logic
- ✅ View design finalized
- ⏳ HTTP proxy logic (TODO)
- ⏳ HTTPS/TLS support (TODO)
- ⏳ Embedded PTY terminal (TODO)

## License

MIT
