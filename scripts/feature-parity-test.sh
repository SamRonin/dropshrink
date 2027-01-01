#!/usr/bin/env bash
#
# feature-parity-test.sh — comprehensive capability & real media parity test
# for DropShrink's FFmpeg and FFprobe binaries (Linux / macOS).
#
# Verifies:
#   1. Expected encoders, decoders, demuxers, muxers, filters, protocols
#      per target OS/arch (including platform HW encoder availability checks).
#   2. Real encode + decode + ffprobe JSON round-trips for all DropShrink
#      video, image, audio, resize, metadata-strip, video→audio, and video→GIF
#      workflows.
#
# Usage: bash scripts/feature-parity-test.sh <ffmpeg-bin> <ffprobe-bin> [triple]
set -euo pipefail

FFMPEG="${1:?Usage: feature-parity-test.sh <ffmpeg-bin> <ffprobe-bin> [triple]}"
FFPROBE="${2:?missing ffprobe-bin}"
TRIPLE="${3:-$(uname -m)-$(uname -s)}"

[[ -x "$FFMPEG" ]] || { echo "ERROR: not executable: $FFMPEG" >&2; exit 1; }
[[ -x "$FFPROBE" ]] || { echo "ERROR: not executable: $FFPROBE" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

ENCODERS="$("$FFMPEG" -hide_banner -encoders 2>/dev/null || true)"
DECODERS="$("$FFMPEG" -hide_banner -decoders 2>/dev/null || true)"
DEMUXERS="$("$FFMPEG" -hide_banner -demuxers 2>/dev/null || true)"
MUXERS="$("$FFMPEG" -hide_banner -muxers 2>/dev/null || true)"
FILTERS="$("$FFMPEG" -hide_banner -filters 2>/dev/null || true)"
PROTOCOLS="$("$FFMPEG" -hide_banner -protocols 2>/dev/null || true)"

FAILS=0
check_list() {
  local label="$1" hay="$2"
  shift 2
  for item in "$@"; do
    if ! grep -Eq "(^|[[:space:],])${item}([[:space:],]|$)" <<< "$hay"; then
      echo "::error::Missing $label: $item ($TRIPLE)" >&2
      FAILS=$((FAILS + 1))
    fi
  done
}

echo "-> Checking capability lists for ${TRIPLE}..."
check_list "encoder" "$ENCODERS" \
  libx264 libx265 libvpx libvpx-vp9 mpeg4 mpeg2video wmv2 flv \
  libwebp mjpeg png gif bmp tiff targa ppm \
  libmp3lame aac libopus libvorbis flac wmav2 ac3 mp2 pcm_s16le pcm_s16be

check_list "decoder" "$DECODERS" \
  h264 hevc vp8 vp9 av1 mpeg4 mpeg2video wmv2 flv \
  mjpeg png webp gif bmp tiff targa ppm \
  mp3 aac opus vorbis flac wmav2 ac3 mp2 pcm_s16le pcm_s16be

check_list "muxer" "$MUXERS" \
  mp4 mov matroska webm avi asf flv mpegts mpeg ogg opus mp3 adts flac wav aiff ac3 webp image2 gif mjpeg ico null

check_list "demuxer" "$DEMUXERS" \
  mov matroska avi asf flv mpegts mpeg ogg mp3 aac flac wav aiff ac3 webp_pipe image2 gif

check_list "filter" "$FILTERS" \
  scale fps format palettegen paletteuse color

check_list "protocol" "$PROTOCOLS" \
  file pipe

# Platform HW encoder listing checks (presence in binary — actual GPU availability
# is probed separately at runtime with CPU fallback).
case "$TRIPLE" in
  *apple-darwin*)
    check_list "macOS HW encoder" "$ENCODERS" h264_videotoolbox hevc_videotoolbox
    ;;
  x86_64-unknown-linux-gnu)
    check_list "Linux x64 HW encoder" "$ENCODERS" h264_nvenc hevc_nvenc h264_vaapi hevc_vaapi
    ;;
  aarch64-unknown-linux-gnu)
    check_list "Linux arm64 HW encoder" "$ENCODERS" h264_vaapi
    ;;
