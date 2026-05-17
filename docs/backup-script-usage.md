# 备份脚本使用说明

## 文件位置

`C:\_Code\RustCode\MimicProxy\backup-src.ps1`

## 功能

备份 `src` 文件夹到 `bak` 目录，备份文件夹命名为 `src-bak-YYYYMMDD_HHMMSS`。

## 使用方法

### 方法 1：在 PowerShell 中直接运行

```powershell
cd C:\_Code\RustCode\MimicProxy
.\backup-src.ps1
```

### 方法 2：绕过执行策略运行

```powershell
powershell -ExecutionPolicy Bypass -File C:\_Code\RustCode\MimicProxy\backup-src.ps1
```

## 输出示例

```
Backing up src directory...
Source: C:\_Code\RustCode\MimicProxy\src
Target: C:\_Code\RustCode\MimicProxy\bak\src-bak-20260512_013832

Backup successful!
  Location: C:\_Code\RustCode\MimicProxy\bak\src-bak-20260512_013832
  Timestamp: 20260512_013832
  Size: 0.46 MB
  Files: 58
  Directories: 15
```

## 特性

1. **时间戳命名**：自动使用 `YYYYMMDD_HHMMSS` 格式命名备份文件夹
2. **快速复制**：使用 Robocopy 进行快速可靠的文件复制
3. **排除不必要文件**：
   - 排除 `target` 目录（编译输出）
   - 排除 `*.rs.bk` 备份文件
4. **统计信息**：显示备份大小、文件数量、目录数量
5. **错误处理**：如果备份失败会显示错误信息并退出

## 备份位置

所有备份存储在：`C:\_Code\RustCode\MimicProxy\bak\`

示例：
- `bak\src-bak-20260512_013832`
- `bak\src-bak-20260512_140500`
- `bak\src-bak-20260512_153020`

## 查看所有备份

```powershell
Get-ChildItem C:\_Code\RustCode\MimicProxy\bak | Sort-Object LastWriteTime -Descending
```

## 清理旧备份（可选）

```powershell
# 删除 7 天前的备份
Get-ChildItem C:\_Code\RustCode\MimicProxy\bak -Directory |
  Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-7) } |
  Remove-Item -Recurse -Force
```

## 注意事项

1. 确保 `src` 目录存在
2. 确保 `bak` 目录可写
3. 备份会覆盖同名的旧备份（虽然时间戳几乎不会重复）
4. 建议在重大修改前运行此脚本
