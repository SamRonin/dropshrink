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
# **Re-validation of existing binaries**: sidecars left over from a previous
# run (local re-run, interrupted build) are NOT blindly reused. A per-target
# manifest (`manifest-<triple>.sha256`) is written right after a verified
# install and records the binary checksums plus the exact pin (source tag /
# version) they came from. On every run the existing binaries are verified
# against that manifest; on ANY mismatch — missing manifest, modified or
# corrupt binary, or a pin that changed in this script — they are replaced by
# a fresh download that must itself pass the pinned archive checksum. If that
# download fails, the build aborts instead of packaging unverified files.
#
# Pinned sources (see docs/ffmpeg-binaries.md for the full table & bump guide):
#   Linux  x86_64       → BtbN GPL build, release tag autobuild-2026-12-15-12-47
#   Windows x64 / arm64 → same BtbN tag (arm64 runs under Windows x64 emulation)
#   macOS  arm64        → ffmpeg.martin-riedl.de FFmpeg 9.1 (native Apple Silicon)
#   macOS  x64          → evermeet.cx FFmpeg 9.1 (x86_64 Intel)
#
# Usage:  bash scripts/fetch-binaries.sh [target-triple]
#         DROPSHRINK_TRIPLE=aarch64-apple-darwin bash scripts/fetch-binaries.sh
# Tests source this file (they stub fetch_with_backoff) — the main flow only
# runs when executed directly.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
BIN_DIR="${DROPSHRINK_BIN_DIR:-$REPO_ROOT/src-tauri/binaries}"

BTBN_TAG="autobuild-2026-12-15-12-47"
BTBN_LINUX_FILE="ffmpeg-N-129999-g28c10b376f-linux64-gpl.tar.xz"
BTBN_LINUX_SHA256="89000e43508399194da3fd15f9923a15b874ab9a52893138f6ef2d641a8473fa"
BTBN_WIN_FILE="ffmpeg-N-129999-g28c10b376f-win64-gpl.zip"
BTBN_WIN_SHA256="42a2eb5b633e469b5db993d4c75ab1d5434bf9d6f0dfbe8079d0f396208940af"

EVERMEET_VERSION="9.1"
EVERMEET_FFMPEG_SHA256="9962f7b3c01af9ac89673c91df9ef998343a280ac0857c295e2d2a301820598a"
EVERMEET_FFPROBE_SHA256="fe81b028c213d6387a5c6b315692b3ceddcd31eb6dae55bbcae257a862573918"

# Native Apple Silicon builds: Martin Riedl's FFmpeg build server (a provider
# listed on ffmpeg.org/download.html) publishes versioned, immutable download
# URLs plus a .sha256 file per artifact; the macOS binaries are signed (and
# the installer notarized). FFmpeg 9.1 with libx264/libx265/libvpx — same
# version and codec coverage as the evermeet Intel build, but arm64-native
# (no Rosetta 2 on Apple Silicon).
MARTINRIEDL_ARM64_DIR="1795207104_9.1"
MARTINRIEDL_VERSION="9.1"
MARTINRIEDL_ARM64_BASE="https://ffmpeg.martin-riedl.de/download/macos/arm64/$MARTINRIEDL_ARM64_DIR"
MARTINRIEDL_ARM64_FFMPEG_SHA256="1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1"
MARTINRIEDL_ARM64_FFPROBE_SHA256="6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd"

# sha_of <file> — portable SHA256 (GNU coreutils on Linux, shasum on macOS).
sha_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

# verify_sha256 <file> <expected> <label>
verify_sha256() {
  local file="$1" expected="$2" label="$3"
  local actual
  actual="$(sha_of "$file")"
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

# pin_id — the exact identity of the pinned source for the current target.
# Stored in the manifest so a deliberately bumped pin invalidates leftovers.
pin_id() {
  case "$TRIPLE" in
    *linux*)                echo "BtbN/$BTBN_TAG/$BTBN_LINUX_FILE" ;;
    aarch64-apple-darwin)   echo "martin-riedl/$MARTINRIEDL_ARM64_DIR" ;;
    *apple-darwin*)         echo "evermeet/$EVERMEET_VERSION" ;;
    *)                      echo "unsupported/$TRIPLE" ;;
  esac
}