esac

if [[ "$FAILS" -gt 0 ]]; then
  echo "ERROR: $FAILS required FFmpeg capability check(s) failed!" >&2
  exit 1
fi
echo "OK All required capability lists verified."

echo "-> Generating synthetic video & audio fixtures..."
SRC_V="$WORK/src.mp4"
SRC_I="$WORK/src.png"
SRC_A="$WORK/src.wav"

"$FFMPEG" -hide_banner -loglevel error -y \
  -filter_complex "testsrc=s=320x240:r=25:d=1.0[v];sine=frequency=440:duration=1.0[a]" \
  -map "[v]" -map "[a]" -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac -b:a 96k \
  -metadata title="DropShrinkParityTest" \
  "$SRC_V"

"$FFMPEG" -hide_banner -loglevel error -y \
  -filter_complex "color=c=0x3df9ca:s=320x240:r=25:d=0.1[v]" -map "[v]" -frames:v 1 "$SRC_I"

"$FFMPEG" -hide_banner -loglevel error -y \
  -filter_complex "sine=frequency=440:duration=0.8[a]" -map "[a]" -c:a pcm_s16le "$SRC_A"

check_probe_json() {
  local file="$1" expect_kind="$2"
  local json
  json="$("$FFPROBE" -v error -print_format json -show_format -show_streams "$file")"
  python3 - "$json" "$expect_kind" "$file" << 'PYEOF'
import json, sys
data = json.loads(sys.argv[1])
kind = sys.argv[2]
path = sys.argv[3]
streams = data.get("streams", [])
fmt = data.get("format", {})
assert streams, f"no streams in {path}: {data}"
if kind == "video":
    vs = [s for s in streams if s.get("codec_type") == "video"]
    assert vs, f"no video stream in {path}: {data}"
    assert int(vs[0].get("width", 0)) > 0 and int(vs[0].get("height", 0)) > 0
    assert vs[0].get("codec_name")
    assert float(fmt.get("duration", 0) or 0) > 0
elif kind == "image":
    vs = [s for s in streams if s.get("codec_type") == "video"]
    assert vs and int(vs[0].get("width", 0)) > 0
elif kind == "audio":
    aus = [s for s in streams if s.get("codec_type") == "audio"]
    assert aus and aus[0].get("codec_name")
    assert float(fmt.get("duration", 0) or 0) > 0
PYEOF
}

run_encode() {
  local label="$1" kind="$2" out="$3"
  shift 3
  "$FFMPEG" -hide_banner -loglevel error -y "$@" "$out"
  test -s "$out"
  check_probe_json "$out" "$kind"
  echo "  OK ${label}"
}

echo "-> Running real encode/decode/probe parity checks..."
run_encode "H.264 MP4 + resize + strip metadata" video "$WORK/out_h264.mp4" \
  -i "$SRC_V" -map_metadata -1 -vf "scale=w='min(240,iw)':h=-2" -c:v libx264 -preset ultrafast -crf 24 -pix_fmt yuv420p -c:a aac -b:a 96k -movflags +faststart
run_encode "H.265/HEVC MP4" video "$WORK/out_hevc.mp4" \
  -i "$SRC_V" -c:v libx265 -preset ultrafast -crf 28 -tag:v hvc1 -pix_fmt yuv420p -c:a aac -b:a 96k
run_encode "VP8 WebM" video "$WORK/out_vp8.webm" \
  -i "$SRC_V" -c:v libvpx -b:v 400k -c:a libopus -b:a 64k
run_encode "VP9 WebM" video "$WORK/out_vp9.webm" \
  -i "$SRC_V" -c:v libvpx-vp9 -crf 36 -b:v 0 -deadline realtime -cpu-used 8 -c:a libopus -b:a 64k
