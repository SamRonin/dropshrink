# smoke-test-app.ps1 — end-to-end smoke test of a real built/installed
# DropShrink desktop binary on Windows.
#
# Launches the REAL packaged Windows executable (WebView2 UI + Tauri IPC +
# worker queue + bundled FFmpeg/FFprobe sidecars) with a compressible video and
# image passed on the command line, waits for the UI to mount and drive
# compression to completion, and verifies both outputs with ffprobe.

param(
    [Parameter(Mandatory = $true)][string]$AppBinary,
    [Parameter(Mandatory = $true)][string]$FfmpegBin,
    [Parameter(Mandatory = $true)][string]$FfprobeBin
)

$ErrorActionPreference = "Stop"

foreach ($bin in @($AppBinary, $FfmpegBin, $FfprobeBin)) {
    if (-not (Test-Path $bin)) {
        throw "Required binary does not exist: $bin"
    }
}

$SmokeDir = Join-Path ([System.IO.Path]::GetTempPath()) ("dropshrink-smoke-" + [guid]::NewGuid().ToString("N"))
$MediaDir = Join-Path $SmokeDir "media"
New-Item -ItemType Directory -Force -Path $MediaDir | Out-Null

$VideoIn = Join-Path $MediaDir "sample.mp4"
$ImageIn = Join-Path $MediaDir "sample.png"
$AppDirOut = Join-Path (Split-Path -Parent $AppBinary) "DropShrink"
$DownloadsOut = Join-Path ([Environment]::GetFolderPath("UserProfile")) "Downloads\DropShrink"
$CandidateDirs = @($AppDirOut, $DownloadsOut)
$VideoOut = ""
$ImageOut = ""
$FoundDir = ""
$OutLog = Join-Path $SmokeDir "app-out.log"
$ErrLog = Join-Path $SmokeDir "app-err.log"

foreach ($cand in $CandidateDirs) {
    Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $cand "ds-sample.mp4"), (Join-Path $cand "ds-sample.jpg"), (Join-Path $cand "ds-sample.webp")
}

$proc = $null
try {
    Write-Host "-> Generating real test media with $FfmpegBin..."
    & $FfmpegBin -hide_banner -loglevel error -y `
        -f lavfi -i "testsrc=size=1280x720:rate=30" -t 1.5 `
        -c:v libx264 -preset ultrafast -crf 8 -pix_fmt yuv420p `
        $VideoIn
    if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed generating sample.mp4" }

    & $FfmpegBin -hide_banner -loglevel error -y `
        -f lavfi -i "testsrc=size=1280x720:rate=30" -frames:v 1 `
        -compression_level 0 `
        $ImageIn
    if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed generating sample.png" }

    Write-Host "-> Launching installed DropShrink executable: $AppBinary"
    $env:DROPSHRINK_SMOKE_AUTOSTART = "1"
    $proc = Start-Process -PassThru -FilePath $AppBinary `
        -ArgumentList @("`"$VideoIn`"", "`"$ImageIn`"") `
        -RedirectStandardOutput $OutLog `
        -RedirectStandardError $ErrLog

    $deadline = (Get-Date).AddSeconds(90)
    $finished = $false
    while ((Get-Date) -lt $deadline) {
        if ($proc.HasExited) {
            $stderr = if (Test-Path $ErrLog) { Get-Content $ErrLog -Raw } else { "" }
            throw "DropShrink exited prematurely (code $($proc.ExitCode)). Stderr: $stderr"
        }
        foreach ($cand in $CandidateDirs) {
            if (-not (Test-Path $cand)) { continue }
            $parts = @(Get-ChildItem -Path $cand -Filter "*.part-*" -ErrorAction SilentlyContinue)
            $vo = Join-Path $cand "ds-sample.mp4"
            $ioWebp = Join-Path $cand "ds-sample.webp"
            $ioJpg = Join-Path $cand "ds-sample.jpg"
            $io = if ((Test-Path $ioWebp) -and ((Get-Item $ioWebp).Length -gt 0)) { $ioWebp } else { $ioJpg }
            $vOk = (Test-Path $vo) -and ((Get-Item $vo).Length -gt 0)
            $iOk = (Test-Path $io) -and ((Get-Item $io).Length -gt 0)
            if ($vOk -and $iOk -and ($parts.Count -eq 0)) {
                $FoundDir = $cand
                $VideoOut = $vo
                $ImageOut = $io
                $finished = $true
                break
            }
        }
        if ($finished) { break }
        Start-Sleep -Milliseconds 500
    }

    if (-not $finished) {
        $files = Get-ChildItem -Path $MediaDir | Format-Table Name, Length | Out-String
        $stderr = if (Test-Path $ErrLog) { Get-Content $ErrLog -Raw } else { "" }
        throw "Timed out waiting for packaged DropShrink UI + worker to compress test files.`nFiles:`n$files`nStderr:`n$stderr"
    }

    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    $proc = $null

    $vInSize = (Get-Item $VideoIn).Length
    $vOutSize = (Get-Item $VideoOut).Length
    $iInSize = (Get-Item $ImageIn).Length
    $iOutSize = (Get-Item $ImageOut).Length

    if ($vOutSize -ge $vInSize) {
        throw "Compressed video ($vOutSize B) is not smaller than input ($vInSize B)"
    }
    if ($iOutSize -ge $iInSize) {
        throw "Compressed image ($iOutSize B) is not smaller than input ($iInSize B)"
    }

    $vProbe = (& $FfprobeBin -v error -select_streams v:0 -show_entries stream=codec_name,width,height -of csv=p=0 $VideoOut).Trim()
    if ($LASTEXITCODE -ne 0 -or -not $vProbe.StartsWith("h264,")) {
        throw "Unexpected video probe output: $vProbe"
    }

    $iProbe = (& $FfprobeBin -v error -select_streams v:0 -show_entries stream=codec_name,width,height -of csv=p=0 $ImageOut).Trim()
    if ($LASTEXITCODE -ne 0 -or (-not $iProbe.StartsWith("webp,") -and -not $iProbe.StartsWith("mjpeg,"))) {
        throw "Unexpected image probe output: $iProbe"
    }

    Write-Host "OK Packaged Windows smoke test passed (output dir: $FoundDir):"
    Write-Host "  video: $vInSize B -> $vOutSize B ($vProbe)"
    Write-Host "  image: $iInSize B -> $iOutSize B ($iProbe)"
    Remove-Item -Force -ErrorAction SilentlyContinue $VideoOut, $ImageOut
}
finally {
    if ($proc -and -not $proc.HasExited) {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    }
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $SmokeDir -ErrorAction SilentlyContinue
}