# verify_existing_binaries — check leftover sidecars against the manifest.
# Returns 0 only when ALL of the following hold:
#   * the manifest exists and matches the CURRENT triple and pin,
#   * both binaries exist,
#   * both binaries' SHA256 match the recorded ones.
# Any other outcome means the binaries cannot be trusted for the build.
verify_existing_binaries() {
  [[ -f "$MANIFEST" ]] || return 1
  [[ -x "$FF_OUT" && -x "$FP_OUT" ]] || return 1
  grep -qx "# triple=$TRIPLE" "$MANIFEST" || return 1
  grep -qx "# pin=$(pin_id)" "$MANIFEST" || return 1
  # Exactly the two binary entries, and both must match their recorded hash.
  local entries expected file ff_base fp_base seen_ff=0 seen_fp=0
  ff_base="$(basename "$FF_OUT")"
  fp_base="$(basename "$FP_OUT")"
  entries="$(grep -v '^#' "$MANIFEST" | grep -c .)" || return 1
  [[ "$entries" == "2" ]] || return 1
  while IFS= read -r line; do
    expected="${line%%  *}"
    file="${line#*  }"
    if [[ "$file" == "$ff_base" ]]; then
      seen_ff=$((seen_ff + 1))
    elif [[ "$file" == "$fp_base" ]]; then
      seen_fp=$((seen_fp + 1))
    else
      return 1
    fi
    [[ -f "$BIN_DIR/$file" ]] || return 1
    [[ "$(sha_of "$BIN_DIR/$file")" == "$expected" ]] || return 1
  done < <(grep -v '^#' "$MANIFEST" | grep .)
  [[ "$seen_ff" == "1" && "$seen_fp" == "1" ]] || return 1
  return 0
}

# write_manifest — record the installed binaries' checksums + the pin they
# were produced from. Only ever called right after a verified install.
write_manifest() {
  {
    echo "# dropshrink-sidecar-manifest v1"
    echo "# triple=$TRIPLE"
    echo "# pin=$(pin_id)"
    echo "$(sha_of "$FF_OUT")  $(basename "$FF_OUT")"
    echo "$(sha_of "$FP_OUT")  $(basename "$FP_OUT")"
  } > "$MANIFEST"
  echo "✓ Manifest written: $MANIFEST"
}

install_pair() { # <ffmpeg-file> <ffprobe-file>
  cp "$1" "$FF_OUT"
  cp "$2" "$FP_OUT"
  chmod +x "$FF_OUT" "$FP_OUT"
  echo "✓ Installed: $FF_OUT"
  echo "✓ Installed: $FP_OUT"
}

