# fetch-binaries.ps1 — download **pinned** FFmpeg/FFprobe builds for Windows
# and place them where Tauri's `externalBin` (sidecar) expects them:
#
#   src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe
#   src-tauri/binaries/ffprobe-x86_64-pc-windows-msvc.exe
#
# Source: BtbN GPL builds (GitHub) at a **pinned release tag**, verified
# against a SHA256 checksum before anything is installed. BtbN publishes
# Windows builds for x64 only; on Windows ARM64 (aarch64) the x64 build runs
# through Windows' built-in x64 emulation, so the same artifact is used for
# both triples.
#
# Usage:  powershell -ExecutionPolicy Bypass -File scripts/fetch-binaries.ps1
#         [-Triple x86_64-pc-windows-msvc]
param(
    [string]$Triple = $env:DROPSHRINK_TRIPLE
)

$ErrorActionPreference = "Stop"

# --- Pinned artifact (see docs/ffmpeg-binaries.md for the bump guide) -------
$BtbnTag = "autobuild-2026-12-15-12-47"
$BtbnFile = "ffmpeg-N-129999-g28c10b376f-win64-gpl.zip"
$BtbnSha256 = "42a2eb5b633e469b5db993d4c75ab1d5434bf9d6f0dfbe8079d0f396208940af"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$BinDir = Join-Path $RepoRoot "src-tauri\binaries"
New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

if (-not $Triple) {
    $arch = $env:PROCESSOR_ARCHITECTURE
    $Triple = switch ($arch) {
        "ARM64" { "aarch64-pc-windows-msvc" }
        default { "x86_64-pc-windows-msvc" }
    }
}

$FfOut = Join-Path $BinDir "ffmpeg-$Triple.exe"
$FpOut = Join-Path $BinDir "ffprobe-$Triple.exe"

if ((Test-Path $FfOut) -and (Test-Path $FpOut)) {
    Write-Host "OK Sidecar binaries already present: $BinDir"
    exit 0
}

$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("dropshrink-ffmpeg-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $Tmp | Out-Null

function Invoke-DownloadWithBackoff {
    param([string]$Uri, [string]$OutFile)

    # Retries transient failures (HTTP 429/5xx, connection resets) with an
    # exponential backoff so a temporary upstream hiccup cannot fail a build.
    $attempts = 6
    $delaySec = 3
    for ($i = 1; $i -le $attempts; $i++) {
        try {
            Invoke-WebRequest -Uri $Uri -OutFile $OutFile `
                -MaximumRedirection 5 -TimeoutSec 900 -UseBasicParsing
            if ((Get-Item $OutFile).Length -gt 0) { return }
            Write-Host "  ! Attempt $i/${attempts}: empty response for $Uri"
        }
        catch {
            Write-Host ("  ! Attempt $i/${attempts} failed for ${Uri}: " + $_.Exception.Message)
        }
        if ($i -lt $attempts) {
            Write-Host "  -> retrying in ${delaySec}s..."
            Start-Sleep -Seconds $delaySec
            $delaySec = $delaySec * 2
        }
    }
    throw "Download failed after $attempts attempts: $Uri. If this persists, check the pinned URL in scripts/fetch-binaries.ps1 (may need a deliberate bump)."
}

function Assert-Sha256 {
    param([string]$File, [string]$Expected, [string]$Label)

    $actual = (Get-FileHash -Path $File -Algorithm SHA256).Hash.ToLower()
    if ($actual -ne $Expected.ToLower()) {
        throw (@"
SHA256 mismatch for $Label
  expected: $Expected
  actual:   $actual
Refusing to install an artifact that does not match the pinned checksum.
If the upstream file legitimately changed, update the pin (URL + SHA256)
in scripts/fetch-binaries.ps1 deliberately.
"@)
    }
    Write-Host "OK SHA256 verified: $Label"
}

try {
    $Url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/$BtbnTag/$BtbnFile"
    Write-Host ">> Downloading pinned BtbN FFmpeg ($BtbnTag) for Windows..."
    $Zip = Join-Path $Tmp "ff.zip"
    Invoke-DownloadWithBackoff -Uri $Url -OutFile $Zip
    Assert-Sha256 -File $Zip -Expected $BtbnSha256 -Label "win64-gpl.zip"

    Write-Host ">> Extracting..."
    Expand-Archive -Path $Zip -DestinationPath $Tmp -Force
    $BinFolder = Get-ChildItem -Path $Tmp -Directory -Filter "ffmpeg-*-win64-gpl" | Select-Object -First 1

    Copy-Item (Join-Path $BinFolder.FullName "bin\ffmpeg.exe") $FfOut -Force
    Copy-Item (Join-Path $BinFolder.FullName "bin\ffprobe.exe") $FpOut -Force

    Write-Host "OK Installed: $FfOut"
    Write-Host "OK Installed: $FpOut"
}
finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}

Write-Host "Done."
