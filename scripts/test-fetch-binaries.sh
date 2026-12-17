#!/usr/bin/env bash
#
# test-fetch-binaries.sh — logic tests for scripts/fetch-binaries.sh.
#
# The fetch script is sourced ONCE with its network-dependent pieces stubbed
# (no network access); every case then calls `main` directly with its own
# isolated binaries directory:
#
#   1. no binaries            → download runs, manifest written
#   2. verified leftovers     → NO download (manifest check passes)
#   3. tampered binary        → binaries replaced by a fresh verified download
#   4. missing manifest       → binaries replaced (unverifiable leftovers)
#   5. changed pin            → leftovers replaced even though hashes match
#   6. download failure       → build aborts (nonzero), nothing installed
#   7. corrupt manifest       → binaries replaced
#
# Usage: bash scripts/test-fetch-binaries.sh
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
FETCH="$SCRIPT_DIR/fetch-binaries.sh"

WORK="$(mktemp -d)"
export WORK
trap 'rm -rf "$WORK"' EXIT
PASS=0
FAIL=0
RC=0
BIN=""
FETCH_LOG=""

# fake_tar <tar-path> — build a tiny, REAL tar.xz containing fake
# ffmpeg/ffprobe files (the script's linux branch extracts it).
fake_tar() {
  local out="$1" dir="$WORK/src"
  rm -rf "$dir"; mkdir -p "$dir/bin"
  printf '%s' "$TAR_CONTENT" > "$dir/bin/ffmpeg"
  printf '%s' "$TAR_CONTENT" > "$dir/bin/ffprobe"
  tar -cJf "$out" -C "$dir" bin
  rm -rf "$dir"
}

