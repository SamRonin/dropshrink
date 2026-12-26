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

# Register network_security_config.xml allowing cleartext ONLY to loopback 127.0.0.1
# so the local HTTP byte-range server can stream seekable preview videos to <video>.
nsc_file = xml_dir / "dropshrink_network_security_config.xml"
nsc_file.write_text(
    '<?xml version="1.0" encoding="utf-8"?>\n'
    '<network-security-config>\n'
    '    <domain-config cleartextTrafficPermitted="true">\n'
    '        <domain includeSubdomains="false">127.0.0.1</domain>\n'
    '        <domain includeSubdomains="false">localhost</domain>\n'
    '    </domain-config>\n'
    '</network-security-config>\n'
)
if "android:networkSecurityConfig=" not in src:
    src = src.replace(
        "<application",
        '<application\n        android:networkSecurityConfig="@xml/dropshrink_network_security_config"',
        1,
    )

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

import android.app.UiModeManager
import android.content.ContentValues
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.provider.Settings
import android.system.Os
import android.view.View
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.InputStreamReader
import java.io.RandomAccessFile
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URLDecoder
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

class MainActivity : TauriActivity() {
  private var cachedWebView: WebView? = null
  private var bridgeAttached = false
  private var mediaServer: ServerSocket? = null
  private var mediaServerPort = 0
  private val mediaServerToken = UUID.randomUUID().toString().replace("-", "")
  private val allowedPreviewVideos = ConcurrentHashMap<String, String>()

