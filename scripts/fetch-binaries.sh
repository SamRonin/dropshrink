#!/usr/bin/env bash
#
# fetch-binaries.sh — download **pinned** FFmpeg/FFprobe builds for the current
# platform and place them where Tauri's `externalBin` (sidecar) expects them:
#
#   src-tauri/binaries/ffmpeg-<target-triple>[.exe]
#   src-tauri/binaries/ffprobe-<target-triple>[.exe]
#
# Every artifact is version-pinned AND verified against a SHA256 checksum
# before it may enter the build. A failed or mismatching download aborts the
# build with a clear message — nothing unverified is ever packaged.
#
# Pinned sources (see docs/ffmpeg-binaries.md for the full table & bump guide):
#   Linux  x86_64       → BtbN GPL build, release tag autobuild-2026-12-15-12-47
#   Windows x64 / arm64 → same BtbN tag (arm64 runs under Windows x64 emulation)
#   macOS  x64 / arm64  → evermeet.cx FFmpeg 9.1 (x86_64; arm64 runs via Rosetta 2)
#
# Usage:  bash scripts/fetch-binaries.sh [target-triple]
#         DROPSHRINK_TRIPLE=aarch64-apple-darwin bash scripts/fetch-binaries.sh
#
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="$REPO_ROOT/src-tauri/binaries"
mkdir -p "$BIN_DIR"

BTBN_TAG="autobuild-2026-12-15-12-47"
BTBN_LINUX_FILE="ffmpeg-N-129999-g28c10b376f-linux64-gpl.tar.xz"
BTBN_LINUX_SHA256="89000e43508399194da3fd15f9923a15b874ab9a52893138f6ef2d641a8473fa"
BTBN_WIN_FILE="ffmpeg-N-129999-g28c10b376f-win64-gpl.zip"
BTBN_WIN_SHA256="42a2eb5b633e469b5db993d4c75ab1d5434bf9d6f0dfbe8079d0f396208940af"

EVERMEET_VERSION="9.1"
EVERMEET_FFMPEG_SHA256="9962f7b3c01af9ac89673c91df9ef998343a280ac0857c295e2d2a301820598a"
EVERMEET_FFPROBE_SHA256="fe81b028c213d6387a5c6b315692b3ceddcd31eb6dae55bbcae257a862573918"

TRIPLE="${1:-${DROPSHRINK_TRIPLE:-}}"

if [[ -z "$TRIPLE" ]]; then
  OS="$(uname -s)"
  ARCH="$(uname -m)"
  case "$OS/$ARCH" in
    Linux/x86_64)  TRIPLE="x86_64-unknown-linux-gnu" ;;
    Linux/aarch64) TRIPLE="aarch64-unknown-linux-gnu" ;;
    Darwin/arm64)  TRIPLE="aarch64-apple-darwin" ;;
    Darwin/x86_64) TRIPLE="x86_64-apple-darwin" ;;
    *) echo "Unsupported platform: $OS/$ARCH — pass a target triple as arg 1" >&2; exit 1 ;;
  esac
fi

FF_OUT="$BIN_DIR/ffmpeg-$TRIPLE"
FP_OUT="$BIN_DIR/ffprobe-$TRIPLE"

if [[ -x "$FF_OUT" && -x "$FP_OUT" ]]; then
  echo "✓ Sidecar binaries already present: $BIN_DIR"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# fetch_with_backoff <url> <output> — retries transient HTTP failures with
