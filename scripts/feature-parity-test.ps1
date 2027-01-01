# feature-parity-test.ps1 — capability & real media parity test for Windows.
param(
    [Parameter(Mandatory = $true)][string]$FfmpegBin,
    [Parameter(Mandatory = $true)][string]$FfprobeBin,
    [string]$Triple = "x86_64-pc-windows-msvc"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $FfmpegBin)) { throw "Missing ffmpeg binary: $FfmpegBin" }
if (-not (Test-Path $FfprobeBin)) { throw "Missing ffprobe binary: $FfprobeBin" }

$Work = Join-Path ([System.IO.Path]::GetTempPath()) ("dropshrink-parity-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $Work | Out-Null

try {
    $Encoders = (& $FfmpegBin -hide_banner -encoders 2>$null) -join "`n"
    $Decoders = (& $FfmpegBin -hide_banner -decoders 2>$null) -join "`n"
    $Muxers   = (& $FfmpegBin -hide_banner -muxers 2>$null) -join "`n"
    $Demuxers = (& $FfmpegBin -hide_banner -demuxers 2>$null) -join "`n"
    $Filters  = (& $FfmpegBin -hide_banner -filters 2>$null) -join "`n"
    $Protos   = (& $FfmpegBin -hide_banner -protocols 2>$null) -join "`n"

    $Fails = 0
    function Assert-Listed([string]$Label, [string]$Hay, [string[]]$Items) {
        foreach ($item in $Items) {
            if ($Hay -notmatch "(?m)(\s|,)$([regex]::Escape($item))(\s|,|$)") {
                Write-Host "::error::Missing $Label`: $item ($Triple)"
                $script:Fails++
            }
        }
    }

    Assert-Listed "encoder" $Encoders @("libx264","libx265","libvpx","libvpx-vp9","mpeg4","mpeg2video","wmv2","flv","libwebp","mjpeg","png","gif","bmp","tiff","targa","ppm","libmp3lame","aac","libopus","libvorbis","flac","wmav2","ac3","mp2","pcm_s16le","pcm_s16be")
    Assert-Listed "decoder" $Decoders @("h264","hevc","vp8","vp9","av1","mpeg4","mpeg2video","wmv2","flv","mjpeg","png","webp","gif","bmp","tiff","targa","ppm","mp3","aac","opus","vorbis","flac","wmav2","ac3","mp2","pcm_s16le","pcm_s16be")
    Assert-Listed "muxer" $Muxers @("mp4","mov","matroska","webm","avi","asf","flv","mpegts","mpeg","ogg","opus","mp3","adts","flac","wav","aiff","ac3","webp","image2","gif","mjpeg","ico","null")
    Assert-Listed "demuxer" $Demuxers @("mov","matroska","avi","asf","flv","mpegts","mpeg","ogg","mp3","aac","flac","wav","aiff","ac3","webp_pipe","image2","gif")
    Assert-Listed "filter" $Filters @("scale","fps","format","palettegen","paletteuse","color")
    Assert-Listed "protocol" $Protos @("file","pipe")

    if ($Triple -like "x86_64*") {
        Assert-Listed "Windows x64 HW encoder" $Encoders @("h264_nvenc","hevc_nvenc")
    }

    if ($Fails -gt 0) {
        throw "$Fails required FFmpeg capability check(s) failed for $Triple."
    }
    Write-Host "OK All required capability lists verified for $Triple."

    $SrcV = Join-Path $Work "src.mp4"
    $SrcI = Join-Path $Work "src.png"
    $SrcA = Join-Path $Work "src.wav"

    & $FfmpegBin -hide_banner -loglevel error -y -filter_complex "color=c=0x102030:s=320x240:r=25:d=1.0[v];sine=frequency=440:duration=1.0[a]" -map "[v]" -map "[a]" -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac -b:a 96k -metadata title="DropShrinkParityTest" $SrcV
    if ($LASTEXITCODE -ne 0) { throw "Failed generating src.mp4" }
    & $FfmpegBin -hide_banner -loglevel error -y -filter_complex "color=c=0x3df9ca:s=320x240:r=25:d=0.1[v]" -map "[v]" -frames:v 1 $SrcI
    if ($LASTEXITCODE -ne 0) { throw "Failed generating src.png" }
    & $FfmpegBin -hide_banner -loglevel error -y -filter_complex "sine=frequency=440:duration=0.8[a]" -map "[a]" -c:a pcm_s16le $SrcA
    if ($LASTEXITCODE -ne 0) { throw "Failed generating src.wav" }

    function Invoke-ParityEncode([string]$Label, [string]$Kind, [string]$OutFile, [string[]]$FfArgs) {
        & $FfmpegBin -hide_banner -loglevel error -y @FfArgs $OutFile
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path $OutFile) -or (Get-Item $OutFile).Length -le 0) {
            throw "Parity encode failed: $Label"
        }
        $jsonRaw = (& $FfprobeBin -v error -print_format json -show_format -show_streams $OutFile) -join "`n"
        if ($LASTEXITCODE -ne 0) { throw "ffprobe failed: $Label" }
        $parsed = $jsonRaw | ConvertFrom-Json
        if (-not $parsed.streams -or $parsed.streams.Count -eq 0) { throw "No streams: $Label" }
        if ($Kind -eq "video") {
            $vs = $parsed.streams | Where-Object { $_.codec_type -eq "video" } | Select-Object -First 1
            if (-not $vs -or [int]$vs.width -le 0) { throw "Invalid video stream: $Label" }
        } elseif ($Kind -eq "audio") {
            $aus = $parsed.streams | Where-Object { $_.codec_type -eq "audio" } | Select-Object -First 1
            if (-not $aus) { throw "Invalid audio stream: $Label" }
        }
        Write-Host "  OK $Label"
    }

    Invoke-ParityEncode "H.264 MP4 + strip metadata" "video" (Join-Path $Work "h264.mp4") @("-i",$SrcV,"-map_metadata","-1","-vf","scale=w='min(240,iw)':h=-2","-c:v","libx264","-preset","ultrafast","-crf","24","-pix_fmt","yuv420p","-c:a","aac","-b:a","96k","-movflags","+faststart")
    Invoke-ParityEncode "H.265/HEVC MP4" "video" (Join-Path $Work "hevc.mp4") @("-i",$SrcV,"-c:v","libx265","-preset","ultrafast","-crf","28","-tag:v","hvc1","-pix_fmt","yuv420p","-c:a","aac","-b:a","96k")
    Invoke-ParityEncode "VP8 WebM" "video" (Join-Path $Work "vp8.webm") @("-i",$SrcV,"-c:v","libvpx","-b:v","400k","-c:a","libopus","-b:a","64k")
    Invoke-ParityEncode "VP9 WebM" "video" (Join-Path $Work "vp9.webm") @("-i",$SrcV,"-c:v","libvpx-vp9","-crf","36","-b:v","0","-deadline","realtime","-cpu-used","8","-c:a","libopus","-b:a","64k")
    Invoke-ParityEncode "MPEG-4 AVI" "video" (Join-Path $Work "mp4v.avi") @("-i",$SrcV,"-c:v","mpeg4","-q:v","5","-c:a","libmp3lame","-b:a","96k")
    Invoke-ParityEncode "MPEG-2 MPG" "video" (Join-Path $Work "mp2v.mpg") @("-i",$SrcV,"-c:v","mpeg2video","-q:v","5","-c:a","mp2","-b:a","96k")
    Invoke-ParityEncode "WMV2 WMV" "video" (Join-Path $Work "wmv.wmv") @("-i",$SrcV,"-c:v","wmv2","-q:v","5","-c:a","wmav2","-b:a","96k")
    Invoke-ParityEncode "FLV" "video" (Join-Path $Work "flv.flv") @("-i",$SrcV,"-c:v","flv","-q:v","5","-c:a","aac","-b:a","96k")
    Invoke-ParityEncode "JPEG" "image" (Join-Path $Work "o.jpg") @("-i",$SrcI,"-q:v","4")
    Invoke-ParityEncode "PNG" "image" (Join-Path $Work "o.png") @("-i",$SrcI)
    Invoke-ParityEncode "WebP" "image" (Join-Path $Work "o.webp") @("-i",$SrcI,"-c:v","libwebp","-quality","80")
    Invoke-ParityEncode "GIF" "image" (Join-Path $Work "o.gif") @("-i",$SrcV,"-vf","fps=10,scale=160:-1,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse")
    Invoke-ParityEncode "TIFF" "image" (Join-Path $Work "o.tiff") @("-i",$SrcI)
    Invoke-ParityEncode "BMP" "image" (Join-Path $Work "o.bmp") @("-i",$SrcI)
    Invoke-ParityEncode "ICO" "image" (Join-Path $Work "o.ico") @("-i",$SrcI,"-vf","scale=64:64")
    Invoke-ParityEncode "MP3 extract" "audio" (Join-Path $Work "o.mp3") @("-i",$SrcV,"-vn","-c:a","libmp3lame","-b:a","96k")
    Invoke-ParityEncode "AAC M4A" "audio" (Join-Path $Work "o.m4a") @("-i",$SrcA,"-c:a","aac","-b:a","96k")
    Invoke-ParityEncode "Opus" "audio" (Join-Path $Work "o.opus") @("-i",$SrcA,"-c:a","libopus","-b:a","64k")
    Invoke-ParityEncode "Vorbis OGG" "audio" (Join-Path $Work "o.ogg") @("-i",$SrcA,"-c:a","libvorbis","-b:a","96k")
    Invoke-ParityEncode "FLAC" "audio" (Join-Path $Work "o.flac") @("-i",$SrcA,"-c:a","flac")
    Invoke-ParityEncode "WAV" "audio" (Join-Path $Work "o.wav") @("-i",$SrcA,"-c:a","pcm_s16le")
    Invoke-ParityEncode "WMA" "audio" (Join-Path $Work "o.wma") @("-i",$SrcA,"-c:a","wmav2","-b:a","96k")
    Invoke-ParityEncode "AC3" "audio" (Join-Path $Work "o.ac3") @("-i",$SrcA,"-c:a","ac3","-b:a","128k")
    Invoke-ParityEncode "AIFF" "audio" (Join-Path $Work "o.aiff") @("-i",$SrcA,"-c:a","pcm_s16be")

    Write-Host "OK Feature parity suite PASSED for $Triple!"
}
finally {
    Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue
}
