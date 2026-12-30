#!/usr/bin/env bash
#
# android-perf-bench.sh — repeatable real-device Android benchmark harness via adb.
# Measures:
#   - Cold-start time (am start -W)
#   - Device hardware / thermal / RAM snapshot
#   - PSS memory usage (dumpsys meminfo)
#   - UI frame drops / jank percentage (dumpsys gfxinfo)
#   - Real encoding wall-time on the bundled libffmpeg.so (MediaCodec vs libx264)
#
# Usage:
#   bash scripts/android-perf-bench.sh [pkg=app.dropshrink.desktop] [sample.mp4]
set -euo pipefail

PKG="${1:-app.dropshrink.desktop}"
SAMPLE="${2:-}"
REPORT="android-perf-report-$(date +%Y%m%d-%H%M%S).txt"

command -v adb >/dev/null 2>&1 || { echo "ERROR: adb not found in PATH" >&2; exit 1; }
adb get-state >/dev/null 2>&1 || { echo "ERROR: no connected Android device/emulator" >&2; exit 1; }

{
  echo "=== DropShrink Android Performance Benchmark ==="
  echo "Date: $(date -Is)"
  echo "Device: $(adb shell getprop ro.product.manufacturer) $(adb shell getprop ro.product.model)"
  echo "Android: $(adb shell getprop ro.build.version.release) (SDK $(adb shell getprop ro.build.version.sdk))"
  echo "SoC/ABI: $(adb shell getprop ro.hardware) / $(adb shell getprop ro.product.cpu.abi)"
  echo "CPU cores: $(adb shell nproc 2>/dev/null || echo unknown)"
  echo

  echo "--- Cold start latency ---"
  adb shell am force-stop "$PKG"
  sleep 1
  adb shell dumpsys gfxinfo "$PKG" reset >/dev/null 2>&1 || true
  adb shell am start -W -n "${PKG}/.MainActivity"
  sleep 2
  echo

  echo "--- Memory (dumpsys meminfo) ---"
  adb shell dumpsys meminfo "$PKG" | grep -E "TOTAL PSS|TOTAL RSS|Java Heap|Native Heap|Graphics" || true
  echo

  echo "--- Thermal status ---"
  adb shell dumpsys thermalservice 2>/dev/null | head -n 25 || echo "thermalservice unavailable"
  echo

  echo "--- UI Jank / Frame stats (dumpsys gfxinfo) ---"
  adb shell dumpsys gfxinfo "$PKG" | grep -E "Total frames|Janky frames|90th|95th|99th" || true
  echo

  if [[ -n "$SAMPLE" && -f "$SAMPLE" ]]; then
    echo "--- Real encode comparison (MediaCodec vs libx264) ---"
    DEV_IN="/data/local/tmp/ds_bench_in.mp4"
    DEV_OUT_HW="/data/local/tmp/ds_bench_hw.mp4"
    DEV_OUT_SW="/data/local/tmp/ds_bench_sw.mp4"
    adb push "$SAMPLE" "$DEV_IN" >/dev/null
    LIB_DIR="$(adb shell pm path "$PKG" | sed 's/package://; s/base.apk/lib\/arm64/' | tr -d '\r')"
    if [[ -n "$LIB_DIR" ]]; then
      echo "libffmpeg.so dir: $LIB_DIR"
      echo "[h264_mediacodec NDK vbr nv12]"
      adb shell "time ${LIB_DIR}/libffmpeg.so -hide_banner -loglevel error -y -threads 4 -i $DEV_IN -c:v h264_mediacodec -ndk_codec 1 -bitrate_mode vbr -b:v 2000k -pix_fmt nv12 -bsf:v extract_extradata -an $DEV_OUT_HW" 2>&1 || echo "MediaCodec failed/unsupported on this device"
      echo "[libx264 veryfast threads=4]"
      adb shell "time ${LIB_DIR}/libffmpeg.so -hide_banner -loglevel error -y -threads 4 -i $DEV_IN -c:v libx264 -preset veryfast -crf 24 -pix_fmt yuv420p -an $DEV_OUT_SW" 2>&1 || true
      adb shell rm -f "$DEV_IN" "$DEV_OUT_HW" "$DEV_OUT_SW" >/dev/null 2>&1 || true
    fi
  fi
} | tee "$REPORT"

echo "Saved benchmark report to $REPORT"
