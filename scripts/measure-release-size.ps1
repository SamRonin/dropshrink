# measure-release-size.ps1 — record exact Windows component & installer sizes.
param(
    [Parameter(Mandatory = $true)][string]$Label,
    [string]$FfmpegBin = "",
    [string]$FfprobeBin = "",
    [string]$AppBin = "",
    [string]$DistDir = "dist",
    [string]$BundleDir = ""
)

$ErrorActionPreference = "SilentlyContinue"

function Get-Bytes([string]$Path) {
    if (-not $Path -or -not (Test-Path $Path)) { return 0 }
    $item = Get-Item $Path
    if ($item.PSIsContainer) {
        return ((Get-ChildItem $Path -Recurse -File | Measure-Object -Property Length -Sum).Sum)
    }
    return $item.Length
}

function Format-MiB([double]$Bytes) {
    return ("{0:N2} MiB ({1} B)" -f ($Bytes / 1048576.0), [long]$Bytes)
}

$lines = @(
    "### Size Report — $Label",
    "",
    "| Component | Measured Size |",
    "| --- | --- |",
    "| FFmpeg | $(Format-MiB (Get-Bytes $FfmpegBin)) |",
    "| FFprobe | $(Format-MiB (Get-Bytes $FfprobeBin)) |",
    "| App binary (Rust) | $(Format-MiB (Get-Bytes $AppBin)) |",
    "| Frontend (dist/) | $(Format-MiB (Get-Bytes $DistDir)) |"
)

if ($BundleDir -and (Test-Path $BundleDir)) {
    Get-ChildItem $BundleDir -Recurse -File -Include "*.exe","*.msi" | Sort-Object Name | ForEach-Object {
        $lines += "| Bundle: $($_.Name) | $(Format-MiB $_.Length) |"
    }
}
$lines += ""

$report = $lines -join "`n"
Write-Host $report
if ($env:GITHUB_STEP_SUMMARY) {
    Add-Content -Path $env:GITHUB_STEP_SUMMARY -Value $report -Encoding UTF8
}
