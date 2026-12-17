# fetch-binaries.ps1 — download **pinned** FFmpeg/FFprobe builds for Windows
# and place them where Tauri's `externalBin` (sidecar) expects them:
#
#   src-tauri/binaries/ffmpeg-<triple>.exe
#   src-tauri/binaries/ffprobe-<triple>.exe
#
# Source: BtbN GPL builds (GitHub) at a **pinned release tag**, verified
# against a SHA256 checksum before anything is installed. BtbN publishes
# Windows builds for x64 only; on Windows ARM64 (aarch64) the x64 build runs
# through Windows' built-in x64 emulation, so the same artifact is used for
# both triples.
#
# **Re-validation of existing binaries**: sidecars left over from a previous
# run are NOT blindly reused. A per-target manifest
# (manifest-<triple>.sha256) is written right after a verified install and
# records the binary checksums plus the exact pin they came from. On every
# run the existing binaries are verified against that manifest; on ANY
# mismatch — missing manifest, modified or corrupt binary, or a pin that
# changed in this script — they are replaced by a fresh download that must
# itself pass the pinned archive checksum. If that download fails, the build
# aborts instead of packaging unverified files.
#
# Usage:  powershell -ExecutionPolicy Bypass -File scripts/fetch-binaries.ps1
#         [-Triple x86_64-pc-windows-msvc]
# Tests dot-source this file (`. scripts/fetch-binaries.ps1`) and stub
# `Invoke-DownloadWithBackoff` / `Assert-Sha256`; `Invoke-FetchBinariesMain`
# only runs automatically when executed directly.
param(
    [string]$Triple = $env:DROPSHRINK_TRIPLE
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

# --- Pinned artifact (see docs/ffmpeg-binaries.md for the bump guide) -------
$BtbnTag = "autobuild-2026-12-15-12-47"
$BtbnFile = "ffmpeg-N-129999-g28c10b376f-win64-gpl.zip"
$BtbnSha256 = "42a2eb5b633e469b5db993d4c75ab1d5434bf9d6f0dfbe8079d0f396208940af"

$RepoRoot = Split-Path -Parent $PSScriptRoot

function Resolve-TargetTriple {
    param([string]$InputTriple)
    if ($InputTriple) { return $InputTriple }
    if ($env:DROPSHRINK_TRIPLE) { return $env:DROPSHRINK_TRIPLE }
    switch ($env:PROCESSOR_ARCHITECTURE) {
        "ARM64" { return "aarch64-pc-windows-msvc" }
        default { return "x86_64-pc-windows-msvc" }
    }
}

function Get-Sha256 {
    param([string]$Path)
    (Get-FileHash -Path $Path -Algorithm SHA256).Hash.ToLower()
}

# Test-ExistingBinaries — check leftover sidecars against the manifest.
# Returns $true only when ALL of the following hold:
#   * the manifest exists and matches the CURRENT triple and pin,
#   * both binaries exist,
#   * the manifest contains exact, non-duplicate entries for both binaries,
#   * both binaries' SHA256 match the recorded ones.
function Test-ExistingBinaries {
    if (-not (Test-Path $Manifest)) { return $false }
    if (-not ((Test-Path $FfOut) -and (Test-Path $FpOut))) { return $false }
    $lines = @(Get-Content $Manifest)
    if (-not ($lines -contains "# triple=$Triple")) { return $false }
    if (-not ($lines -contains "# pin=$PinId")) { return $false }
    $entries = @($lines | Where-Object { $_ -notmatch '^#' -and $_ -match '\S' })
    if ($entries.Count -ne 2) { return $false }
    $expectedFiles = @(
        (Split-Path $FfOut -Leaf),
        (Split-Path $FpOut -Leaf)
    )
    $seenFiles = @()
    foreach ($line in $entries) {
        $parts = $line -split '  ', 2
        if ($parts.Count -ne 2) { return $false }
        $expected = $parts[0].ToLower()
        $file = $parts[1]
        if ($expectedFiles -cnotcontains $file) { return $false }
        if ($seenFiles -ccontains $file) { return $false }
        $seenFiles += $file
        $path = Join-Path $BinDir $file
        if (-not (Test-Path $path)) { return $false }
        if ((Get-Sha256 $path) -ne $expected) { return $false }
    }
    foreach ($req in $expectedFiles) {
        if ($seenFiles -cnotcontains $req) { return $false }
    }
    return $true
}

# Write-SidecarManifest — record the installed binaries' checksums + the pin
# they were produced from. Only ever called right after a verified install.
function Write-SidecarManifest {
    $lines = @(
        "# dropshrink-sidecar-manifest v1",
        "# triple=$Triple",
        "# pin=$PinId",
        "$(Get-Sha256 $FfOut)  $(Split-Path $FfOut -Leaf)",
        "$(Get-Sha256 $FpOut)  $(Split-Path $FpOut -Leaf)"
    )
    Set-Content -Path $Manifest -Value $lines -Encoding ASCII
    Write-Host "OK Manifest written: $Manifest"
}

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

function Invoke-FetchBinariesMain {
    param([string]$TargetTriple)

    $script:Triple = Resolve-TargetTriple -InputTriple $TargetTriple
    $script:BinDir = if ($env:DROPSHRINK_BIN_DIR) {
        $env:DROPSHRINK_BIN_DIR
    } else {
        Join-Path $RepoRoot "src-tauri\binaries"
    }
    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

    $script:FfOut = Join-Path $BinDir "ffmpeg-$Triple.exe"
    $script:FpOut = Join-Path $BinDir "ffprobe-$Triple.exe"
    $script:Manifest = Join-Path $BinDir "manifest-$Triple.sha256"
    $script:PinId = "BtbN/$BtbnTag/$BtbnFile"

    $Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("dropshrink-ffmpeg-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $Tmp | Out-Null

    try {
        # Never reuse unverified leftovers: anything on disk must match the
        # manifest written by a verified install of the CURRENT pin.
        if (Test-ExistingBinaries) {
            Write-Host "OK Sidecar binaries verified against the pinned manifest: $BinDir"
            return
        }
        if ((Test-Path $FfOut) -or (Test-Path $FpOut)) {
            Write-Host "WARNING Existing sidecar binaries failed verification (missing/stale manifest, modified or corrupt file) -"
            Write-Host "         replacing them with a freshly downloaded, checksum-verified install..."
        }

        $Url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/$BtbnTag/$BtbnFile"
        Write-Host ">> Downloading pinned BtbN FFmpeg ($BtbnTag) for Windows..."
        $Zip = Join-Path $Tmp "ff.zip"
        Invoke-DownloadWithBackoff -Uri $Url -OutFile $Zip
        Assert-Sha256 -File $Zip -Expected $BtbnSha256 -Label "win64-gpl.zip"

        Write-Host ">> Extracting..."
        Expand-Archive -Path $Zip -DestinationPath $Tmp -Force
        $BinFolder = Get-ChildItem -Path $Tmp -Directory -Filter "ffmpeg-*-win64-gpl" | Select-Object -First 1
        if (-not $BinFolder) {
            throw "Archive did not contain expected ffmpeg-*-win64-gpl directory."
        }

        Copy-Item (Join-Path $BinFolder.FullName "bin\ffmpeg.exe") $FfOut -Force
        Copy-Item (Join-Path $BinFolder.FullName "bin\ffprobe.exe") $FpOut -Force

        Write-Host "OK Installed: $FfOut"
        Write-Host "OK Installed: $FpOut"

        # Only a verified install may record a manifest.
        Write-SidecarManifest
        Write-Host "Done."
    }
    finally {
        Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
    }
}

if ($MyInvocation.InvocationName -ne '.') {
    Invoke-FetchBinariesMain -TargetTriple $Triple
}
