#!/usr/bin/env bash
#
# sign-and-verify-apk.sh — ensures the built Tauri Android APK contains all
# native libraries (`libdropshrink_lib.so`, `libffmpeg.so`, `libffprobe.so`),
# aligns and signs it with v1+v2+v3 APK signatures so Android Package Installer
# accepts it on real devices, and verifies the resulting APK with `apksigner`.
#
# The release signing key is REQUIRED. Android only installs an update over an
# existing app when it is signed with the same certificate, so every release
# must use the same keystore. Set these (repository secrets in release.yml):
#   ANDROID_KEYSTORE_BASE64   — base64-encoded JKS/PKCS12 keystore (required)
#   ANDROID_KEYSTORE_PASSWORD — keystore password (required)
#   ANDROID_KEY_ALIAS         — key alias (required)
#   ANDROID_KEY_PASSWORD      — key password (defaults to ANDROID_KEYSTORE_PASSWORD)
#
# Without ANDROID_KEYSTORE_BASE64 the script stops with an error. Only the
# throwaway CI check (ci.yml) may sign with a temporary self-signed key, and it
# has to opt in explicitly with DROPSHRINK_ALLOW_EPHEMERAL_KEY=1. Such an APK
# is never a release artifact.
#
# Usage: bash scripts/sign-and-verify-apk.sh <input.apk> <output.apk>
set -euo pipefail

IN_APK="${1:?Usage: sign-and-verify-apk.sh <input.apk> <output.apk>}"
OUT_APK="${2:?Usage: sign-and-verify-apk.sh <input.apk> <output.apk>}"

if [[ ! -f "$IN_APK" ]]; then
  echo "ERROR: Input APK not found: $IN_APK" >&2
  exit 1
fi

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [[ -z "$SDK" || ! -d "$SDK/build-tools" ]]; then
  echo "ERROR: ANDROID_HOME/build-tools not found (ANDROID_HOME=${SDK:-unset})" >&2
  exit 1
fi

BUILD_TOOLS="$(find "$SDK/build-tools" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n1)"
ZIPALIGN="$BUILD_TOOLS/zipalign"
APKSIGNER="$BUILD_TOOLS/apksigner"

if [[ ! -x "$ZIPALIGN" || ! -x "$APKSIGNER" ]]; then
  echo "ERROR: zipalign or apksigner missing in $BUILD_TOOLS" >&2
  exit 1
fi

echo "→ Inspecting packaged native libraries inside $IN_APK…"
APK_LIST="$(unzip -l "$IN_APK")"
for REQUIRED_SO in \
  "lib/arm64-v8a/libdropshrink_lib.so" \
  "lib/arm64-v8a/libffmpeg.so" \
  "lib/arm64-v8a/libffprobe.so"
do
  if ! grep -Fq "$REQUIRED_SO" <<< "$APK_LIST"; then
    echo "ERROR: Missing required native binary in APK: $REQUIRED_SO" >&2
    echo "$APK_LIST" | grep -E "lib/" >&2 || true
    exit 1
  fi
done
echo "✓ Verified all 3 arm64-v8a native binaries inside APK"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

KEYSTORE="$WORK/signing.keystore"
if [[ -n "${ANDROID_KEYSTORE_BASE64:-}" ]]; then
  echo "→ Decoding provided ANDROID_KEYSTORE_BASE64…"
  printf '%s' "$ANDROID_KEYSTORE_BASE64" | base64 -d > "$KEYSTORE"
  KS_PASS="${ANDROID_KEYSTORE_PASSWORD:?ANDROID_KEYSTORE_PASSWORD required with ANDROID_KEYSTORE_BASE64}"
  KEY_ALIAS="${ANDROID_KEY_ALIAS:?ANDROID_KEY_ALIAS required with ANDROID_KEYSTORE_BASE64}"
  KEY_PASS="${ANDROID_KEY_PASSWORD:-$KS_PASS}"
elif [[ "${DROPSHRINK_ALLOW_EPHEMERAL_KEY:-0}" == "1" ]]; then
  echo "→ DROPSHRINK_ALLOW_EPHEMERAL_KEY=1: generating a TEMPORARY keystore (CI check only, not for release)…"
  KS_PASS="$(head -c 24 /dev/urandom | base64)"
  KEY_ALIAS="dropshrink-ephemeral"
  KEY_PASS="$KS_PASS"
  keytool -genkeypair -v \
    -keystore "$KEYSTORE" \
    -storetype PKCS12 \
    -alias "$KEY_ALIAS" \
    -keyalg RSA \
    -keysize 2048 \
    -validity 10000 \
    -storepass "$KS_PASS" \
    -keypass "$KEY_PASS" \
    -dname "CN=DropShrink CI, OU=CI, O=DropShrink, C=IR" \
    >/dev/null 2>&1
else
  echo "ERROR: ANDROID_KEYSTORE_BASE64 is not set. Refusing to sign with a temporary key:" >&2
  echo "       every update must be signed with the same release keystore." >&2
  exit 1
fi

ALIGNED_APK="$WORK/aligned.apk"
echo "→ Running zipalign (16 KB / 4-byte page-aligned native libs)…"
"$ZIPALIGN" -P 16 -f 4 "$IN_APK" "$ALIGNED_APK"

mkdir -p "$(dirname "$OUT_APK")"
echo "→ Signing APK (v1 + v2 + v3 schemes) -> $OUT_APK…"
"$APKSIGNER" sign \
  --ks "$KEYSTORE" \
  --ks-key-alias "$KEY_ALIAS" \
  --ks-pass "pass:$KS_PASS" \
  --key-pass "pass:$KEY_PASS" \
  --v1-signing-enabled true \
  --v2-signing-enabled true \
  --v3-signing-enabled true \
  --out "$OUT_APK" \
  "$ALIGNED_APK"

echo "→ Verifying APK signature and zip alignment…"
"$APKSIGNER" verify --verbose "$OUT_APK"
"$ZIPALIGN" -c 4 "$OUT_APK"

echo "✓ Signed & verified installable APK: $OUT_APK ($(du -h "$OUT_APK" | cut -f1))"
