# test-fetch-binaries.ps1 — offline logic tests for scripts/fetch-binaries.ps1.
#
# Mirrors scripts/test-fetch-binaries.sh on Windows PowerShell: dot-sources
# fetch-binaries.ps1 once, stubs out network download + archive pin hash check
# (while keeping REAL SHA256 hashing in Write-SidecarManifest and
# Test-ExistingBinaries), and verifies:
#
#   1. fresh directory             -> downloads, installs, writes manifest
#   2. verified leftovers          -> NO download (manifest check passes)
#   3. tampered binary             -> replaced by a fresh verified download
#   4. missing manifest            -> replaced
#   5. changed pin                 -> replaced even though binary hashes match
#   6. download failure            -> aborts without installing anything
#   7. corrupt manifest            -> replaced
#   8. duplicate-entry manifest    -> replaced when ffprobe entry is missing
#   9. wrong-case entry in manifest-> replaced (exact filename match required)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

. (Join-Path $PSScriptRoot "fetch-binaries.ps1")

$Work = Join-Path ([System.IO.Path]::GetTempPath()) ("dropshrink-ps-test-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $Work | Out-Null

$script:Pass = 0
$script:Fail = 0
$script:DownloadCalls = 0
$script:StubFailDownload = $false
$script:PayloadContent = "payload-v1"
$TestTriple = "x86_64-pc-windows-msvc"

function New-FakeZip {
    param([string]$OutZip)
    $stage = Join-Path $Work ("stage-" + [guid]::NewGuid().ToString("N"))
    $bin = Join-Path $stage "ffmpeg-N-fake-win64-gpl\bin"
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $bin "ffmpeg.exe"), "$script:PayloadContent-ff")
    [System.IO.File]::WriteAllText((Join-Path $bin "ffprobe.exe"), "$script:PayloadContent-fp")
    if (Test-Path $OutZip) { Remove-Item -Force $OutZip }
    Compress-Archive -Path (Join-Path $stage "ffmpeg-N-fake-win64-gpl") -DestinationPath $OutZip -Force
    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
}

# Override network download & upstream archive hash check (offline stub).
function Invoke-DownloadWithBackoff {
    param([string]$Uri, [string]$OutFile)
    if ($script:StubFailDownload) {
        throw "Simulated download failure for $Uri"
    }
    $script:DownloadCalls++
    New-FakeZip -OutZip $OutFile
}

function Assert-Sha256 {
    param([string]$File, [string]$Expected, [string]$Label)
    # Archive pin hash stubbed offline; manifest hashing uses real Get-Sha256.
}

function New-Case {
    param([string]$Name)
    $dir = Join-Path $Work $Name
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $env:DROPSHRINK_BIN_DIR = $dir
    $env:DROPSHRINK_TRIPLE = $TestTriple
    $script:DownloadCalls = 0
    $script:StubFailDownload = $false
    $script:PayloadContent = "payload-v1"
    return $dir
}

function Assert-True {
    param([string]$Desc, [bool]$Cond)
    if ($Cond) {
        $script:Pass++
        Write-Host "  OK $Desc"
    } else {
        $script:Fail++
        Write-Host "  FAIL $Desc"
    }
}

