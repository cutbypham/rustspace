param(
    [string]$RepoPath = "C:\Users\master\repos\rustspace",
    [string]$PatchPath = "",
    [switch]$OpenUI
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $RepoPath)) {
    throw "Repository not found at: $RepoPath"
}

Push-Location $RepoPath
try {
    if ($PatchPath -ne "") {
        $resolvedPatch = Resolve-Path $PatchPath
        Write-Host "Applying patch $resolvedPatch..." -ForegroundColor Cyan
        git apply --check $resolvedPatch
        git apply $resolvedPatch
    }

    Write-Host "Formatting, testing, and building RustSpace..." -ForegroundColor Cyan
    cargo fmt --all
    cargo test
    cargo check --target x86_64-pc-windows-msvc
    cargo build --release --target x86_64-pc-windows-msvc --target-dir target\fixed-ui

    $builtExe = Join-Path $RepoPath "target\fixed-ui\x86_64-pc-windows-msvc\release\rustspace.exe"
    if (-not (Test-Path $builtExe)) {
        throw "Build succeeded, but binary not found at: $builtExe"
    }

    $installDir = Join-Path $env:LOCALAPPDATA "Programs\RustSpace"
    $installExe = Join-Path $installDir "rustspace.exe"

    $running = Get-Process -Name "rustspace" -ErrorAction SilentlyContinue
    if ($running) {
        Write-Host "Stopping running RustSpace process(es)..." -ForegroundColor Yellow
        $running | Stop-Process -Force
        Start-Sleep -Milliseconds 500
    }

    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
    Copy-Item -Path $builtExe -Destination $installExe -Force

    $launchArgs = if ($OpenUI) { @() } else { @("--background") }
    Write-Host "Starting installed RustSpace..." -ForegroundColor Green
    if ($launchArgs.Count -gt 0) {
        Start-Process -FilePath $installExe -ArgumentList $launchArgs
    } else {
        Start-Process -FilePath $installExe
    }

    $version = (Get-Item $installExe).VersionInfo.ProductVersion
    Write-Host "Installed RustSpace $version to $installExe (APPDATA config preserved)." -ForegroundColor Green
}
finally {
    Pop-Location
}
