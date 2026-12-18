#!/usr/bin/env bash
#
# patch-android-project.sh — patches the generated Tauri Android project
# (src-tauri/gen/android) after `npx tauri android init` so that:
#   1. `useLegacyPackaging = true` is set in `app/build.gradle.kts` (extracts
#      `libffmpeg.so` & `libffprobe.so` to `nativeLibraryDir` with +x).
#   2. `MainActivity.kt` exports `DROPSHRINK_NATIVE_LIB_DIR` to Rust via
#      `Os.setenv` in `onCreate`.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
GRADLE="$REPO_ROOT/src-tauri/gen/android/app/build.gradle.kts"

if [[ -f "$GRADLE" ]] && ! grep -q "useLegacyPackaging" "$GRADLE"; then
  cat >> "$GRADLE" << 'EOF'

android {
    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }
}
EOF
  echo "✓ Patched $GRADLE (useLegacyPackaging = true)"
fi

MAIN_KT="$(find "$REPO_ROOT/src-tauri/gen/android/app/src/main/java" -name "MainActivity.kt" | head -n1)"
if [[ -n "$MAIN_KT" ]] && ! grep -q "DROPSHRINK_NATIVE_LIB_DIR" "$MAIN_KT"; then
  python3 - "$MAIN_KT" << 'PYEOF'
import sys, pathlib
p = pathlib.Path(sys.argv[1])
src = p.read_text()
if "import android.os.Bundle" not in src:
    src = src.replace("package ", "import android.os.Bundle\nimport android.system.Os\n\npackage ", 1)
    # Fix order: package must be first
    lines = src.splitlines()
    pkg = [l for l in lines if l.startswith("package ")]
    rest = [l for l in lines if not l.startswith("package ")]
    src = "\n".join(pkg + [""] + rest) + "\n"
if "override fun onCreate" not in src:
    src = src.replace(
        "class MainActivity : TauriActivity()",
        """class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    Os.setenv("DROPSHRINK_NATIVE_LIB_DIR", applicationInfo.nativeLibraryDir, true)
    super.onCreate(savedInstanceState)
  }
}""",
    )
    # Remove trailing empty braces if class MainActivity : TauriActivity() {}
    src = src.replace("}\n{}", "}")
p.write_text(src)
PYEOF
  echo "✓ Patched $MAIN_KT (DROPSHRINK_NATIVE_LIB_DIR)"
fi
