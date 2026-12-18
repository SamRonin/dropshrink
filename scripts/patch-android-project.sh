#!/usr/bin/env bash
#
# patch-android-project.sh — patches the generated Tauri Android project
# (src-tauri/gen/android) after `npx tauri android init` so that:
#   1. `useLegacyPackaging = true` is configured inside the `android { ... }`
#      block in `app/build.gradle.kts` (extracts `libffmpeg.so` & `libffprobe.so`
#      to `nativeLibraryDir` with execute permission on Android 10+).
#   2. `MainActivity.kt` exports `DROPSHRINK_NATIVE_LIB_DIR` to Rust via
#      `Os.setenv` in `onCreate` before `super.onCreate` boots the Rust runtime.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
GRADLE="$REPO_ROOT/src-tauri/gen/android/app/build.gradle.kts"

if [[ ! -f "$GRADLE" ]]; then
  echo "ERROR: $GRADLE not found — did npx tauri android init succeed?" >&2
  exit 1
fi

if ! grep -q "useLegacyPackaging" "$GRADLE"; then
  python3 - "$GRADLE" << 'PYEOF'
import sys, pathlib

p = pathlib.Path(sys.argv[1])
src = p.read_text()

needle = "android {"
idx = src.find(needle)
if idx == -1:
    raise SystemExit(f"Could not find 'android {{' block in {p}")

insert_pos = idx + len(needle)
patch = """
    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }"""

src = src[:insert_pos] + patch + src[insert_pos:]
p.write_text(src)
PYEOF
  echo "✓ Patched $GRADLE (useLegacyPackaging = true inside android block)"
fi

MAIN_KT="$(find "$REPO_ROOT/src-tauri/gen/android/app/src/main/java" -name "MainActivity.kt" | head -n1)"
if [[ -z "$MAIN_KT" || ! -f "$MAIN_KT" ]]; then
  echo "ERROR: MainActivity.kt not found under src-tauri/gen/android/app/src/main/java" >&2
  exit 1
fi

if ! grep -q "DROPSHRINK_NATIVE_LIB_DIR" "$MAIN_KT"; then
  python3 - "$MAIN_KT" << 'PYEOF'
import re, sys, pathlib

p = pathlib.Path(sys.argv[1])
src = p.read_text()

lines = src.splitlines()
out = []
imports_inserted = False
for line in lines:
    out.append(line)
    if not imports_inserted and line.startswith("package "):
        if "import android.os.Bundle" not in src:
            out.append("import android.os.Bundle")
        if "import android.system.Os" not in src:
            out.append("import android.system.Os")
        imports_inserted = True

src = "\n".join(out) + "\n"

on_create_method = """  override fun onCreate(savedInstanceState: Bundle?) {
    Os.setenv("DROPSHRINK_NATIVE_LIB_DIR", applicationInfo.nativeLibraryDir, true)
    super.onCreate(savedInstanceState)
  }"""

if "override fun onCreate" in src:
    src = re.sub(
        r"(override\s+fun\s+onCreate\s*\([^)]*\)\s*\{)",
        r'\1\n    Os.setenv("DROPSHRINK_NATIVE_LIB_DIR", applicationInfo.nativeLibraryDir, true)',
        src,
        count=1,
    )
else:
    # Handle either `class MainActivity : TauriActivity() { ... }` or `class MainActivity : TauriActivity()`
    if re.search(r"class\s+MainActivity\s*:\s*TauriActivity\(\)\s*\{", src):
        src = re.sub(
            r"(class\s+MainActivity\s*:\s*TauriActivity\(\)\s*\{)",
            r"\1\n" + on_create_method,
            src,
            count=1,
        )
    elif re.search(r"class\s+MainActivity\s*:\s*TauriActivity\(\)", src):
        src = re.sub(
            r"(class\s+MainActivity\s*:\s*TauriActivity\(\))",
            r"\1 {\n" + on_create_method + "\n}",
            src,
            count=1,
        )
    else:
        raise SystemExit(f"Unexpected MainActivity declaration in {p}:\n{src}")

p.write_text(src)
PYEOF
  echo "✓ Patched $MAIN_KT (DROPSHRINK_NATIVE_LIB_DIR)"
fi

echo "--- Patched MainActivity.kt ---"
cat "$MAIN_KT"