# exponential backoff (429 rate limits, 5xx, network resets). Aborts with a
# precise message when every attempt fails.
fetch_with_backoff() { # <url> <output-file>
  local url="$1" out="$2"
  local attempts=6
  local delay=3
  local code=""
  for ((i = 1; i <= attempts; i++)); do
    code="$(curl -fsSL --connect-timeout 20 --max-time 900 -w '%{http_code}' -o "$out" "$url" 2>"$TMP/last-error" || true)"
    if [[ "$code" == "200" && -s "$out" ]]; then
      return 0
    fi
    echo "  ⚠ Attempt $i/$attempts failed for $url (HTTP ${code:-no-response})" >&2
    if [[ -s "$TMP/last-error" ]]; then
      sed 's/^/    curl: /' "$TMP/last-error" >&2
    fi
    if ((i < attempts)); then
      echo "  → retrying in ${delay}s…" >&2
      sleep "$delay"
      delay=$((delay * 2))
    fi
  done
  echo "ERROR: download failed after $attempts attempts: $url" >&2
  echo "       last HTTP status: ${code:-unknown}. If this persists, check the" >&2
  echo "       pinned source URL in scripts/fetch-binaries.sh (may need a bump)." >&2
  return 1
}

# verify_sha256 <file> <expected> <label>
verify_sha256() {
  local file="$1" expected="$2" label="$3"
  local actual
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$file" | awk '{print $1}')"
  else
    actual="$(shasum -a 256 "$file" | awk '{print $1}')"
  fi
  if [[ "$actual" != "$expected" ]]; then
    echo "ERROR: SHA256 mismatch for $label" >&2
    echo "  expected: $expected" >&2
    echo "  actual:   $actual" >&2
    echo "The downloaded artifact does not match the pinned checksum — refusing" >&2
    echo "to install it. If the upstream file legitimately changed, update the" >&2
    echo "pin (URL + SHA256) in scripts/fetch-binaries.sh deliberately." >&2
    return 1
  fi
  echo "✓ SHA256 verified: $label"
}

install_pair() { # <ffmpeg-file> <ffprobe-file>
  cp "$1" "$FF_OUT"
  cp "$2" "$FP_OUT"
  chmod +x "$FF_OUT" "$FP_OUT"
  echo "✓ Installed: $FF_OUT"
  echo "✓ Installed: $FP_OUT"
}

case "$TRIPLE" in
  *linux*)
    echo "→ Downloading pinned BtbN FFmpeg ($BTBN_TAG) for Linux…"
    fetch_with_backoff \
      "https://github.com/BtbN/FFmpeg-Builds/releases/download/$BTBN_TAG/$BTBN_LINUX_FILE" \
      "$TMP/ff.tar.xz"
    verify_sha256 "$TMP/ff.tar.xz" "$BTBN_LINUX_SHA256" "linux64-gpl.tar.xz"
    tar -xJf "$TMP/ff.tar.xz" -C "$TMP"
    install_pair \
      "$(find "$TMP" -type f -path "*/bin/ffmpeg" | head -n1)" \
      "$(find "$TMP" -type f -path "*/bin/ffprobe" | head -n1)"
    ;;

  *apple-darwin*)
    echo "→ Downloading pinned evermeet.cx FFmpeg $EVERMEET_VERSION (x86_64;"
    echo "   runs natively on Intel and via Rosetta 2 on Apple Silicon)…"
    fetch_with_backoff "https://evermeet.cx/ffmpeg/ffmpeg-$EVERMEET_VERSION.zip" "$TMP/ff.zip"
    fetch_with_backoff "https://evermeet.cx/ffmpeg/ffprobe-$EVERMEET_VERSION.zip" "$TMP/fp.zip"
    verify_sha256 "$TMP/ff.zip" "$EVERMEET_FFMPEG_SHA256" "evermeet ffmpeg $EVERMEET_VERSION"
    verify_sha256 "$TMP/fp.zip" "$EVERMEET_FFPROBE_SHA256" "evermeet ffprobe $EVERMEET_VERSION"
    unzip -oq "$TMP/ff.zip" -d "$TMP/ff"
    unzip -oq "$TMP/fp.zip" -d "$TMP/fp"
    install_pair "$TMP/ff/ffmpeg" "$TMP/fp/ffprobe"
    ;;

  *)
    echo "Unsupported triple: $TRIPLE" >&2
    echo "Windows targets use scripts/fetch-binaries.ps1." >&2
    exit 1
    ;;
esac

echo "Done."
