#!/usr/bin/env bash
#
# smoke-test-app.sh — end-to-end smoke test of a real built/installed
# DropShrink desktop binary on Linux or macOS.
#
# Launches the REAL packaged application (WebView UI + Tauri IPC + worker queue
# + real FFmpeg/FFprobe sidecars) with a compressible video and image passed on
# the command line, waits for the React UI to mount, drain `take_pending_open`,
# call `enqueue_files` + `start_jobs`, and verifies that valid, smaller
# compressed outputs (`ds-sample.mp4` and `ds-sample.jpg`) are published to
# disk and pass `ffprobe` inspection.
#
# Usage:
#   bash scripts/smoke-test-app.sh <app-binary> <ffmpeg-bin> <ffprobe-bin>

set -euo pipefail

APP_BIN="${1:?usage: smoke-test-app.sh <app-binary> <ffmpeg-bin> <ffprobe-bin>}"
FFMPEG_BIN="${2:?missing ffmpeg-bin}"
FFPROBE_BIN="${3:?missing ffprobe-bin}"

[[ -x "$APP_BIN" ]] || { echo "ERROR: app binary is not executable: $APP_BIN" >&2; exit 1; }
[[ -x "$FFMPEG_BIN" ]] || { echo "ERROR: ffmpeg binary is not executable: $FFMPEG_BIN" >&2; exit 1; }
[[ -x "$FFPROBE_BIN" ]] || { echo "ERROR: ffprobe binary is not executable: $FFPROBE_BIN" >&2; exit 1; }

SMOKE_DIR="$(mktemp -d)"
APP_PID=""
cleanup() {
  if [[ -n "$APP_PID" ]] && kill -0 "$APP_PID" 2>/dev/null; then
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
  fi
  rm -rf "$SMOKE_DIR"
}
trap cleanup EXIT

mkdir -p "$SMOKE_DIR/config" "$SMOKE_DIR/cache" "$SMOKE_DIR/media" "$SMOKE_DIR/home/Downloads"
VIDEO_IN="$SMOKE_DIR/media/sample.mp4"
IMAGE_IN="$SMOKE_DIR/media/sample.png"
APP_DIR_OUT="$(dirname "$APP_BIN")/DropShrink"
HOME_DL_OUT="$HOME/Downloads/DropShrink"
HOME_OUT="$HOME/DropShrink"
SMOKE_DL_OUT="$SMOKE_DIR/home/Downloads/DropShrink"
SMOKE_DOC_OUT="$SMOKE_DIR/home/Documents/DropShrink"
SMOKE_HOME_OUT="$SMOKE_DIR/home/DropShrink"
OUT_DIR=""
VIDEO_OUT=""
IMAGE_OUT=""
APP_LOG="$SMOKE_DIR/app.log"

rm -f "$APP_DIR_OUT/ds-sample.mp4" "$APP_DIR_OUT/ds-sample.jpg" "$APP_DIR_OUT/ds-sample.webp" "$HOME_DL_OUT/ds-sample.mp4" "$HOME_DL_OUT/ds-sample.jpg" "$HOME_DL_OUT/ds-sample.webp" "$HOME_OUT/ds-sample.mp4" "$HOME_OUT/ds-sample.jpg" "$HOME_OUT/ds-sample.webp" 2>/dev/null || true

echo "-> Generating real test media with ${FFMPEG_BIN}..."
"$FFMPEG_BIN" -hide_banner -loglevel error -y \
  -f lavfi -i "testsrc=size=1280x720:rate=30" -t 1.5 \
  -c:v libx264 -preset ultrafast -crf 8 -pix_fmt yuv420p \
  "$VIDEO_IN"

"$FFMPEG_BIN" -hide_banner -loglevel error -y \
  -f lavfi -i "testsrc=size=1280x720:rate=30" -frames:v 1 \
  -compression_level 0 \
  "$IMAGE_IN"

echo "-> Launching packaged DropShrink binary: ${APP_BIN}"
if [[ "$(uname -s)" == "Linux" ]]; then
  DROPSHRINK_SMOKE_AUTOSTART=1 \
  HOME="$SMOKE_DIR/home" \
  XDG_CONFIG_HOME="$SMOKE_DIR/config" \
  XDG_CACHE_HOME="$SMOKE_DIR/cache" \
  WEBKIT_DISABLE_COMPOSITING_MODE=1 \
  WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  LIBGL_ALWAYS_SOFTWARE=1 \
  NO_AT_BRIDGE=1 \
  xvfb-run -a -s "-screen 0 1280x800x24" \
    "$APP_BIN" "$VIDEO_IN" "$IMAGE_IN" >"$APP_LOG" 2>&1 &
  APP_PID=$!
