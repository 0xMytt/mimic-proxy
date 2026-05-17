#!/usr/bin/env pwsh
# mimic Check Script
# 检查代码错误和警告

param(
    [Parameter(Position = 0)]
    [string]$CargoArgs = ""
)

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ProjectRoot = Split-Path -Parent $ScriptDir
Set-Location $ProjectRoot

Write-Host "`n╔════════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
Write-Host "║                    mimic - Check Script                      ║" -ForegroundColor Cyan
Write-Host "╚════════════════════════════════════════════════════════════╝" -ForegroundColor Cyan

Write-Host "`n==> Checking code..." -ForegroundColor Cyan

$args = @("check")
if ($CargoArgs) { $args += $CargoArgs.Split(" ") }

$output = & cargo @args 2>&1
$output | Out-Host

if ($LASTEXITCODE -eq 0) {
    $warnings = ($output | Select-String "warning:" | Measure-Object).Count
    Write-Host "`n╔════════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
    Write-Host "║                    CHECK SUCCESSFUL ✓                       ║" -ForegroundColor Green
    Write-Host "╚════════════════════════════════════════════════════════════╝" -ForegroundColor Cyan
    Write-Host "`nWarnings: $warnings" -ForegroundColor Yellow
    exit 0
} else {
    Write-Host "`n╔════════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
    Write-Host "║                      CHECK FAILED ✗                       ║" -ForegroundColor Red
    Write-Host "╚════════════════════════════════════════════════════════════╝" -ForegroundColor Cyan
    exit 1
}
