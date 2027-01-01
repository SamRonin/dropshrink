# build-desktop-ffmpeg.ps1 — build minimal, pinned, SHA-256 verified FFmpeg
# and FFprobe sidecars for Windows (x64 or ARM64) using MSYS2, reusing the exact
# same two-profile configuration & pin hashes as scripts/build-desktop-ffmpeg.sh.
#
# Usage: pwsh -File scripts/build-desktop-ffmpeg.ps1 -Triple x86_64-pc-windows-msvc
param(
    [string]$Triple = "x86_64-pc-windows-msvc",
    [ValidateSet("static", "shared")]
    [string]$LinkMode = "static",
    [switch]$CompareLinks
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ShScript = Join-Path $PSScriptRoot "build-desktop-ffmpeg.sh"
if (-not (Test-Path $ShScript)) {
    throw "Missing build script: $ShScript"
}

$BashCandidates = @()
if ($env:MSYS2_ROOT) {
    $BashCandidates += (Join-Path $env:MSYS2_ROOT "usr\bin\bash.exe")
}
$BashCandidates += @(
    "C:\msys64\usr\bin\bash.exe",
    "D:\msys64\usr\bin\bash.exe"
)
$MsysBash = $BashCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $MsysBash) {
    throw "MSYS2 bash.exe not found. Install MSYS2 (e.g. msys2/setup-msys2@v2 in CI) with mingw-w64/clangarm64 toolchain."
}

$MsysSystem = if ($Triple -like "aarch64*") { "CLANGARM64" } else { "MINGW64" }
$env:MSYSTEM = $MsysSystem
$env:CHERE_INVOKING = "1"
$env:DROPSHRINK_BIN_DIR = (& $MsysBash -lc "cygpath -u '$((Join-Path $RepoRoot 'src-tauri\binaries').Replace('\','/'))'").Trim()

$Extra = ""
if ($CompareLinks) { $Extra = "--compare-links" }
$UnixScript = (& $MsysBash -lc "cygpath -u '$($ShScript.Replace('\','/'))'").Trim()

Write-Host ">> Building minimal Windows FFmpeg/FFprobe ($Triple, $MsysSystem, $LinkMode)..."
& $MsysBash -lc "bash '$UnixScript' '$Triple' --link-mode '$LinkMode' $Extra"
if ($LASTEXITCODE -ne 0) {
    throw "build-desktop-ffmpeg.sh failed inside MSYS2 ($MsysSystem) with exit code $LASTEXITCODE"
}

$FfOut = Join-Path $RepoRoot "src-tauri\binaries\ffmpeg-$Triple.exe"
$FpOut = Join-Path $RepoRoot "src-tauri\binaries\ffprobe-$Triple.exe"
if (-not (Test-Path $FfOut) -or -not (Test-Path $FpOut)) {
    throw "Expected sidecars not produced: $FfOut / $FpOut"
}
Write-Host "OK Built minimal Windows sidecars: $FfOut, $FpOut"
