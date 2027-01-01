#!/usr/bin/env bash
#
# measure-release-size.sh — record exact measured component & package sizes
# (never guesses or estimates) into stdout and $GITHUB_STEP_SUMMARY.
#
# Usage: bash scripts/measure-release-size.sh <label> <ffmpeg> <ffprobe> <app-bin> [dist-dir] [bundle-dir]
set -euo pipefail

LABEL="${1:?label}"
FFMPEG="${2:-}"
FFPROBE="${3:-}"
APP_BIN="${4:-}"
DIST_DIR="${5:-dist}"
BUNDLE_DIR="${6:-}"

bytes_of() {
  local p="$1"
  if [[ -f "$p" ]]; then
    wc -c < "$p" | tr -d ' '
  elif [[ -d "$p" ]]; then
    find "$p" -type f -exec wc -c {} + 2>/dev/null | awk 'END{print ($1?$1:0)}'
  else
    echo "0"
  fi
}

fmt_mb() {
  awk -v b="$1" 'BEGIN{printf "%.2f MiB (%d B)", b/1048576, b}'
}

OUT="$(
  echo "### Size Report -- ${LABEL}"
  echo ""
  echo "| Component | Measured Size |"
  echo "| --- | --- |"
  echo "| FFmpeg | $(fmt_mb "$(bytes_of "$FFMPEG")") |"
  echo "| FFprobe | $(fmt_mb "$(bytes_of "$FFPROBE")") |"
  echo "| App binary (Rust) | $(fmt_mb "$(bytes_of "$APP_BIN")") |"
  echo "| Frontend (dist/) | $(fmt_mb "$(bytes_of "$DIST_DIR")") |"
  if [[ -n "$BUNDLE_DIR" && -d "$BUNDLE_DIR" ]]; then
    while IFS= read -r f; do
      echo "| Bundle: $(basename "$f") | $(fmt_mb "$(bytes_of "$f")") |"
    done < <(find "$BUNDLE_DIR" -maxdepth 2 -type f \( -name "*.AppImage" -o -name "*.deb" -o -name "*.rpm" -o -name "*.dmg" -o -name "*.tar.gz" -o -name "*.apk" \) | sort)
  fi
  echo ""
)"

echo "$OUT"
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  echo "$OUT" >> "$GITHUB_STEP_SUMMARY"
fi