# download_and_install — fetch the pinned archive, verify it, install it.
# Every step is checked explicitly (never relying on `set -e`, which is
# silently suspended when a caller tests the exit status) and the function
# returns 1 — without installing anything — when any check fails.
download_and_install() {
  local inst="$TMP/install"
  mkdir -p "$inst"

  case "$TRIPLE" in
    *linux*)
      echo "→ Downloading pinned BtbN FFmpeg ($BTBN_TAG) for Linux…"
      fetch_with_backoff \
        "https://github.com/BtbN/FFmpeg-Builds/releases/download/$BTBN_TAG/$BTBN_LINUX_FILE" \
        "$inst/ff.tar.xz" || return 1
      verify_sha256 "$inst/ff.tar.xz" "$BTBN_LINUX_SHA256" "linux64-gpl.tar.xz" || return 1
      tar -xJf "$inst/ff.tar.xz" -C "$inst" || return 1
      install_pair \
        "$(find "$inst" -type f -path "*/bin/ffmpeg" | head -n1)" \
        "$(find "$inst" -type f -path "*/bin/ffprobe" | head -n1)" || return 1
      ;;

    aarch64-apple-darwin)
      echo "→ Downloading pinned native arm64 FFmpeg $MARTINRIEDL_VERSION (Apple"
      echo "   Silicon, no Rosetta) from ffmpeg.martin-riedl.de…"
      fetch_with_backoff "$MARTINRIEDL_ARM64_BASE/ffmpeg.zip" "$inst/ff.zip" || return 1
      fetch_with_backoff "$MARTINRIEDL_ARM64_BASE/ffprobe.zip" "$inst/fp.zip" || return 1
      verify_sha256 "$inst/ff.zip" "$MARTINRIEDL_ARM64_FFMPEG_SHA256" "martin-riedl arm64 ffmpeg $MARTINRIEDL_VERSION" || return 1
      verify_sha256 "$inst/fp.zip" "$MARTINRIEDL_ARM64_FFPROBE_SHA256" "martin-riedl arm64 ffprobe $MARTINRIEDL_VERSION" || return 1
      unzip -oq "$inst/ff.zip" -d "$inst/ff" || return 1
      unzip -oq "$inst/fp.zip" -d "$inst/fp" || return 1
      install_pair "$inst/ff/ffmpeg" "$inst/fp/ffprobe" || return 1
      ;;

    *apple-darwin*)
      echo "→ Downloading pinned evermeet.cx FFmpeg $EVERMEET_VERSION (x86_64 Intel)…"
      fetch_with_backoff "https://evermeet.cx/ffmpeg/ffmpeg-$EVERMEET_VERSION.zip" "$inst/ff.zip" || return 1
      fetch_with_backoff "https://evermeet.cx/ffmpeg/ffprobe-$EVERMEET_VERSION.zip" "$inst/fp.zip" || return 1
      verify_sha256 "$inst/ff.zip" "$EVERMEET_FFMPEG_SHA256" "evermeet ffmpeg $EVERMEET_VERSION" || return 1
      verify_sha256 "$inst/fp.zip" "$EVERMEET_FFPROBE_SHA256" "evermeet ffprobe $EVERMEET_VERSION" || return 1
      unzip -oq "$inst/ff.zip" -d "$inst/ff" || return 1
      unzip -oq "$inst/fp.zip" -d "$inst/fp" || return 1
      install_pair "$inst/ff/ffmpeg" "$inst/fp/ffprobe" || return 1
      ;;

    *)
      echo "Unsupported triple: $TRIPLE" >&2
      echo "Windows targets use scripts/fetch-binaries.ps1." >&2
      return 1
      ;;
  esac
}

# download_and_install — verification gate (part 2): the caller must refuse
# to write a manifest unless this returned 0.

# resolve_triple [arg] — target triple from arg 1, env or the running host.
resolve_triple() {
  local triple="${1:-${DROPSHRINK_TRIPLE:-}}"
  if [[ -z "$triple" ]]; then
    local os arch
    os="$(uname -s)"
    arch="$(uname -m)"
    case "$os/$arch" in
      Linux/x86_64)  triple="x86_64-unknown-linux-gnu" ;;
      Linux/aarch64) triple="aarch64-unknown-linux-gnu" ;;
      Darwin/arm64)  triple="aarch64-apple-darwin" ;;
      Darwin/x86_64) triple="x86_64-apple-darwin" ;;
      *) echo "Unsupported platform: $os/$arch — pass a target triple as arg 1" >&2; return 1 ;;
    esac
  fi
  echo "$triple"
}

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

main() {
  TRIPLE="$(resolve_triple "${1:-}")"
  mkdir -p "$BIN_DIR"

  FF_OUT="$BIN_DIR/ffmpeg-$TRIPLE"
  FP_OUT="$BIN_DIR/ffprobe-$TRIPLE"
  MANIFEST="$BIN_DIR/manifest-$TRIPLE.sha256"

  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT

  # Never reuse unverified leftovers: anything on disk must match the
  # manifest written by a verified install of the CURRENT pin.
  if verify_existing_binaries; then
    echo "✓ Sidecar binaries verified against the pinned manifest: $BIN_DIR"
    return 0
  fi
  if [[ -e "$FF_OUT" || -e "$FP_OUT" ]]; then
    echo "⚠ Existing sidecar binaries failed verification (missing/stale manifest, modified or corrupt file) —" >&2
    echo "  replacing them with a freshly downloaded, checksum-verified install…" >&2
  fi

  if ! download_and_install; then
    echo "ERROR: could not obtain checksum-verified FFmpeg/FFprobe sidecars for $TRIPLE —" >&2
    echo "       aborting so that nothing unverified can enter the build." >&2
    return 1
  fi

  # Only a verified install may record a manifest.
  write_manifest
  echo "Done."
}

if [[ "${BASH_SOURCE[0]:-$0}" == "$0" ]]; then
  main "$@"
fi