run_encode "MPEG-4 AVI" video "$WORK/out_mp4v.avi" \
  -i "$SRC_V" -c:v mpeg4 -q:v 5 -c:a libmp3lame -b:a 96k
run_encode "MPEG-2 MPG" video "$WORK/out_mpeg2.mpg" \
  -i "$SRC_V" -c:v mpeg2video -q:v 5 -c:a mp2 -b:a 96k
run_encode "WMV2 WMV" video "$WORK/out_wmv.wmv" \
  -i "$SRC_V" -c:v wmv2 -q:v 5 -c:a wmav2 -b:a 96k
run_encode "FLV" video "$WORK/out_flv.flv" \
  -i "$SRC_V" -c:v flv -q:v 5 -c:a aac -b:a 96k

if grep -Eq "[[:space:]]libsvtav1([[:space:]]|$)" <<< "$ENCODERS"; then
  run_encode "AV1 (libsvtav1) WebM" video "$WORK/out_av1.webm" \
    -i "$SRC_V" -c:v libsvtav1 -preset 12 -crf 40 -pix_fmt yuv420p -c:a libopus -b:a 64k
fi

# Verify metadata stripping actually removed `title`
META_CHECK="$("$FFPROBE" -v error -show_entries format_tags=title -of default=nw=1:nk=1 "$WORK/out_h264.mp4" || true)"
if [[ -n "$META_CHECK" ]]; then
  echo "::error::Metadata stripping failed (title still present: $META_CHECK)" >&2
  exit 1
fi
echo "  OK Metadata strip verified"

# Images
run_encode "JPEG" image "$WORK/out.jpg" -i "$SRC_I" -q:v 4
run_encode "PNG" image "$WORK/out.png" -i "$SRC_I"
run_encode "WebP" image "$WORK/out.webp" -i "$SRC_I" -c:v libwebp -quality 80
run_encode "GIF (palette)" image "$WORK/out.gif" -i "$SRC_V" -vf "fps=10,scale=160:-1,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
run_encode "TIFF" image "$WORK/out.tiff" -i "$SRC_I"
run_encode "BMP" image "$WORK/out.bmp" -i "$SRC_I"
run_encode "ICO" image "$WORK/out.ico" -i "$SRC_I" -vf "scale=64:64"
run_encode "TGA" image "$WORK/out.tga" -i "$SRC_I"
run_encode "PPM" image "$WORK/out.ppm" -i "$SRC_I"

# Audio + extraction
run_encode "MP3 (extracted from video)" audio "$WORK/out.mp3" -i "$SRC_V" -vn -c:a libmp3lame -b:a 96k
run_encode "AAC M4A" audio "$WORK/out.m4a" -i "$SRC_A" -c:a aac -b:a 96k -movflags +faststart
run_encode "Opus" audio "$WORK/out.opus" -i "$SRC_A" -c:a libopus -b:a 64k
run_encode "Vorbis OGG" audio "$WORK/out.ogg" -i "$SRC_A" -c:a libvorbis -b:a 96k
run_encode "FLAC" audio "$WORK/out.flac" -i "$SRC_A" -c:a flac
run_encode "WAV PCM" audio "$WORK/out.wav" -i "$SRC_A" -c:a pcm_s16le
run_encode "WMA" audio "$WORK/out.wma" -i "$SRC_A" -c:a wmav2 -b:a 96k
run_encode "AC3" audio "$WORK/out.ac3" -i "$SRC_A" -c:a ac3 -b:a 128k
run_encode "AIFF" audio "$WORK/out.aiff" -i "$SRC_A" -c:a pcm_s16be

# Verify pipe protocol works
"$FFMPEG" -hide_banner -loglevel error -y -i "$SRC_I" -f image2pipe -c:v png - > "$WORK/pipe.png"
test -s "$WORK/pipe.png"
echo "  OK pipe protocol verified"

echo "OK Feature parity suite PASSED for ${TRIPLE}!"
