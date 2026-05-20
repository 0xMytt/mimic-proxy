# Build Scripts Usage

mimic 提供了多个便捷的构建脚本。

## Location
```
/scripts/
├── backup-src.ps1  # 备份 src 目录
├── build.ps1      # 统一构建脚本（支持所有操作）
├── check.ps1      # 检查代码
├── release.ps1    # 构建 Release 版本（包含图标）
└── run.ps1        # 运行程序
```

## 快速开始

### 1. 检查代码
```powershell
.\scripts\check.ps1
```

### 2. 构建 Release 版本（自动包含图标）
```powershell
.\scripts\release.ps1
```

### 3. 运行程序
```powershell
.\scripts\run.ps1
# 或直接运行
.\target\release\mimic.exe
```

## 脚本说明

### check.ps1
检查代码错误和警告，不生成可执行文件。

### release.ps1
构建优化后的 Release 版本，自动嵌入：
- 自定义图标 (resources/chest.ico)
- 版本信息
- Windows 清单

### run.ps1
构建并运行程序（Debug 模式）。

### build.ps1 (统一脚本)
支持所有构建操作的统一脚本。

```powershell
.\scripts\build.ps1 [Target] [CargoArgs]

# Targets
All       # 完整构建流程
Check     # 检查代码
Debug     # 构建 Debug 版本
Release   # 构建 Release 版本
Clean     # 清理构建产物
Test      # 运行测试
Run       # 运行程序
```

## 图标配置

图标通过 `build.rs` 自动嵌入到 Windows 可执行文件中：

- **图标文件**: `resources/chest.ico`
- **清单文件**: `resources/manifest.xml`
- **配置脚本**: `build.rs`

每次运行 `.\scripts\release.ps1` 或 `cargo build --release` 时，图标会自动嵌入。

## 常见工作流

```powershell
# 开发调试
.\scripts\check.ps1
.\scripts\run.ps1

# 发布构建
.\scripts\release.ps1
.\target\release\mimic.exe
```

## 退出代码

- `0` - 成功
- `1` - 失败
