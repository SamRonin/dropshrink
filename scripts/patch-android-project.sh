#!/usr/bin/env bash
#
# patch-android-project.sh — patches the generated Tauri Android project
# (src-tauri/gen/android) after `npx tauri android init` so that:
#   1. `npx tauri icon assets/icon-manifest.json` overwrites Tauri's default
#      template mipmap-* launcher icons with DropShrink's adaptive & legacy icons.
#   2. `useLegacyPackaging = true` is set in `app/build.gradle.kts` (extracts
#      `libffmpeg.so` & `libffprobe.so` to `nativeLibraryDir` with +x).
#   3. `AndroidManifest.xml` sets `android:launchMode="singleTask"` and adds
#      `<intent-filter>` blocks for `ACTION_VIEW`, `ACTION_SEND`, and
#      `ACTION_SEND_MULTIPLE` (`video/*` & `image/*`) so "Open with" and Share
#      sheet work on Android.
#   4. `MainActivity.kt` exports `DROPSHRINK_NATIVE_LIB_DIR`, locks WebView zoom
#      & overscroll, wires Android Back button to close open modals, and
#      forwards incoming `ACTION_VIEW`/`ACTION_SEND` URIs + metadata into
#      `cacheDir/pending_intents.json` for Rust/UI consumption.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
ANDROID_DIR="$REPO_ROOT/src-tauri/gen/android"
GRADLE="$ANDROID_DIR/app/build.gradle.kts"
MANIFEST="$ANDROID_DIR/app/src/main/AndroidManifest.xml"

if [[ ! -f "$GRADLE" ]]; then
  echo "ERROR: $GRADLE not found — did npx tauri android init succeed?" >&2
  exit 1
fi

# 1. Regenerate Android adaptive/legacy launcher icons after `tauri android init`
if [[ -f "$REPO_ROOT/assets/icon-manifest.json" ]]; then
  (cd "$REPO_ROOT" && npx tauri icon assets/icon-manifest.json)
  echo "✓ Regenerated Android launcher icons from assets/icon-manifest.json"
fi

# Verify launcher icons exist
for DENSITY in hdpi mdpi xhdpi xxhdpi xxxhdpi; do
  test -f "$ANDROID_DIR/app/src/main/res/mipmap-$DENSITY/ic_launcher.png"
done

# 2. Configure useLegacyPackaging = true inside android { ... }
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

# 3. Patch AndroidManifest.xml with REQUEST_INSTALL_PACKAGES, FileProvider, singleTask + VIEW/SEND/SEND_MULTIPLE intent filters
if [[ -f "$MANIFEST" ]]; then
  python3 - "$MANIFEST" "$ANDROID_DIR/app/src/main/res/xml" << 'PYEOF'
import re, sys, pathlib

p = pathlib.Path(sys.argv[1])
xml_dir = pathlib.Path(sys.argv[2])
xml_dir.mkdir(parents=True, exist_ok=True)
src = p.read_text()

# Ensure REQUEST_INSTALL_PACKAGES permission exists for in-app APK updates
if "android.permission.REQUEST_INSTALL_PACKAGES" not in src:
    perm_line = '    <uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />\n'
    src = src.replace("<application", perm_line + "    <application", 1)

# Reuse existing FileProvider if present, otherwise register one safely
provider_auth = "${applicationId}.fileprovider"
fp_match = re.search(
    r'<provider\b[^>]*android:name="androidx\.core\.content\.FileProvider"[^>]*>.*?</provider>',
    src,
    flags=re.S,
)
if fp_match:
    block = fp_match.group(0)
    auth_m = re.search(r'android:authorities="([^"]+)"', block)
    if auth_m:
        provider_auth = auth_m.group(1)
    res_m = re.search(r'android:resource="@xml/([^"]+)"', block)
    paths_name = res_m.group(1) if res_m else "file_paths"
    paths_file = xml_dir / f"{paths_name}.xml"
    if paths_file.exists():
        px = paths_file.read_text()
        if 'path="updates/"' not in px:
            px = px.replace(
                "</paths>",
                '    <cache-path name="dropshrink_updates" path="updates/" />\n</paths>',
                1,
            )
            paths_file.write_text(px)
    else:
        paths_file.write_text(
            '<?xml version="1.0" encoding="utf-8"?>\n'
            '<paths>\n'
            '    <cache-path name="dropshrink_updates" path="updates/" />\n'
            '    <external-path name="external_files" path="." />\n'
            '</paths>\n'
        )
