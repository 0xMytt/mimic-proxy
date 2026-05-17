# mimic 视图设计文档

本文档描述了 mimic 的所有视图设计。

## 目录

1. [HistoryView - 历史列表视图](#historyview)
2. [DetailsView - 详情视图](#detailsview)
3. [InterceptView - 拦截视图](#interceptview)
4. [ReplayView - 重放视图](#replayview)
5. [TerminalView - 终端视图](#terminalview)

---

## HistoryView

### 描述
显示所有捕获的 HTTP 请求列表，支持导航和过滤。

### 布局
```
┌─────────────────────────────────┐
│ Filter: (all) - 3 requests     │
├─────────────────────────────────┤
│ ► GET    /api/users      200   │
│   POST   /api/login      401   │
│   DELETE /api/users/123  204   │
│   GET    /static/js/app  304   │
└─────────────────────────────────┘
```

### 功能特性
- **颜色编码**:
  - GET: 绿色
  - POST: 黄色
  - PUT: 蓝色
  - DELETE: 红色
  - PATCH: 紫色
  - HEAD: 青色
  - OPTIONS: 灰色

- **状态码颜色**:
  - 2xx: 绿色
  - 3xx: 黄色
  - 4xx: 红色
  - 5xx: 紫色

- **过滤功能**:
  - 按 `/` 进入过滤模式
  - 输入过滤文本
  - 按 `Esc` 清除过滤

---

## DetailsView

### 描述
显示选中请求的完整详情，包括请求和响应。

### 布局
```
┌─────────────────────────────────────────┐
│ [Request] [Response]                    │
├─────────────────────────────────────────┤
│ Request HTTP/1.1 GET /api/users        │
│                                         │
│ Headers:                                │
│   Host: api.example.com                 │
│   User-Agent: Mozilla/5.0               │
│                                         │
│ Body:                                   │
│ {"users": [...]}                        │
│                                         │
│ Timestamp: 2026-05-06 15:30:45         │
└─────────────────────────────────────────┘
```

### 功能特性
- **Tab 分页**: Request / Response
- **滚动**: 上下键滚动长内容
- **完整信息**:
  - 请求行 (Method, URL, HTTP版本)
  - Headers (键值对)
  - Body (支持 JSON/文本)
  - 时间戳

---

## InterceptView

### 描述
显示被拦截的请求，允许用户选择操作。

### 布局
```
┌─────────────────────────────────────────┐
│ Intercepted Request                    │
├─────────────────────────────────────────┤
│ POST /api/login HTTP/1.1                │
│                                         │
│ Host: api.example.com                  │
│ Content-Type: application/json         │
│                                         │
│ {"user": "admin", "pass": "***"}       │
├─────────────────────────────────────────┤
│ Actions:                                │
│   ► [f] Forward                        │
│     [d] Drop                           │
│     [e] Edit                           │
└─────────────────────────────────────────┘
```

### 功能特性
- **操作选择**:
  - `f` 或 Enter: 转发请求 (绿色)
  - `d`: 丢弃请求 (红色)
  - `e`: 编辑请求 (黄色)

- **导航**:
  - `←/→` 或 `h/l`: 选择操作
  - `Enter`: 执行选中操作

- **编辑模式**:
  - 按 `e` 进入编辑
  - 修改后按 Enter 发送

---

## ReplayView

### 描述
构造新的请求或修改历史请求进行重放。

### 布局
```
┌──────────────────────┬─────────────────┐
│ Request Fields       │ Status          │
├──────────────────────┼─────────────────┤
│ ► [m] Method: POST   │ Ready           │
│   [u] URL: ...       │ - Select field  │
│   [h] Headers: 3     │   and press 'e' │
│   [b] Body: 45 bytes │   to edit       │
│                      │                 │
├──────────────────────┴─────────────────┤
│ Help                                   │
│ [Enter] Send    [e] Edit    [?] Help  │
│ [Tab] Next field [Esc] Back            │
└────────────────────────────────────────┘
```

### 功能特性
- **字段选择**:
  - `↑/↓` 或 `j/k`: 选择字段
  - `Tab`: 下一个字段

- **编辑模式**:
  - 按 `e` 或 Enter 编辑当前字段
  - 输入新值
  - Enter 保存, Esc 取消

- **发送请求**:
  - 在 Method 字段按 Enter
  - 或按 `r` 快速发送

- **帮助切换**:
  - `?` 显示/隐藏帮助

---

## TerminalView

### 描述
内嵌 PTY 终端，可在 mimic 内执行命令。

### 布局
```
┌─────────────────────────────────────────┐
│ Terminal [RUNNING]                      │
├─────────────────────────────────────────┤
│ $ curl -x http://localhost:8080 \      │
│   https://api.example.com/users         │
│ HTTP/1.1 200 OK                         │
│ Content-Type: application/json          │
│                                         │
│ {"users": [...]}                        │
│                                         │
│ $ █                                    │
└─────────────────────────────────────────┘
```

### 功能特性
- **启动/停止**:
  - `s`: 启动终端
  - `q` 或 `Ctrl+C`: 停止终端

- **状态显示**:
  - RUNNING (绿色)
  - STOPPED (红色)

- **滚动**:
  - `↑/↓`: 滚动历史输出

- **帮助**:
  - `?`: 显示/隐藏帮助面板

---

## 颜色方案

### 主色调
- **Cyan**: 标题、高亮、URL
- **Green**: GET、2xx 状态、成功状态
- **Yellow**: POST、3xx 状态、警告
- **Red**: DELETE、4xx 状态、错误
- **Magenta**: PATCH、5xx 状态
- **Blue**: PUT
- **White**: 普通文本
- **Gray**: 次要信息、占位符

### 样式修饰
- **BOLD**: 标题、选中项、强调
- **DIM**: 禁用项、次要信息
- **REVERSED**: 高亮选中
- **UNDERLINED**: 链接、重点

---

## 设计原则

1. **一致性**: 所有视图使用相同颜色方案和快捷键
2. **可见性**: 重要信息用醒目颜色
3. **可访问性**: 高对比度、清晰字体
4. **效率**: 最少击键完成常用操作
5. **直观**: 符合终端应用习惯 (vim 风格)

---

## 未来改进

- [ ] 添加颜色主题切换
- [ ] 自定义快捷键
- [ ] 视图布局自定义
- [ ] 搜索和过滤增强
- [ ] 导出功能
- [ ] 多语言支持