else
  DROPSHRINK_SMOKE_AUTOSTART=1 "$APP_BIN" "$VIDEO_IN" "$IMAGE_IN" >"$APP_LOG" 2>&1 &
  APP_PID=$!
fi

DEADLINE=$((SECONDS + 90))
FINISHED=0
while (( SECONDS < DEADLINE )); do
  if ! kill -0 "$APP_PID" 2>/dev/null; then
    echo "ERROR: DropShrink exited prematurely during smoke test." >&2
    cat "$APP_LOG" >&2 || true
    exit 1
  fi
  for cand in "$APP_DIR_OUT" "$SMOKE_DL_OUT" "$SMOKE_DOC_OUT" "$SMOKE_HOME_OUT" "$HOME_DL_OUT" "$HOME_OUT"; do
    [[ -d "$cand" ]] || continue
    shopt -s nullglob
    PARTS=("$cand/"*.part-*)
    shopt -u nullglob
    if [[ -s "$cand/ds-sample.mp4" && "${#PARTS[@]}" -eq 0 ]]; then
      if [[ -s "$cand/ds-sample.webp" ]]; then
        OUT_DIR="$cand"
        VIDEO_OUT="$cand/ds-sample.mp4"
        IMAGE_OUT="$cand/ds-sample.webp"
        FINISHED=1
        break
      elif [[ -s "$cand/ds-sample.jpg" ]]; then
        OUT_DIR="$cand"
        VIDEO_OUT="$cand/ds-sample.mp4"
        IMAGE_OUT="$cand/ds-sample.jpg"
        FINISHED=1
        break
      fi
    fi
  done
  if [[ "$FINISHED" == "1" ]]; then
    break
  fi
  sleep 0.5
done

if [[ "$FINISHED" != "1" ]]; then
  echo "ERROR: Timed out waiting for packaged DropShrink UI + worker to compress test files." >&2
  echo "--- Candidate output dirs ---" >&2
  for cand in "$APP_DIR_OUT" "$SMOKE_DL_OUT" "$SMOKE_DOC_OUT" "$SMOKE_HOME_OUT" "$HOME_DL_OUT" "$HOME_OUT"; do
    echo "[$cand]" >&2
    ls -la "$cand" >&2 || true
  done
  echo "--- Smoke home dir ---" >&2
  ls -la "$SMOKE_DIR/home" >&2 || true
  echo "--- App output log ---" >&2
  cat "$APP_LOG" >&2 || true
  exit 1
fi

kill "$APP_PID" 2>/dev/null || true
wait "$APP_PID" 2>/dev/null || true
APP_PID=""

file_size() {
  wc -c < "$1" | tr -d ' '
}

V_IN_SIZE="$(file_size "$VIDEO_IN")"
V_OUT_SIZE="$(file_size "$VIDEO_OUT")"
I_IN_SIZE="$(file_size "$IMAGE_IN")"
I_OUT_SIZE="$(file_size "$IMAGE_OUT")"

if (( V_OUT_SIZE >= V_IN_SIZE )); then
  echo "ERROR: Compressed video ($V_OUT_SIZE B) is not smaller than input ($V_IN_SIZE B)" >&2
  exit 1
fi
if (( I_OUT_SIZE >= I_IN_SIZE )); then
  echo "ERROR: Compressed image ($I_OUT_SIZE B) is not smaller than input ($I_IN_SIZE B)" >&2
  exit 1
fi

V_PROBE="$("$FFPROBE_BIN" -v error -select_streams v:0 -show_entries stream=codec_name,width,height -of csv=p=0 "$VIDEO_OUT")"
I_PROBE="$("$FFPROBE_BIN" -v error -select_streams v:0 -show_entries stream=codec_name,width,height -of csv=p=0 "$IMAGE_OUT")"

[[ "$V_PROBE" == h264,* ]] || { echo "ERROR: unexpected video probe output: $V_PROBE" >&2; exit 1; }
[[ "$I_PROBE" == webp,* || "$I_PROBE" == mjpeg,* ]] || { echo "ERROR: unexpected image probe output: $I_PROBE" >&2; exit 1; }

echo "OK Packaged smoke test passed (output dir: ${OUT_DIR}):"
echo "  video: $V_IN_SIZE B -> $V_OUT_SIZE B ($V_PROBE)"
echo "  image: $I_IN_SIZE B -> $I_OUT_SIZE B ($I_PROBE)"
rm -f "$VIDEO_OUT" "$IMAGE_OUT" 2>/dev/null || true