try {
    Write-Host "1. fresh environment -> downloads + installs + writes manifest"
    $bin = New-Case "t1"
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Assert-True "both sidecars installed" ((Test-Path "$bin\ffmpeg-$TestTriple.exe") -and (Test-Path "$bin\ffprobe-$TestTriple.exe"))
    Assert-True "manifest written" (Test-Path "$bin\manifest-$TestTriple.sha256")
    Assert-True "downloader ran once" ($script:DownloadCalls -eq 1)

    Write-Host "2. verified leftovers -> no re-download"
    $bin = New-Case "t2"
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    $before = Get-Content "$bin\manifest-$TestTriple.sha256" -Raw
    $script:DownloadCalls = 0
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Assert-True "no download happened" ($script:DownloadCalls -eq 0)
    Assert-True "manifest unchanged" ((Get-Content "$bin\manifest-$TestTriple.sha256" -Raw) -eq $before)

    Write-Host "3. tampered binary -> replaced by a fresh verified download"
    $bin = New-Case "t3"
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Add-Content -Path "$bin\ffmpeg-$TestTriple.exe" -Value "TAMPERED"
    $script:DownloadCalls = 0
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Assert-True "re-download happened" ($script:DownloadCalls -eq 1)
    Assert-True "tampered content removed" (-not ((Get-Content "$bin\ffmpeg-$TestTriple.exe" -Raw) -match "TAMPERED"))

    Write-Host "4. missing manifest -> replaced"
    $bin = New-Case "t4"
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Remove-Item -Force "$bin\manifest-$TestTriple.sha256"
    $script:DownloadCalls = 0
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Assert-True "re-download happened" ($script:DownloadCalls -eq 1)
    Assert-True "manifest restored" (Test-Path "$bin\manifest-$TestTriple.sha256")

    Write-Host "5. changed pin -> replaced even though binary hashes match"
    $bin = New-Case "t5"
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    $raw = (Get-Content "$bin\manifest-$TestTriple.sha256" -Raw) -replace '# pin=BtbN/.*', '# pin=BtbN/autobuild-OLD'
    Set-Content -Path "$bin\manifest-$TestTriple.sha256" -Value $raw.TrimEnd() -Encoding ASCII
    $script:DownloadCalls = 0
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Assert-True "re-download happened for stale pin" ($script:DownloadCalls -eq 1)
    Assert-True "current pin recorded" ((Get-Content "$bin\manifest-$TestTriple.sha256" -Raw) -match [regex]::Escape("# pin=BtbN/$BtbnTag/$BtbnFile"))

    Write-Host "6. download failure -> aborts, nothing unverified installed"
    $bin = New-Case "t6"
    $script:StubFailDownload = $true
    $threw = $false
    try {
        Invoke-FetchBinariesMain -TargetTriple $TestTriple
    } catch {
        $threw = $true
    }
    $script:StubFailDownload = $false
    Assert-True "script aborted with error" $threw
    Assert-True "no ffmpeg installed" (-not (Test-Path "$bin\ffmpeg-$TestTriple.exe"))
    Assert-True "no manifest written" (-not (Test-Path "$bin\manifest-$TestTriple.sha256"))

    Write-Host "7. corrupt manifest -> replaced"
    $bin = New-Case "t7"
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Add-Content -Path "$bin\manifest-$TestTriple.sha256" -Value "garbage"
    $script:DownloadCalls = 0
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Assert-True "re-download happened" ($script:DownloadCalls -eq 1)

    Write-Host "8. duplicate-entry manifest (missing ffprobe entry) -> replaced"
    $bin = New-Case "t8"
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    $ffHash = Get-Sha256 "$bin\ffmpeg-$TestTriple.exe"
    $dupLines = @(
        "# dropshrink-sidecar-manifest v1",
        "# triple=$TestTriple",
        "# pin=BtbN/$BtbnTag/$BtbnFile",
        "$ffHash  ffmpeg-$TestTriple.exe",
        "$ffHash  ffmpeg-$TestTriple.exe"
    )
    Set-Content -Path "$bin\manifest-$TestTriple.sha256" -Value $dupLines -Encoding ASCII
    $script:DownloadCalls = 0
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Assert-True "re-download happened when ffprobe entry was missing" ($script:DownloadCalls -eq 1)

    Write-Host "9. wrong-case filename in manifest -> replaced"
    $bin = New-Case "t9"
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    $ffHash = Get-Sha256 "$bin\ffmpeg-$TestTriple.exe"
    $fpHash = Get-Sha256 "$bin\ffprobe-$TestTriple.exe"
    $caseLines = @(
        "# dropshrink-sidecar-manifest v1",
        "# triple=$TestTriple",
        "# pin=BtbN/$BtbnTag/$BtbnFile",
        "$ffHash  FFMPEG-$TestTriple.exe",
        "$fpHash  ffprobe-$TestTriple.exe"
    )
    Set-Content -Path "$bin\manifest-$TestTriple.sha256" -Value $caseLines -Encoding ASCII
    $script:DownloadCalls = 0
    Invoke-FetchBinariesMain -TargetTriple $TestTriple
    Assert-True "re-download happened on wrong-case filename" ($script:DownloadCalls -eq 1)
}
finally {
    Remove-Item Env:\DROPSHRINK_BIN_DIR -ErrorAction SilentlyContinue
    Remove-Item Env:\DROPSHRINK_TRIPLE -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
}

Write-Host ""
Write-Host "fetch-binaries PowerShell logic tests: $script:Pass passed, $script:Fail failed"
if ($script:Fail -ne 0) {
    exit 1
}
