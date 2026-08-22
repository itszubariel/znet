# znet installer for Windows (Run PowerShell as Administrator)

$ErrorActionPreference = "Stop"

Write-Host "znet installer for Windows" -ForegroundColor Cyan
Write-Host "========================"

$scriptDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)

if (-not (Get-Command rustc -ErrorAction SilentlyContinue)) {
    Write-Host "Installing Rust..."
    Invoke-WebRequest -Uri "https://win.rustup.rs/x86_64" -OutFile "$env:TEMP\rustup-init.exe"
    & "$env:TEMP\rustup-init.exe" -y
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

if (-not (Get-Command wasm-pack -ErrorAction SilentlyContinue)) {
    Write-Host "Installing wasm-pack..."
    cargo install wasm-pack
}

Write-Host "NOTE: Npcap required for scanning. https://npcap.com" -ForegroundColor Yellow

Set-Location $scriptDir

Write-Host "Building WASM frontend..."
wasm-pack build --target web --out-dir dist frontend/
Copy-Item "frontend\style.css" "frontend\dist\style.css"

Write-Host "Building backend..."
cargo build --release

$installDir = Join-Path $env:LOCALAPPDATA "znet"
New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Copy-Item "target\release\znet.exe" "$installDir\znet.exe"

$currentPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($currentPath -notlike "*$installDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$installDir;$currentPath", "User")
}

Write-Host ""
Write-Host "Done.  znet.exe scan  or  znet.exe serve" -ForegroundColor Green