else:
    paths_file = xml_dir / "dropshrink_file_paths.xml"
    paths_file.write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<paths>\n'
        '    <cache-path name="dropshrink_updates" path="updates/" />\n'
        '</paths>\n'
    )
    provider_block = (
        '\n        <provider\n'
        '            android:name="androidx.core.content.FileProvider"\n'
        '            android:authorities="${applicationId}.fileprovider"\n'
        '            android:exported="false"\n'
        '            android:grantUriPermissions="true">\n'
        '            <meta-data\n'
        '                android:name="android.support.FILE_PROVIDER_PATHS"\n'
        '                android:resource="@xml/dropshrink_file_paths" />\n'
        '        </provider>\n'
    )
    src = src.replace("</application>", provider_block + "    </application>", 1)

# Persist the resolved authority in res/values/dropshrink_provider.xml so Kotlin matches it exactly
values_dir = xml_dir.parent / "values"
values_dir.mkdir(parents=True, exist_ok=True)
resolved_auth_note = provider_auth.replace("${applicationId}", "")
(values_dir / "dropshrink_provider.xml").write_text(
    '<?xml version="1.0" encoding="utf-8"?>\n'
    '<resources>\n'
    f'    <string name="dropshrink_fp_suffix" translatable="false">{resolved_auth_note}</string>\n'
    '</resources>\n'
)

if "android.intent.action.SEND" not in src:
    # Ensure singleTask launchMode on MainActivity so onNewIntent receives subsequent files
    if 'android:launchMode=' not in src:
        src = re.sub(
            r'(<activity\b[^>]*android:name="[^"]*MainActivity")',
            r'\1\n            android:launchMode="singleTask"',
            src,
            count=1,
        )

    intent_filters = """
            <intent-filter>
                <action android:name="android.intent.action.VIEW" />
                <category android:name="android.intent.category.DEFAULT" />
                <category android:name="android.intent.category.BROWSABLE" />
                <data android:scheme="content" />
                <data android:scheme="file" />
                <data android:mimeType="video/*" />
                <data android:mimeType="image/*" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.SEND" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="video/*" />
                <data android:mimeType="image/*" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.SEND_MULTIPLE" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="video/*" />
                <data android:mimeType="image/*" />
            </intent-filter>"""

    # Insert before closing </activity> of MainActivity
    src = src.replace("</activity>", intent_filters + "\n        </activity>", 1)

p.write_text(src)
PYEOF
  echo "✓ Patched $MANIFEST (updater permissions/FileProvider + singleTask + intent filters)"
fi

# 4. Patch MainActivity.kt with native WebView settings, Back handling, and Intent URI forwarding
MAIN_KT="$(find "$ANDROID_DIR/app/src/main/java" -name "MainActivity.kt" | head -n1)"
if [[ -z "$MAIN_KT" || ! -f "$MAIN_KT" ]]; then
  echo "ERROR: MainActivity.kt not found under src-tauri/gen/android/app/src/main/java" >&2
  exit 1
fi

PKG_LINE="$(grep -m1 '^package ' "$MAIN_KT")"

cat > "$MAIN_KT" << EOF
$PKG_LINE

import android.content.ContentValues
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.provider.Settings
import android.system.Os
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

class MainActivity : TauriActivity() {
  private var cachedWebView: WebView? = null
  private var bridgeAttached = false

