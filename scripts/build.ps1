#!/usr/bin/env pwsh
# mimic Build Script
# PowerShell build script for mimic HTTP proxy tool

param(
    [Parameter(Position = 0)]
    [ValidateSet("Debug", "Release", "Check", "Clean", "Test", "Run", "All")]
    [string]$Target = "All",

    [Parameter(Position = 1)]
    [string]$CargoArgs = ""
)

# 颜色输出函数
function Write-ColorOutput {
    param(
        [string]$Message,
        [string]$Color = "White"
    )
    Write-Host $Message -ForegroundColor $Color
}

function Write-Step {
    param([string]$Message)
    Write-ColorOutput "`n==> $Message" "Cyan"
}

function Write-Success {
    param([string]$Message)
    Write-ColorOutput "✓ $Message" "Green"
}

function Write-Error {
    param([string]$Message)
    Write-ColorOutput "✗ $Message" "Red"
}

function Write-Info {
    param([string]$Message)
    Write-ColorOutput "  $Message" "Gray"
}

# 获取脚本目录
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ProjectRoot = Split-Path -Parent $ScriptDir

# 设置项目目录
Set-Location $ProjectRoot

# 显示构建信息
Write-ColorOutput "`n╔════════════════════════════════════════════════════════════╗" "Cyan"
Write-ColorOutput "║          mimic - HTTP Proxy TUI Tool Build Script          ║" "Cyan"
Write-ColorOutput "╚════════════════════════════════════════════════════════════╝" "Cyan"
Write-ColorOutput "Target: $Target" "Yellow"

# 清理函数
function Build-Clean {
    Write-Step "Cleaning build artifacts..."

    cargo clean 2>&1 | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-Success "Clean completed"
    } else {
        Write-Error "Clean failed"
        return $false
    }
    return $true
}

# 检查函数
function Build-Check {
    Write-Step "Checking code..."

    $args = @("check")
    if ($CargoArgs) { $args += $CargoArgs.Split(" ") }

    $output = & cargo @args 2>&1
    $output | Out-Host
    if ($LASTEXITCODE -eq 0) {
        $warnings = ($output | Select-String "warning:" | Measure-Object).Count
        Write-Success "Check passed with $warnings warnings"
        return $true
    } else {
        Write-Error "Check failed"
        return $false
    }
}

# 构建 Debug 版本
function Build-Debug {
    Write-Step "Building Debug version..."

    $args = @("build")
    if ($CargoArgs) { $args += $CargoArgs.Split(" ") }

    $output = & cargo @args 2>&1
    $output | Out-Host
    if ($LASTEXITCODE -eq 0) {
        $warnings = ($output | Select-String "warning:" | Measure-Object).Count
        Write-Success "Debug build completed with $warnings warnings"
        Write-Info "Executable: target/debug/mimic.exe"
        return $true
    } else {
        Write-Error "Debug build failed"
        return $false
    }
}

# 构建 Release 版本
function Build-Release {
    Write-Step "Building Release version..."

    $args = @("build", "--release")
    if ($CargoArgs) { $args += $CargoArgs.Split(" ") }

    $output = & cargo @args 2>&1
    $output | Out-Host
    if ($LASTEXITCODE -eq 0) {
        $warnings = ($output | Select-String "warning:" | Measure-Object).Count
        Write-Success "Release build completed with $warnings warnings"
        Write-Info "Executable: target/release/mimic.exe"

        # 显示文件大小
        $exeSize = (Get-Item "target/release/mimic.exe" -ErrorAction SilentlyContinue).Length / 1KB
        Write-Info "Size: $($exeSize.ToString('0.00')) KB"
        return $true
    } else {
        Write-Error "Release build failed"
        return $false
    }
}

# 测试函数
function Build-Test {
    Write-Step "Running tests..."

    $args = @("test")
    if ($CargoArgs) { $args += $CargoArgs.Split(" ") }

    $output = & cargo @args 2>&1
    $output | Out-Host
    if ($LASTEXITCODE -eq 0) {
        Write-Success "Tests passed"
        return $true
    } else {
        Write-Error "Tests failed"
        return $false
    }
}

# 运行函数
function Build-Run {
    Write-Step "Running mimic..."

    cargo run $CargoArgs
    return $?
}

# 全部构建
function Build-All {
    Write-Step "Running full build pipeline..."

    $success = $true

    # 1. Check
    if (-not (Build-Check)) { $success = $false }

    # 2. Build Release
    if ($success) {
        if (-not (Build-Release)) { $success = $false }
    }

    # 3. Build examples
    if ($success) {
        Write-Step "Building examples..."
        cargo build --examples $CargoArgs 2>&1 | Out-Null
        if ($LASTEXITCODE -eq 0) {
            Write-Success "Examples built"
        } else {
            Write-Error "Examples build failed"
            $success = $false
        }
    }

    # 4. Verify icon (Windows only)
    if ($success -and $IsWindows) {
        Write-Step "Verifying icon..."
        & pwsh -File (Join-Path $ScriptDir "verify_icon.ps1") 2>&1 | Out-Null
    }

    return $success
}

# 显示构建结果
function Show-BuildResult {
    param([bool]$Success)

    Write-ColorOutput "`n╔════════════════════════════════════════════════════════════╗" "Cyan"
    if ($Success) {
        Write-ColorOutput "║                    BUILD SUCCESSFUL ✓                       ║" "Green"
    } else {
        Write-ColorOutput "║                      BUILD FAILED ✗                       ║" "Red"
    }
    Write-ColorOutput "╚════════════════════════════════════════════════════════════╝" "Cyan"

    if ($Success) {
        Write-ColorOutput "`nQuick start:" "Cyan"
        Write-ColorOutput "  Run Release:  .\target\release\mimic.exe" "White"
        Write-ColorOutput "  Run Debug:    .\target\debug\mimic.exe" "Gray"
        Write-ColorOutput "  Preview views: cargo run --example preview_views" "Gray"
    }
}

# 主逻辑
$success = $true

switch ($Target) {
    "Clean" {
        $success = Build-Clean
    }
    "Check" {
        $success = Build-Check
    }
    "Debug" {
        $success = Build-Debug
    }
    "Release" {
        $success = Build-Release
    }
    "Test" {
        $success = Build-Test
    }
    "Run" {
        $success = Build-Run
    }
    "All" {
        $success = Build-All
    }
}

Show-BuildResult -Success $success

exit $(if ($success) { 0 } else { 1 })
