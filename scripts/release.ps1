#!/usr/bin/env pwsh
# mimic Release Build Script
# 构建优化后的 Release 版本

param(
    [Parameter(Position = 0)]
    [string]$CargoArgs = ""
)

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ProjectRoot = Split-Path -Parent $ScriptDir
Set-Location $ProjectRoot

Write-Host "`n╔════════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
Write-Host "║                  mimic - Release Build                      ║" -ForegroundColor Cyan
Write-Host "╚════════════════════════════════════════════════════════════╝" -ForegroundColor Cyan

Write-Host "`n==> Building Release version..." -ForegroundColor Cyan

$args = @("build", "--release")
if ($CargoArgs) { $args += $CargoArgs.Split(" ") }

$output = & cargo @args 2>&1
$output | Out-Host

if ($LASTEXITCODE -eq 0) {
    $warnings = ($output | Select-String "warning:" | Measure-Object).Count
    $exePath = "target\release\mimic.exe"

    Write-Host "`n╔════════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
    Write-Host "║                    BUILD SUCCESSFUL ✓                       ║" -ForegroundColor Green
    Write-Host "╚════════════════════════════════════════════════════════════╝" -ForegroundColor Cyan

    Write-Host "`nBuild Summary:" -ForegroundColor Yellow
    Write-Host "  Warnings:  $warnings" -ForegroundColor White
    Write-Host "  Executable: $exePath" -ForegroundColor Cyan

    if (Test-Path $exePath) {
        $exeSize = (Get-Item $exePath).Length / 1KB
        Write-Host "  Size:       $($exeSize.ToString('0.00')) KB" -ForegroundColor White
    }

    Write-Host "`nQuick start:" -ForegroundColor Yellow
    Write-Host "  .\scripts\run.ps1          # Run the application" -ForegroundColor White
    Write-Host "  .\target\release\mimic.exe  # Run directly" -ForegroundColor Gray
    Write-Host ""
    exit 0
} else {
    Write-Host "`n╔════════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
    Write-Host "║                      BUILD FAILED ✗                       ║" -ForegroundColor Red
    Write-Host "╚════════════════════════════════════════════════════════════╝" -ForegroundColor Cyan
    exit 1
}