  private fun isSystemDark(config: Configuration = resources.configuration): Boolean =
    (config.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

  private fun applySystemBars(dark: Boolean) {
    val barColor = if (dark) Color.parseColor("#09090B") else Color.parseColor("#F3F4F6")
    window.statusBarColor = barColor
    window.navigationBarColor = barColor
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = !dark
      isAppearanceLightNavigationBars = !dark
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    Os.setenv("DROPSHRINK_NATIVE_LIB_DIR", applicationInfo.nativeLibraryDir, true)
    super.onCreate(savedInstanceState)

    // Match system bars to DropShrink's initial dark surface
    applySystemBars(true)

    // Route Android Back gesture/button to close open modals before exiting
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val wv = findWebView(window.decorView)
        if (wv != null) {
          wv.evaluateJavascript(
            "(function(){var d=document.querySelector('[role=\"dialog\"]');if(d){window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));return 'handled';}return 'exit';})()"
          ) { result ->
            if (result != "\"handled\"") {
              isEnabled = false
              onBackPressedDispatcher.onBackPressed()
              isEnabled = true
            }
          }
        } else {
          isEnabled = false
          onBackPressedDispatcher.onBackPressed()
          isEnabled = true
        }
      }
    })

    window.decorView.post { configureWebView() }
    handleIncomingIntent(intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleIncomingIntent(intent)
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    findWebView(window.decorView)?.evaluateJavascript(
      "window.dispatchEvent(new CustomEvent('dropshrink:android-theme'));",
      null
    )
  }

  private fun findWebView(root: View?): WebView? {
    cachedWebView?.let { return it }
    if (root is WebView) {
      cachedWebView = root
      return root
    }
    if (root is ViewGroup) {
      for (i in 0 until root.childCount) {
        val found = findWebView(root.getChildAt(i))
        if (found != null) return found
      }
    }
    return null
  }

  private fun configureWebView() {
    val wv = findWebView(window.decorView) ?: return
    wv.settings.apply {
      setSupportZoom(false)
      builtInZoomControls = false
      displayZoomControls = false
      textZoom = 100
    }
    wv.overScrollMode = View.OVER_SCROLL_NEVER
    wv.isVerticalScrollBarEnabled = false
    wv.isHorizontalScrollBarEnabled = false
    wv.isLongClickable = false
    wv.setOnLongClickListener { true }
    if (!bridgeAttached) {
      wv.addJavascriptInterface(
        object {
          @JavascriptInterface
          fun getSystemTheme(): String = if (isSystemDark()) "dark" else "light"

          @JavascriptInterface
          fun setResolvedTheme(theme: String) {
            runOnUiThread { applySystemBars(theme != "light") }
          }

          @JavascriptInterface
          fun saveToDownloads(cachePath: String, fileName: String, mimeType: String): String {
            return try {
              val src = File(cachePath)
              if (!src.exists()) return "error:file_not_found"
              if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val values = ContentValues().apply {
                  put(MediaStore.Downloads.DISPLAY_NAME, fileName)
                  put(MediaStore.Downloads.MIME_TYPE, mimeType)
                  put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/DropShrink")
                  put(MediaStore.Downloads.IS_PENDING, 1)
                }
                val uri = contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                  ?: return "error:mediastore_insert_failed"
                contentResolver.openOutputStream(uri)?.use { out ->
                  FileInputStream(src).use { input -> input.copyTo(out, 256 * 1024) }
                } ?: return "error:mediastore_stream_failed"
                values.clear()
                values.put(MediaStore.Downloads.IS_PENDING, 0)
                contentResolver.update(uri, values, null, null)
                "ok"
              } else {
                @Suppress("DEPRECATION")
                val dir = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "DropShrink")
                if (!dir.exists()) dir.mkdirs()
                var dest = File(dir, fileName)
                var counter = 1
                val dot = fileName.lastIndexOf('.')
                val base = if (dot > 0) fileName.substring(0, dot) else fileName
                val ext = if (dot > 0) fileName.substring(dot) else ""
                while (dest.exists()) {
                  dest = File(dir, "\$base-\$counter\$ext")
                  counter++
                }
                FileInputStream(src).use { input ->
                  FileOutputStream(dest).use { out -> input.copyTo(out, 256 * 1024) }
                }
                "ok"
              }
            } catch (e: Exception) {
              "error:\${e.message ?: "save_failed"}"
            }
          }

          @JavascriptInterface
          fun installApk(apkPath: String): String {
            return try {
              val apkFile = File(apkPath)
              if (!apkFile.exists()) return "error:apk_not_found"
              if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !packageManager.canRequestPackageInstalls()) {
                val permIntent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES).apply {
                  data = Uri.parse("package:\$packageName")
                  addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                startActivity(permIntent)
                return "permission_required"
              }
              val suffix = try {
                val id = resources.getIdentifier("dropshrink_fp_suffix", "string", packageName)
                if (id != 0) getString(id) else ".fileprovider"
              } catch (_: Exception) {
                ".fileprovider"
              }
              val authority = packageName + suffix
              val uri = FileProvider.getUriForFile(this@MainActivity, authority, apkFile)
              val installIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
              }
              startActivity(installIntent)
              "ok"
            } catch (e: Exception) {
              "error:\${e.message ?: "install_failed"}"
            }
          }
        },
        "__DROPSHRINK_ANDROID__"
      )
      bridgeAttached = true
    }
  }

  private fun handleIncomingIntent(intent: Intent?) {
    if (intent == null) return
    val action = intent.action ?: return
    val uris = mutableListOf<Uri>()

    when (action) {
      Intent.ACTION_VIEW -> {
        intent.data?.let { uris.add(it) }
      }
      Intent.ACTION_SEND -> {
        val stream = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
          intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        } else {
          @Suppress("DEPRECATION")
          intent.getParcelableExtra(Intent.EXTRA_STREAM)
        }
        if (stream != null) {
          uris.add(stream)
        } else {
          intent.clipData?.let { clip ->
            for (i in 0 until clip.itemCount) {
              clip.getItemAt(i).uri?.let { uris.add(it) }
            }
          }
        }
      }
      Intent.ACTION_SEND_MULTIPLE -> {
        val streams = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
          intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
        } else {
          @Suppress("DEPRECATION")
          intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
        }
        if (streams != null) {
          uris.addAll(streams)
        } else {
          intent.clipData?.let { clip ->
            for (i in 0 until clip.itemCount) {
              clip.getItemAt(i).uri?.let { uris.add(it) }
            }
          }
        }
      }
    }

    if (uris.isEmpty()) return

    val entries = JSONArray()
    for (uri in uris) {
      val obj = JSONObject()
      obj.put("uri", uri.toString())
      try {
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
          if (cursor.moveToFirst()) {
            val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (nameIdx >= 0 && !cursor.isNull(nameIdx)) {
              obj.put("displayName", cursor.getString(nameIdx))
            }
            val sizeIdx = cursor.getColumnIndex(OpenableColumns.SIZE)
            if (sizeIdx >= 0 && !cursor.isNull(sizeIdx)) {
              obj.put("size", cursor.getLong(sizeIdx))
            }
          }
        }
      } catch (_: Exception) {
      }
      entries.put(obj)
    }

    try {
      val pendingFile = File(cacheDir, "pending_intents.json")
      val existing = if (pendingFile.exists()) {
        try {
          JSONArray(pendingFile.readText())
        } catch (_: Exception) {
          JSONArray()
        }
      } else {
        JSONArray()
      }
      for (i in 0 until entries.length()) {
        existing.put(entries.getJSONObject(i))
      }
      pendingFile.writeText(existing.toString())
    } catch (_: Exception) {
    }

    window.decorView.post {
      findWebView(window.decorView)?.evaluateJavascript(
        "window.dispatchEvent(new CustomEvent('dropshrink:android-intent'));",
        null
      )
    }
  }
}
EOF

echo "✓ Patched $MAIN_KT (native WebView lock, Back handler, and VIEW/SEND intent forwarding)"
