# MimicProxy - HTTP Proxy TUI Tool

A BurpSuite-like HTTP proxy tool with a Terminal User Interface (TUI).

[中文文档](README_zh.md)

## Features

- **HTTP/HTTPS Proxy**: Intercept and inspect HTTP traffic with TLS MITM support
- **History Tracking**: View all captured requests with advanced filtering
- **Intercept Mode**: Manually inspect and modify requests before forwarding
- **Request Replay**: Construct and send modified requests with Vim-style editor
- **Embedded Terminal**: Quick terminal access without leaving the tool
- **Vim-Style Editor**: Full Vim keybindings for editing HTTP requests
- **HTTP Syntax Highlighting**: Syntax-aware editing with tree-sitter
- **Bypass Hosts**: Configure hosts to bypass interception

## Quick Start

### Build

```bash
cargo build --release
```

### Run

```bash
# Basic usage (default port 18080)
cargo run --release

# Custom port
cargo run --release -- --port 8080

# Enable debug logging
cargo run --release -- --debug

# Export CA certificate for HTTPS interception
cargo run --release -- --export-ca ca-cert.pem
```

### Configure Browser

Set your browser to use proxy: `127.0.0.1:18080`

For HTTPS interception, install the CA certificate:
1. Export: `cargo run --release -- --export-ca ca-cert.pem`
2. Install to "Trusted Root Certification Authorities"

## Views

The application consists of 7 main views:

| View | Key | Description |
|------|-----|-------------|
| History | `1` | Captured HTTP requests list |
| Details | `2` | Request/response details |
| Intercept | `3` | Intercepted requests for inspection |
| Replay | `4` | Request builder and sender |
| Terminal | `5` | Embedded PTY terminal |
| Logs | `6` | Application logs |
| Help | `7` | Keybindings reference |

## Keyboard Shortcuts

### Global Shortcuts

| Key | Action |
|-----|--------|
| `Space+1-7` | Switch to view |
| `Ctrl+Tab` | Cycle through views |
| `Space+i` | Toggle intercept mode |
| `Space+f` | Open filter (History view) |
| `Space+p` | Edit bypass hosts |
| `Space+r` | Send to replay |
| `Space+?` | Show help |
| `q` | Quit (with confirmation) |

### History View

| Key | Action |
|-----|--------|
| `j/k` or `↑/↓` | Navigate |
| `Enter` | View details |
| `Space+f` | Open filter |
| `Space+p` | Bypass hosts |
| `Ctrl+C` | Clear history |

### Vim Editor (Details/Replay/Intercept)

| Mode | Key | Action |
|------|-----|--------|
| Normal | `h/j/k/l` | Navigate |
| Normal | `i/I` | Insert mode |
| Normal | `a/A` | Append mode |
| Normal | `v` | Visual mode |
| Normal | `c` | Change |
| Normal | `d` | Delete |
| Normal | `y` | Yank (copy) |
| Normal | `p` | Paste |
| Normal | `u` | Undo |
| Normal | `Ctrl+r` | Redo |
| Normal | `:` | Command mode |
| Normal | `/` | Search |
| Insert | `Esc` | Return to normal |
| Visual | `o/O` | Toggle anchor |
| Command | `Enter` | Execute |

### Intercept View

| Key | Action |
|-----|--------|
| `f` | Forward request |
| `d` | Drop request |
| `e` | Edit before forwarding |
| `Ctrl+r` | Send to replay |

### Terminal View

| Key | Action |
|-----|--------|
| `s` | Start terminal |
| `q` | Stop terminal |

## Architecture

The project follows a three-layer architecture:

```
Presentation Layer (UI)
    ↓
Service Layer (Business Logic)
    ↓
Data Access Layer (Persistence)
```

### Directory Structure

```
src/
├── main.rs                    # Entry point
├── app/                       # TUI application
│   ├── app.rs                # Main loop and orchestration
│   ├── event.rs              # Event handling
│   ├── handlers.rs           # UI event handlers
│   ├── leader.rs             # Leader key engine
│   ├── render.rs             # Render coordination
│   └── input_reader.rs       # Input event stream
├── features/                 # Feature modules
│   ├── clipboard/            # Clipboard integration
│   ├── codec/                # Text encoding/decoding
│   ├── details/              # Request/response details view
│   ├── help/                 # Help system
│   ├── history/              # Request history
│   ├── intercept/            # Request interception
│   ├── logs/                 # Logging view
│   ├── proxy/                # HTTP proxy service
│   ├── replay/               # Request replay
│   ├── terminal_view/        # Embedded terminal
│   └── vim_editor/           # Vim-style text editor
├── shared/                   # Shared utilities
│   ├── http_utils/           # HTTP parsing/rendering
│   ├── infrastructure/       # Core infrastructure
│   │   ├── events/          # Event bus
│   │   ├── logging/         # Logging system
│   │   ├── proxy_engine/    # MITM proxy engine
│   │   ├── theme/           # Color themes
│   │   └── view.rs          # View trait
│   ├── models/              # Data models
│   └── repository/          # Data access layer
└── docs/                    # Documentation
```

## Command Line Options

| Option | Description |
|--------|-------------|
| `--debug` | Enable DEBUG level logging |
| `--log-path[=FILE]` | Log to file (default: mimic.log) |
| `--new-ca` | Regenerate CA certificate |
| `--export-ca PATH` | Export CA certificate to file |
| `--show-ca` | Display CA certificate info |
| `--port PORT` | Specify proxy port (default: 18080) |
| `--auto-format` | Enable auto-formatting in Replay view |

## HTTP Syntax Highlighting

The Vim editor supports HTTP syntax highlighting powered by tree-sitter:
- HTTP methods highlighted in colors
- Headers with proper syntax
- Body content based on Content-Type
- URL path and query string highlighting

## Filtering

History view supports advanced filtering:
- **Text filter**: Search URL, path, method
- **Host filter**: Filter by host (comma-separated OR)
- **Params filter**: Filter query parameters
- **Size filter**: Min/Max response size
- **Method filter**: Checkbox selection (GET, POST, etc.)
- **Status filter**: By status range (2xx, 3xx, 4xx, 5xx)
- **MIME filter**: By content type (HTML, Script, Images, etc.)
- **Extension filter**: Show/hide by file extension

## Bypass Hosts

Configure hosts to bypass interception:
- Press `Space+p` in History view
- Add glob patterns like `*.google.com`
- Toggle active/inactive for each entry

## Technology Stack

- **UI Framework**: ratatui 0.27
- **HTTP**: hyper with HTTP/2 support
- **TLS/MITM**: rustls with dynamic cert generation
- **Syntax**: tree-sitter for HTTP parsing
- **Terminal**: portable-pty for embedded terminal
- **Async Runtime**: tokio

## License

MIT