# Source the real script once, with the network pieces stubbed out:
#   * fetch_with_backoff — pretends the pinned archive was downloaded;
#   * verify_sha256 — the fake archive cannot match the real upstream pin
#     offline, so archive verification is stubbed. The manifest logic under
#     test uses REAL sha256 hashing (write_manifest/verify_existing_binaries).
#
# The script's own `if BASH_SOURCE == $0` guard is stripped so sourcing does
# not execute main().
fetch_stub="$(sed '/^if \[\[ "${BASH_SOURCE\[0\]/,$d' "$FETCH")"
fetch_stub="$fetch_stub"'
fetch_with_backoff() { # <url> <out>
  if [[ "${STUB_FAIL_DOWNLOAD:-0}" == "1" ]]; then
    return 1
  fi
  echo called >> "$FETCH_LOG"
  fake_tar "$2" "$TAR_CONTENT"
  return 0
}
verify_sha256() { # <file> <expected> <label>
  echo verified >> "$FETCH_LOG"
  return 0
}'
eval "$fetch_stub"

# new_case <name> — fresh isolated binaries directory + reset stub counters.
new_case() {
  BIN="$WORK/$1"
  mkdir -p "$BIN"
  export DROPSHRINK_TRIPLE="x86_64-unknown-linux-gnu"
  TRIPLE="$DROPSHRINK_TRIPLE"
  BIN_DIR="$BIN"           # global read by main
  TMP="$BIN/.tmp"          # scratch used by download_and_install
  mkdir -p "$TMP"
  FETCH_LOG="$BIN/.fetch-calls.log"
  : > "$FETCH_LOG"
  export STUB_FAIL_DOWNLOAD=0
  TAR_CONTENT="payload-v1"
  RC=0
}

# run_main — call the script's main() for the current case, capturing the
# real exit status in RC without dying under the caller's error settings.
run_main() {
  main || RC=$?
  return 0
}

assert() { # <desc> <cond>
  if eval "$2"; then
    PASS=$((PASS + 1))
    echo "  ✓ $1"
  else
    FAIL=$((FAIL + 1))
    echo "  ✗ $1"
  fi
}

calls() { grep -c '^called$' "$FETCH_LOG" || true; }

# reset_calls — clear the stub log between two runs of the same case, so the
# counter assertions measure exactly the run under test.
reset_calls() { : > "$FETCH_LOG"; }

echo "1. fresh environment → downloads + installs + writes manifest"
new_case t1
run_main
assert "script succeeded" "[[ '$RC' == '0' ]]"
assert "both sidecars installed" "[[ -x '$BIN/ffmpeg-x86_64-unknown-linux-gnu' && -x '$BIN/ffprobe-x86_64-unknown-linux-gnu' ]]"
assert "manifest written" "[[ -f '$BIN/manifest-x86_64-unknown-linux-gnu.sha256' ]]"
assert "downloader ran exactly once" "[[ \$(calls) == '1' ]]"

echo "2. verified leftovers → no re-download"
new_case t2
run_main
HASHES_BEFORE="$(cat "$BIN"/*.sha256)"
reset_calls
run_main
assert "no download happened" "[[ \$(calls) == '0' ]]"
assert "binaries untouched (same manifest)" "[[ \"\$(cat '$BIN'/*.sha256)\" == \"\$HASHES_BEFORE\" ]]"

echo "3. tampered binary → replaced by a fresh verified download"
new_case t3
run_main
printf 'TAMPERED' >> "$BIN/ffmpeg-x86_64-unknown-linux-gnu"
reset_calls
run_main
assert "re-download happened" "[[ \$(calls) == '1' ]]"
assert "tampered binary replaced" "! grep -q TAMPERED '$BIN/ffmpeg-x86_64-unknown-linux-gnu'"
assert "manifest rewritten and valid" "[[ -f '$BIN/manifest-x86_64-unknown-linux-gnu.sha256' ]]"

echo "4. missing manifest (unverifiable leftovers) → replaced"
new_case t4
run_main
rm "$BIN/manifest-x86_64-unknown-linux-gnu.sha256"
reset_calls
run_main
assert "re-download happened" "[[ \$(calls) == '1' ]]"
assert "manifest restored" "[[ -f '$BIN/manifest-x86_64-unknown-linux-gnu.sha256' ]]"

echo "5. changed pin → leftovers replaced even though hashes match"
new_case t5
run_main
# Simulate a deliberate pin bump: the manifest records the old pin, so the
# (still hash-valid) binaries must be replaced by the NEW pin's download.
sed -i 's/^# pin=BtbN\/.*/# pin=BtbN\/autobuild-OLD/' "$BIN/manifest-x86_64-unknown-linux-gnu.sha256"
reset_calls
run_main
assert "re-download happened for a stale pin" "[[ \$(calls) == '1' ]]"
assert "manifest now records the current pin" "grep -q '# pin=BtbN/autobuild-2026-12-15-12-47/ffmpeg-N-129999-g28c10b376f-linux64-gpl.tar.xz' '$BIN/manifest-x86_64-unknown-linux-gnu.sha256'"

echo "6. download failure → build aborts, nothing unverified installed"
new_case t6
export STUB_FAIL_DOWNLOAD=1
run_main
export STUB_FAIL_DOWNLOAD=0
assert "script exits nonzero" "[[ '$RC' == '1' ]]"
assert "no sidecar installed" "[[ ! -e '$BIN/ffmpeg-x86_64-unknown-linux-gnu' ]]"
assert "no manifest written" "[[ ! -e '$BIN/manifest-x86_64-unknown-linux-gnu.sha256' ]]"

echo "7. corrupt manifest → replaced"
new_case t7
run_main
printf 'garbage\n' >> "$BIN/manifest-x86_64-unknown-linux-gnu.sha256"
reset_calls
run_main
assert "re-download happened" "[[ \$(calls) == '1' ]]"
assert "manifest clean again (2 entries)" "[[ \$(grep -vc '^#' '$BIN/manifest-x86_64-unknown-linux-gnu.sha256') == '2' ]]"

echo "8. duplicate-entry manifest (missing ffprobe entry) → replaced"
new_case t8
run_main
FF_HASH="$(sha_of "$BIN/ffmpeg-x86_64-unknown-linux-gnu")"
{
  echo "# dropshrink-sidecar-manifest v1"
  echo "# triple=x86_64-unknown-linux-gnu"
  echo "# pin=$(pin_id)"
  echo "$FF_HASH  ffmpeg-x86_64-unknown-linux-gnu"
  echo "$FF_HASH  ffmpeg-x86_64-unknown-linux-gnu"
} > "$BIN/manifest-x86_64-unknown-linux-gnu.sha256"
reset_calls
run_main
assert "re-download happened when ffprobe entry was missing" "[[ \$(calls) == '1' ]]"

echo
echo "fetch-binaries logic tests: $PASS passed, $FAIL failed"
if [[ "$FAIL" -ne 0 ]]; then
  exit 1
fi
