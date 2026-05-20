# Backup src folder script
# Usage: .\backup-src.ps1

# Get project root directory (script directory)
$scriptPath = $MyInvocation.MyCommand.Path
$projectRoot = Split-Path -Parent $scriptPath

# Define paths
$srcDir = Join-Path $projectRoot "src"
$bakDir = Join-Path $projectRoot "bak"

# Generate timestamp (YYYYMMDD_HHMMSS)
$timestamp = Get-Date -Format "yyyyMMdd_HHmmss"
$backupDirName = "src-bak-$timestamp"
$backupPath = Join-Path $bakDir $backupDirName

# Check if src directory exists
if (-not (Test-Path $srcDir)) {
    Write-Error "Error: src directory does not exist at $srcDir"
    exit 1
}

# Create bak directory if it doesn't exist
if (-not (Test-Path $bakDir)) {
    New-Item -ItemType Directory -Path $bakDir -Force | Out-Null
    Write-Host "Created backup directory: $bakDir" -ForegroundColor Green
}

# Copy src folder to bak directory
Write-Host "Backing up src directory..." -ForegroundColor Yellow
Write-Host "Source: $srcDir" -ForegroundColor Cyan
Write-Host "Target: $backupPath" -ForegroundColor Cyan

try {
    # Use Robocopy for fast copy (faster and more reliable than Copy-Item)
    $robocopyArgs = @(
        $srcDir,
        $backupPath,
        "/E",           # Copy subdirectories, including empty ones
        "/XD", "target", # Exclude target directory
        "/XF", "*.rs.bk", # Exclude backup files
        "/NFL",         # No file list
        "/NDL",         # No directory list
        "/NJH",         # No job header
        "/NJS",         # No job summary
        "/NC",          # No file class
        "/NS",          # No file size
        "/NP"           # No progress
    )

    $result = & robocopy @robocopyArgs

    # Robocopy exit codes: 0=success, 1=files copied, 8=error
    if ($result -gt 7) {
        Write-Error "Backup failed, Robocopy exit code: $result"
        exit 1
    }

    Write-Host ""
    Write-Host "Backup successful!" -ForegroundColor Green
    Write-Host "  Location: $backupPath" -ForegroundColor Cyan
    Write-Host "  Timestamp: $timestamp" -ForegroundColor Gray

    # Show backup size
    $backupSize = (Get-ChildItem $backupPath -Recurse -File | Measure-Object -Property Length -Sum).Sum
    $backupSizeMB = [math]::Round($backupSize / 1MB, 2)
    Write-Host "  Size: $backupSizeMB MB" -ForegroundColor Gray

    # Count files and directories
    $fileCount = (Get-ChildItem $backupPath -Recurse -File).Count
    $dirCount = (Get-ChildItem $backupPath -Recurse -Directory).Count
    Write-Host "  Files: $fileCount" -ForegroundColor Gray
    Write-Host "  Directories: $dirCount" -ForegroundColor Gray

} catch {
    Write-Error "Backup error: $_"
    exit 1
}