  private val folderPicker = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
    if (uri == null) return@registerForActivityResult
    try {
      val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
      contentResolver.takePersistableUriPermission(uri, flags)
    } catch (_: Exception) {
    }
    val uriStr = JSONObject.quote(uri.toString())
    val label = JSONObject.quote(formatTreeLabel(uri))
    dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-folder-picked', { detail: { uri: \$uriStr, label: \$label } }));")
  }

  private fun formatTreeLabel(uri: Uri): String {
    return try {
      val docId = DocumentsContract.getTreeDocumentId(uri)
      val decoded = URLDecoder.decode(docId, "UTF-8")
      val idx = decoded.indexOf(':')
      if (idx >= 0 && idx + 1 < decoded.length) decoded.substring(idx + 1) else decoded
    } catch (_: Exception) {
      uri.toString()
    }
  }

  private fun dispatchJs(script: String) {
    runOnUiThread {
      findWebView(window.decorView)?.evaluateJavascript(script, null)
    }
  }

  private fun isSystemDark(): Boolean {
    val cfg = applicationContext.resources.configuration
    val mask = cfg.uiMode and Configuration.UI_MODE_NIGHT_MASK
    if (mask == Configuration.UI_MODE_NIGHT_YES) return true
    if (mask == Configuration.UI_MODE_NIGHT_NO) return false
    val uiModeManager = getSystemService(UiModeManager::class.java)
    return uiModeManager?.nightMode == UiModeManager.MODE_NIGHT_YES
  }

  private fun applySystemBars(dark: Boolean) {
    val barColor = if (dark) Color.parseColor("#09090B") else Color.parseColor("#F3F4F6")
    window.statusBarColor = barColor
    window.navigationBarColor = barColor
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = !dark
      isAppearanceLightNavigationBars = !dark
    }
  }

  private fun ensureMediaServer(): Int {
    if (mediaServer != null && mediaServerPort > 0) return mediaServerPort
    synchronized(this) {
      if (mediaServer != null && mediaServerPort > 0) return mediaServerPort
      val server = ServerSocket(0, 8, InetAddress.getLoopbackAddress())
      mediaServer = server
      mediaServerPort = server.localPort
      Thread {
        while (!server.isClosed) {
          val client = try {
            server.accept()
          } catch (_: Exception) {
            break
          }
          Thread { handleMediaClient(client) }.start()
        }
      }.apply { isDaemon = true }.start()
      return mediaServerPort
    }
  }

  private fun mimeForPath(path: String): String {
    val ext = path.substringAfterLast('.', "").lowercase()
    return when (ext) {
      "mp4", "m4v" -> "video/mp4"
      "webm" -> "video/webm"
      "mkv" -> "video/x-matroska"
      "mov" -> "video/quicktime"
      "avi" -> "video/x-msvideo"
      "3gp" -> "video/3gpp"
      else -> "application/octet-stream"
    }
  }

  private fun handleMediaClient(socket: Socket) {
    socket.use { s ->
      try {
        s.soTimeout = 10_000
        val reader = BufferedReader(InputStreamReader(s.getInputStream()))
        val requestLine = reader.readLine() ?: return
        val parts = requestLine.split(" ")
        if (parts.size < 2) return
        val method = parts[0].uppercase()
        val rawTarget = parts[1].substringBefore('?')
        var rangeHeader: String? = null
        while (true) {
          val line = reader.readLine() ?: break
          if (line.isEmpty()) break
          if (line.startsWith("Range:", ignoreCase = true)) {
            rangeHeader = line.substringAfter(':').trim()
          }
        }
        val prefix = "/media/\$mediaServerToken/"
        if (!rawTarget.startsWith(prefix)) return
        val id = rawTarget.removePrefix(prefix)
        val filePath = allowedPreviewVideos[id] ?: return
        val file = File(filePath)
        if (!file.isFile) return
        val total = file.length()
        if (total <= 0L) return
        val mime = mimeForPath(filePath)
        var start = 0L
        var end = total - 1L
        var partial = false
        if (rangeHeader != null && rangeHeader.startsWith("bytes=")) {
          val spec = rangeHeader.removePrefix("bytes=").substringBefore(',').trim()
          val bounds = spec.split("-")
          if (bounds.size == 2) {
            if (bounds[0].isNotEmpty()) {
              start = bounds[0].toLongOrNull()?.coerceIn(0L, (total - 1L).coerceAtLeast(0L)) ?: 0L
              if (bounds[1].isNotEmpty()) {
                end = bounds[1].toLongOrNull()?.coerceIn(start, (total - 1L).coerceAtLeast(0L)) ?: (total - 1L)
              }
              partial = true
            } else if (bounds[1].isNotEmpty()) {
              val suffix = bounds[1].toLongOrNull() ?: 0L
              start = (total - suffix).coerceAtLeast(0L)
              end = total - 1L
              partial = true
            }
          }
        }
        val contentLength = (end - start + 1L).coerceAtLeast(0L)
        val out = s.getOutputStream()
        val status = if (partial) "206 Partial Content" else "200 OK"
        val headers = StringBuilder()
          .append("HTTP/1.1 \$status\r\n")
          .append("Content-Type: \$mime\r\n")
          .append("Accept-Ranges: bytes\r\n")
          .append("Content-Length: \$contentLength\r\n")
          .append("Cache-Control: no-store\r\n")
          .append("Connection: close\r\n")
        if (partial) {
          headers.append("Content-Range: bytes \$start-\$end/\$total\r\n")
        }
        headers.append("\r\n")
        out.write(headers.toString().toByteArray(Charsets.UTF_8))
        if (method != "HEAD" && contentLength > 0L) {
          RandomAccessFile(file, "r").use { raf ->
            raf.seek(start)
            val buf = ByteArray(64 * 1024)
            var remaining = contentLength
            while (remaining > 0L) {
              val toRead = minOf(buf.size.toLong(), remaining).toInt()
              val read = raf.read(buf, 0, toRead)
              if (read <= 0) break
              out.write(buf, 0, read)
              remaining -= read
            }
          }
        }
        out.flush()
      } catch (_: Exception) {
      }
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    Os.setenv("DROPSHRINK_NATIVE_LIB_DIR", applicationInfo.nativeLibraryDir, true)
    super.onCreate(savedInstanceState)

    // Match system bars to the actual system theme on launch
    applySystemBars(isSystemDark())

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

    ensureWebViewConfigured(0)
    handleIncomingIntent(intent)
  }

  override fun onResume() {
    super.onResume()
    ensureWebViewConfigured(0)
    if (bridgeAttached) {
      dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-theme'));")
    }
  }

  override fun onDestroy() {
    try {
      mediaServer?.close()
    } catch (_: Exception) {
    }
    super.onDestroy()
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleIncomingIntent(intent)
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-theme'));")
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

  private fun ensureWebViewConfigured(attempt: Int) {
    if (bridgeAttached) return
    val wv = findWebView(window.decorView)
    if (wv != null) {
      configureWebView(wv)
    } else if (attempt < 40) {
      window.decorView.postDelayed({ ensureWebViewConfigured(attempt + 1) }, 80L)
    }
  }

  private fun saveFileToTree(src: File, treeUriStr: String, fileName: String, mimeType: String): String {
    val treeUri = Uri.parse(treeUriStr)
    val docId = DocumentsContract.getTreeDocumentId(treeUri)
    val parentDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
    val createdUri = DocumentsContract.createDocument(contentResolver, parentDocUri, mimeType, fileName)
      ?: return "error:saf_create_failed"
    contentResolver.openOutputStream(createdUri)?.use { out ->
      FileInputStream(src).use { input -> input.copyTo(out, 256 * 1024) }
    } ?: return "error:saf_stream_failed"
    return "ok"
  }

  private fun saveFileToDownloads(src: File, fileName: String, mimeType: String): String {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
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
  }

  private fun configureWebView(wv: WebView) {
    wv.settings.apply {
      setSupportZoom(false)
      builtInZoomControls = false
      displayZoomControls = false
      textZoom = 100
      mediaPlaybackRequiresUserGesture = false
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
          fun pickSaveFolder() {
            runOnUiThread {
              try {
                folderPicker.launch(null)
              } catch (e: Exception) {
                val msg = JSONObject.quote(e.message ?: "picker_failed")
                dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-save-result', { detail: { ok: false, error: \$msg } }));")
              }
            }
          }

          @JavascriptInterface
          fun autoSaveFile(cachePath: String, fileName: String, mimeType: String, treeUri: String): String {
            Thread {
              val res = try {
                val src = File(cachePath)
                if (!src.exists()) {
                  "error:file_not_found"
                } else if (treeUri.startsWith("content://")) {
                  saveFileToTree(src, treeUri, fileName, mimeType)
                } else {
                  saveFileToDownloads(src, fileName, mimeType)
                }
              } catch (e: Exception) {
                "error:\${e.message ?: "save_failed"}"
              }
              val ok = res == "ok"
              val errJson = JSONObject.quote(res)
              val labelJson = JSONObject.quote(
                if (treeUri.startsWith("content://")) formatTreeLabel(Uri.parse(treeUri)) else "Download/DropShrink"
              )
              dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-save-result', { detail: { ok: \$ok, error: \$errJson, folder: \$labelJson } }));")
            }.start()
            return "started"
          }

          @JavascriptInterface
          fun saveToDownloads(cachePath: String, fileName: String, mimeType: String): String {
            return autoSaveFile(cachePath, fileName, mimeType, "")
          }

          @JavascriptInterface
          fun registerPreviewVideo(filePath: String): String {
            return try {
              val f = File(filePath)
              if (!f.isFile) return ""
              val port = ensureMediaServer()
              val id = allowedPreviewVideos.entries.firstOrNull { it.value == filePath }?.key
                ?: UUID.randomUUID().toString().replace("-", "").also { allowedPreviewVideos[it] = filePath }
              "http://127.0.0.1:\$port/media/\$mediaServerToken/\$id"
            } catch (_: Exception) {
              ""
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
      dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-theme'));")
      dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-intent'));")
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
