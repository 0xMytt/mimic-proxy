#!/usr/bin/env pwsh
# mimic Run Script
# 构建并运行程序

param(
    [Parameter(Position = 0)]
    [string]$CargoArgs = ""
)

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ProjectRoot = Split-Path -Parent $ScriptDir
Set-Location $ProjectRoot

Write-Host "`n╔════════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
Write-Host "║                      mimic - Run                           ║" -ForegroundColor Cyan
Write-Host "╚════════════════════════════════════════════════════════════╝" -ForegroundColor Cyan

Write-Host "`n==> Starting mimic..." -ForegroundColor Cyan
Write-Host ""

$args = @("run")
if ($CargoArgs) { $args += $CargoArgs.Split(" ") }

& cargo @args
exit $LASTEXITCODE
