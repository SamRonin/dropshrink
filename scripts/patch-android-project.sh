#!/usr/bin/env bash
#
# patch-android-project.sh — patches the generated Tauri Android project
# (src-tauri/gen/android) after `npx tauri android init` so that:
#   1. `npx tauri icon assets/icon-manifest.json` installs DropShrink's exact
#      adaptive, round, legacy, and monochrome launcher icons.
#   2. `res/drawable/ic_stat_dropshrink.xml` provides the crisp white
#      monochrome notification icon matching the canonical logo emblem.
#   3. `useLegacyPackaging = true` extracts `libffmpeg.so` & `libffprobe.so`
#      to `nativeLibraryDir` with +x.
#   4. `AndroidManifest.xml` declares `REQUEST_INSTALL_PACKAGES`,
#      `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`,
#      `POST_NOTIFICATIONS`, `WAKE_LOCK`, `CompressionService`
#      (`stopWithTask="false"`), `NotificationActionReceiver`, scoped loopback
#      `network_security_config.xml`, `FileProvider`, `singleTask`, and
#      VIEW/SEND/SEND_MULTIPLE intent filters for video/*, image/*, audio/*.
#   5. Generates shared `SaveHelper.kt`, `CompressionService.kt`,
#      `NotificationActionReceiver.kt`, and hardened `MainActivity.kt` with
#      strict canonical path allowlists, Host/token/thread-pool guards,
#      filename sanitization, MediaStore/SAF cleanup on failure, localized
#      notifications (`fa`/`en`/`ar`), background/swiped-away continuity, and
#      proper Back button handling across all dialogs (incl. UpdateDialog).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
ANDROID_DIR="$REPO_ROOT/src-tauri/gen/android"
GRADLE="$ANDROID_DIR/app/build.gradle.kts"
MANIFEST="$ANDROID_DIR/app/src/main/AndroidManifest.xml"
RES_DIR="$ANDROID_DIR/app/src/main/res"

if [[ ! -f "$GRADLE" ]]; then
  echo "ERROR: $GRADLE not found — did npx tauri android init succeed?" >&2
  exit 1
fi

# 1. Regenerate Android adaptive/legacy launcher icons after `tauri android init`
if [[ -f "$REPO_ROOT/assets/icon-manifest.json" ]]; then
  (cd "$REPO_ROOT" && npx tauri icon assets/icon-manifest.json)
  echo "✓ Regenerated Android launcher icons from assets/icon-manifest.json"
fi

for DENSITY in hdpi mdpi xhdpi xxhdpi xxxhdpi; do
  test -f "$RES_DIR/mipmap-$DENSITY/ic_launcher.png"
done

# 1b. Generate crisp monochrome notification small icon matching the exact logo emblem
mkdir -p "$RES_DIR/drawable"
cat > "$RES_DIR/drawable/ic_stat_dropshrink.xml" << 'XMLEOF'
<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp"
    android:height="24dp"
    android:viewportWidth="1024"
    android:viewportHeight="1024">
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M144.0 226.0 Q144.0 162.0 208.0 162.0 L372.4 162.0 Q396.0 162.0 412.9 178.5 L464.5 228.9 Q482.0 246.0 482.0 270.4 L482.0 356.2 Q482.0 416.0 440.7 372.7 L359.7 288.0 Q352.0 280.0 340.9 280.0 L292.0 280.0 Q266.0 280.0 266.0 306.0 L266.0 344.8 Q266.0 356.0 274.2 363.7 L360.0 444.5 Q404.0 486.0 343.5 486.0 L249.5 486.0 Q228.0 486.0 211.7 472.0 L164.3 431.4 Q144.0 414.0 144.0 387.3 Z" />
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M880.0 226.0 Q880.0 162.0 816.0 162.0 L651.6 162.0 Q628.0 162.0 611.1 178.5 L559.5 228.9 Q542.0 246.0 542.0 270.4 L542.0 356.2 Q542.0 416.0 583.3 372.7 L664.3 288.0 Q672.0 280.0 683.1 280.0 L732.0 280.0 Q758.0 280.0 758.0 306.0 L758.0 344.8 Q758.0 356.0 749.8 363.7 L664.0 444.5 Q620.0 486.0 680.5 486.0 L774.5 486.0 Q796.0 486.0 812.3 472.0 L859.7 431.4 Q880.0 414.0 880.0 387.3 Z" />
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M144.0 798.0 Q144.0 862.0 208.0 862.0 L372.4 862.0 Q396.0 862.0 412.9 845.5 L464.5 795.1 Q482.0 778.0 482.0 753.6 L482.0 667.8 Q482.0 608.0 440.7 651.3 L359.7 736.0 Q352.0 744.0 340.9 744.0 L292.0 744.0 Q266.0 744.0 266.0 718.0 L266.0 679.2 Q266.0 668.0 274.2 660.3 L360.0 579.5 Q404.0 538.0 343.5 538.0 L249.5 538.0 Q228.0 538.0 211.7 552.0 L164.3 592.6 Q144.0 610.0 144.0 636.7 Z" />
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M880.0 798.0 Q880.0 862.0 816.0 862.0 L651.6 862.0 Q628.0 862.0 611.1 845.5 L559.5 795.1 Q542.0 778.0 542.0 753.6 L542.0 667.8 Q542.0 608.0 583.3 651.3 L664.3 736.0 Q672.0 744.0 683.1 744.0 L732.0 744.0 Q758.0 744.0 758.0 718.0 L758.0 679.2 Q758.0 668.0 749.8 660.3 L664.0 579.5 Q620.0 538.0 680.5 538.0 L774.5 538.0 Q796.0 538.0 812.3 552.0 L859.7 592.6 Q880.0 610.0 880.0 636.7 Z" />
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M476 446 H548 A30 30 0 0 1 578 476 V548 A30 30 0 0 1 548 578 H476 A30 30 0 0 1 446 548 V476 A30 30 0 0 1 476 446 Z" />
</vector>
XMLEOF
echo "✓ Generated monochrome notification icon ic_stat_dropshrink.xml"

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
  echo "✓ Patched $GRADLE (useLegacyPackaging = true)"
fi

# 3. Patch AndroidManifest.xml
if [[ -f "$MANIFEST" ]]; then
  python3 - "$MANIFEST" "$RES_DIR/xml" << 'PYEOF'
import re, sys, pathlib

p = pathlib.Path(sys.argv[1])
xml_dir = pathlib.Path(sys.argv[2])
xml_dir.mkdir(parents=True, exist_ok=True)
src = p.read_text()

required_perms = [
    "android.permission.REQUEST_INSTALL_PACKAGES",
    "android.permission.FOREGROUND_SERVICE",
    "android.permission.FOREGROUND_SERVICE_DATA_SYNC",
    "android.permission.POST_NOTIFICATIONS",
    "android.permission.WAKE_LOCK",
]
perm_lines = []
for perm in required_perms:
    if perm not in src:
        perm_lines.append(f'    <uses-permission android:name="{perm}" />')
if perm_lines:
    src = src.replace("<application", "\n".join(perm_lines) + "\n    <application", 1)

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
        additions = []
        if 'path="updates/"' not in px:
            additions.append('    <cache-path name="dropshrink_updates" path="updates/" />')
        if 'path="outputs/"' not in px:
            additions.append('    <cache-path name="dropshrink_outputs" path="outputs/" />')
        if additions:
            px = px.replace("</paths>", "\n".join(additions) + "\n</paths>", 1)
            paths_file.write_text(px)
    else:
        paths_file.write_text(
            '<?xml version="1.0" encoding="utf-8"?>\n'
            '<paths>\n'
            '    <cache-path name="dropshrink_updates" path="updates/" />\n'
            '    <cache-path name="dropshrink_outputs" path="outputs/" />\n'
            '</paths>\n'
        )
else:
    paths_file = xml_dir / "dropshrink_file_paths.xml"
    paths_file.write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<paths>\n'
        '    <cache-path name="dropshrink_updates" path="updates/" />\n'
        '    <cache-path name="dropshrink_outputs" path="outputs/" />\n'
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

if ".CompressionService" not in src:
    service_block = (
        '\n        <service\n'
        '            android:name=".CompressionService"\n'
        '            android:exported="false"\n'
        '            android:stopWithTask="false"\n'
        '            android:foregroundServiceType="dataSync" />\n'
        '        <receiver\n'
        '            android:name=".NotificationActionReceiver"\n'
        '            android:exported="false" />\n'
    )
    src = src.replace("</application>", service_block + "    </application>", 1)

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
                <data android:mimeType="audio/*" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.SEND" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="video/*" />
                <data android:mimeType="image/*" />
                <data android:mimeType="audio/*" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.SEND_MULTIPLE" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="video/*" />
                <data android:mimeType="image/*" />
                <data android:mimeType="audio/*" />
            </intent-filter>"""

    src = src.replace("</activity>", intent_filters + "\n        </activity>", 1)

p.write_text(src)
PYEOF
  echo "✓ Patched $MANIFEST (permissions, service, receiver, FileProvider, intent filters)"
fi

# 4. Generate shared SaveHelper.kt, NotificationActionReceiver.kt, CompressionService.kt, and hardened MainActivity.kt
MAIN_KT="$(find "$ANDROID_DIR/app/src/main/java" -name "MainActivity.kt" | head -n1)"
if [[ -z "$MAIN_KT" || ! -f "$MAIN_KT" ]]; then
  echo "ERROR: MainActivity.kt not found under src-tauri/gen/android/app/src/main/java" >&2
  exit 1
fi
KT_DIR="$(dirname "$MAIN_KT")"
PKG_LINE="$(grep -m1 '^package ' "$MAIN_KT")"

cat > "$KT_DIR/SaveHelper.kt" << EOF
$PKG_LINE

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.URLDecoder
import java.util.UUID

object SaveHelper {
  private val RESERVED_NAMES = setOf(
    "CON", "PRN", "AUX", "NUL",
    "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
    "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"
  )

  fun sanitizeFileName(raw: String, fallback: String = "output"): String {
    val leaf = raw.substringAfterLast('/').substringAfterLast('\\\\')
    val sb = StringBuilder(leaf.length)
    for (ch in leaf) {
      val code = ch.code
      if (code < 0x20 || code == 0x7F || ch in listOf('\u200E', '\u200F', '\u061C', '\uFEFF') || code in 0x202A..0x202E || code in 0x2066..0x2069) {
        continue
      }
      if (ch in listOf('<', '>', ':', '"', '/', '\\\\', '|', '?', '*')) {
        sb.append('_')
      } else {
        sb.append(ch)
      }
    }
    val cleaned = sb.toString().trim('.', ' ').replace("..", "_")
    if (cleaned.isEmpty()) return fallback
    val dot = cleaned.lastIndexOf('.')
    val stem = if (dot > 0) cleaned.substring(0, dot).trim('.', ' ') else cleaned
    val ext = if (dot > 0 && dot + 1 < cleaned.length) {
      cleaned.substring(dot + 1).filter { it.isLetterOrDigit() && it.code < 128 }.lowercase().take(16)
    } else ""
    var safeStem = if (stem.isEmpty()) fallback else stem
    if (safeStem.substringBefore('.').uppercase() in RESERVED_NAMES) {
      safeStem = "_\$safeStem"
    }
    val maxStem = (140 - if (ext.isNotEmpty()) ext.length + 1 else 0).coerceAtLeast(16)
    if (safeStem.length > maxStem) safeStem = safeStem.substring(0, maxStem).trimEnd('.', ' ')
    return if (ext.isNotEmpty()) "\$safeStem.\$ext" else safeStem
  }

  fun mimeForFileName(fileName: String): String {
    return when (fileName.substringAfterLast('.', "").lowercase()) {
      "mp4", "m4v" -> "video/mp4"
      "webm" -> "video/webm"
      "mkv" -> "video/x-matroska"
      "mov" -> "video/quicktime"
      "avi" -> "video/x-msvideo"
      "wmv" -> "video/x-ms-wmv"
      "flv" -> "video/x-flv"
      "ts" -> "video/mp2t"
      "mpg", "mpeg" -> "video/mpeg"
      "3gp" -> "video/3gpp"
      "ogv" -> "video/ogg"
      "jpg", "jpeg" -> "image/jpeg"
      "png" -> "image/png"
      "webp" -> "image/webp"
      "gif" -> "image/gif"
      "bmp" -> "image/bmp"
      "tif", "tiff" -> "image/tiff"
      "avif" -> "image/avif"
      "heic", "heif" -> "image/heic"
      "ico" -> "image/x-icon"
      "tga" -> "image/x-tga"
      "mp3" -> "audio/mpeg"
      "m4a" -> "audio/mp4"
      "aac" -> "audio/aac"
      "ogg" -> "audio/ogg"
      "opus" -> "audio/opus"
      "flac" -> "audio/flac"
      "wav" -> "audio/wav"
      "wma" -> "audio/x-ms-wma"
      "ac3" -> "audio/ac3"
      "aiff" -> "audio/aiff"
      else -> "application/octet-stream"
    }
  }

  fun isInsideDir(file: File, rootDir: File): Boolean {
    return try {
      val rootCanonical = rootDir.canonicalFile.path
      val fileCanonical = file.canonicalFile.path
      val prefix = if (rootCanonical.endsWith(File.separator)) rootCanonical else rootCanonical + File.separator
      fileCanonical.startsWith(prefix) && file.canonicalFile.isFile
    } catch (_: Exception) {
      false
    }
  }

  fun formatTreeLabel(uri: Uri): String {
    return try {
      val docId = DocumentsContract.getTreeDocumentId(uri)
      val decoded = URLDecoder.decode(docId, "UTF-8")
      val idx = decoded.indexOf(':')
      if (idx >= 0 && idx + 1 < decoded.length) decoded.substring(idx + 1) else decoded
    } catch (_: Exception) {
      "DropShrink"
    }
  }

  private fun hasPersistedWritePermission(context: Context, treeUri: Uri): Boolean {
    return try {
      context.contentResolver.persistedUriPermissions.any { it.uri == treeUri && it.isWritePermission }
    } catch (_: Exception) {
      false
    }
  }

  fun saveOutput(context: Context, cachePath: String, rawFileName: String, treeUriStr: String): String {
    val outputsRoot = File(context.cacheDir, "outputs")
    val src = File(cachePath)
    if (!isInsideDir(src, outputsRoot)) {
      return "error:unauthorized_source"
    }
    val safeName = sanitizeFileName(rawFileName, "output")
    val mimeType = mimeForFileName(safeName)
    return try {
      if (treeUriStr.startsWith("content://")) {
        saveFileToTree(context, src, treeUriStr, safeName, mimeType)
      } else {
        saveFileToDownloads(context, src, safeName, mimeType)
      }
    } catch (e: Exception) {
      "error:\${e.message ?: "save_failed"}"
    }
  }

  private fun saveFileToTree(
    context: Context,
    src: File,
    treeUriStr: String,
    fileName: String,
    mimeType: String
  ): String {
    val treeUri = Uri.parse(treeUriStr)
    if (!hasPersistedWritePermission(context, treeUri)) {
      return "error:saf_permission_revoked"
    }
    val resolver = context.contentResolver
    val docId = DocumentsContract.getTreeDocumentId(treeUri)
    val parentDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
    val createdUri = DocumentsContract.createDocument(resolver, parentDocUri, mimeType, fileName)
      ?: return "error:saf_create_failed"
    try {
      val stream = resolver.openOutputStream(createdUri)
        ?: throw IllegalStateException("saf_stream_failed")
      val copied = stream.use { out ->
        FileInputStream(src).use { input -> input.copyTo(out, 256 * 1024) }
      }
      if (copied <= 0L) {
        throw IllegalStateException("saf_empty_write")
      }
      return "ok"
    } catch (e: Exception) {
      try {
        DocumentsContract.deleteDocument(resolver, createdUri)
      } catch (_: Exception) {
      }
      throw e
    }
  }

  private fun saveFileToDownloads(
    context: Context,
    src: File,
    fileName: String,
    mimeType: String
  ): String {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      val resolver = context.contentResolver
      val values = ContentValues().apply {
        put(MediaStore.Downloads.DISPLAY_NAME, fileName)
        put(MediaStore.Downloads.MIME_TYPE, mimeType)
        put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/DropShrink")
        put(MediaStore.Downloads.IS_PENDING, 1)
      }
      val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
        ?: return "error:mediastore_insert_failed"
      try {
        val stream = resolver.openOutputStream(uri)
          ?: throw IllegalStateException("mediastore_stream_failed")
        val copied = stream.use { out ->
          FileInputStream(src).use { input -> input.copyTo(out, 256 * 1024) }
        }
        if (copied <= 0L) {
          throw IllegalStateException("mediastore_empty_write")
        }
        values.clear()
        values.put(MediaStore.Downloads.IS_PENDING, 0)
        val updated = resolver.update(uri, values, null, null)
        if (updated <= 0) {
          throw IllegalStateException("mediastore_finalize_failed")
        }
        "ok"
      } catch (e: Exception) {
        try {
          resolver.delete(uri, null, null)
        } catch (_: Exception) {
        }
        throw e
      }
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
      val part = File(dir, ".dropshrink-\${UUID.randomUUID().toString().replace("-", "")}.part")
      try {
        val copied = FileInputStream(src).use { input ->
          FileOutputStream(part).use { out ->
            val n = input.copyTo(out, 256 * 1024)
            out.fd.sync()
            n
          }
        }
        if (copied <= 0L) {
          throw IllegalStateException("legacy_empty_write")
        }
        if (!part.renameTo(dest)) {
          throw IllegalStateException("legacy_rename_failed")
        }
        "ok"
      } catch (e: Exception) {
        part.delete()
        throw e
      }
    }
  }
}
EOF

cat > "$KT_DIR/NotificationActionReceiver.kt" << EOF
$PKG_LINE

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import java.io.File

class NotificationActionReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    when (intent.action) {
      CompressionService.ACTION_CANCEL_ALL -> {
        try {
          File(context.cacheDir, "cancel_all.flag").writeText("1")
        } catch (_: Exception) {
        }
      }
      CompressionService.ACTION_PAUSE_TOGGLE -> {
        try {
          File(context.cacheDir, "pause_toggle.flag").writeText("1")
        } catch (_: Exception) {
        }
      }
    }
  }
}
EOF

cat > "$KT_DIR/CompressionService.kt" << EOF
$PKG_LINE

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit

class CompressionService : Service() {
  companion object {
    const val CHANNEL_PROGRESS = "dropshrink_progress"
    const val CHANNEL_COMPLETE = "dropshrink_complete"
    const val NOTIF_PROGRESS_ID = 7001
    const val NOTIF_COMPLETE_ID = 7002
    const val ACTION_CANCEL_ALL = "app.dropshrink.desktop.ACTION_CANCEL_ALL"
    const val ACTION_PAUSE_TOGGLE = "app.dropshrink.desktop.ACTION_PAUSE_TOGGLE"
    const val ACTION_SAVE_RESULT = "app.dropshrink.desktop.ACTION_SAVE_RESULT"
  }

  private var scheduler: ScheduledExecutorService? = null
  private var wakeLock: PowerManager.WakeLock? = null
  private var startedAtMs = 0L
  private var sawActive = false
  private var lastLang = "fa"
  private var lastPaused = false
  private var lastThrottle = "none"
  private var lastDone = 0
  private var lastErrors = 0
  private var lastCanceled = 0
  private var lastTotal = 0
  private var savedCount = 0
  private var lastNotifKey = ""

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    startedAtMs = System.currentTimeMillis()
    lastLang = readPreferredLang()
    createChannels()
    acquireWakeLock()
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (intent?.action == ACTION_CANCEL_ALL) {
      try {
        File(cacheDir, "cancel_all.flag").writeText("1")
      } catch (_: Exception) {
      }
    } else if (intent?.action == ACTION_PAUSE_TOGGLE) {
      try {
        File(cacheDir, "pause_toggle.flag").writeText("1")
      } catch (_: Exception) {
      }
    }
    val initial = buildProgressNotification(
      lang = readPreferredLang(),
      fileName = null,
      status = "queued",
      mode = "compress",
      percent = null,
      done = lastDone,
      total = lastTotal,
      etaSecs = null,
      paused = lastPaused,
      throttleLevel = lastThrottle
    )
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      startForeground(NOTIF_PROGRESS_ID, initial, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
    } else {
      startForeground(NOTIF_PROGRESS_ID, initial)
    }
    startPolling()
    return START_NOT_STICKY
  }

  override fun onTaskRemoved(rootIntent: Intent?) {
    // Deliberately do NOT stop here: compression continues seamlessly even
    // after the user swipes DropShrink away from Recents.
    super.onTaskRemoved(rootIntent)
  }

  override fun onDestroy() {
    scheduler?.shutdownNow()
    scheduler = null
    releaseWakeLock()
    super.onDestroy()
  }

  private fun acquireWakeLock() {
    try {
      val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
      if (wakeLock?.isHeld == true) return
      wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "DropShrink::Compression").apply {
        setReferenceCounted(false)
        acquire(2 * 60 * 60 * 1000L) // 2-hour safety ceiling
      }
    } catch (_: Exception) {
    }
  }

  private fun releaseWakeLock() {
    try {
      wakeLock?.let { if (it.isHeld) it.release() }
    } catch (_: Exception) {
    }
    wakeLock = null
  }

  private fun createChannels() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
    val progressChannel = NotificationChannel(
      CHANNEL_PROGRESS,
      when (lastLang) {
        "fa" -> "پیشرفت پردازش"
        "ar" -> "تقدم المعالجة"
        "es" -> "Progreso de procesamiento"
        "fr" -> "Progression du traitement"
        "de" -> "Verarbeitungsfortschritt"
        "tr" -> "İşleme ilerlemesi"
        "ru" -> "Ход обработки"
        "zh" -> "处理进度"
        else -> "Processing progress"
      },
      NotificationManager.IMPORTANCE_LOW
    ).apply {
      setShowBadge(false)
      enableVibration(false)
      setSound(null, null)
    }
    val completeChannel = NotificationChannel(
      CHANNEL_COMPLETE,
      when (lastLang) {
        "fa" -> "اتمام پردازش"
        "ar" -> "اكتمال المعالجة"
        "es" -> "Procesamiento completado"
        "fr" -> "Traitement terminé"
        "de" -> "Verarbeitung abgeschlossen"
        "tr" -> "İşlem tamamlandı"
        "ru" -> "Обработка завершена"
        "zh" -> "处理完成"
        else -> "Processing complete"
      },
      NotificationManager.IMPORTANCE_DEFAULT
    )
    nm.createNotificationChannel(progressChannel)
    nm.createNotificationChannel(completeChannel)
  }

  private fun startPolling() {
    if (scheduler != null) return
    scheduler = Executors.newSingleThreadScheduledExecutor().also { exec ->
      exec.scheduleWithFixedDelay({
        try {
          tick()
        } catch (_: Exception) {
        }
      }, 0L, 350L, TimeUnit.MILLISECONDS)
    }
  }

  private fun readPreferredLang(): String {
    val supported = setOf("fa", "en", "ar", "es", "fr", "de", "tr", "ru", "zh")
    return try {
      val f = File(cacheDir, "android_prefs.json")
      if (f.isFile) {
        val obj = JSONObject(f.readText())
        val l = obj.optString("lang", "")
        if (l in supported) l else lastLang
      } else {
        lastLang
      }
    } catch (_: Exception) {
      lastLang
    }
  }

  private fun processPendingSaves() {
    val dir = File(cacheDir, "pending_saves")
    if (!dir.isDirectory) return
    val files = dir.listFiles()?.filter { it.isFile && it.name.endsWith(".json") } ?: return
    val resultsDir = File(cacheDir, "save_results").apply { mkdirs() }
    for (reqFile in files) {
      try {
        val obj = JSONObject(reqFile.readText())
        reqFile.delete()
        val jobId = obj.optString("jobId", "")
        val generation = obj.optLong("generation", 0L)
        val cachePath = obj.optString("cachePath", "")
        val fileName = obj.optString("fileName", "output")
        val treeUri = obj.optString("treeUri", "")
        val res = SaveHelper.saveOutput(this, cachePath, fileName, treeUri)
        if (res == "ok") {
          savedCount++
        }
        val folderLabel = if (treeUri.startsWith("content://")) {
          SaveHelper.formatTreeLabel(Uri.parse(treeUri))
        } else {
          "Download/DropShrink"
        }
        val outObj = JSONObject().apply {
          put("jobId", jobId)
          put("generation", generation)
          put("ok", res == "ok")
          put("error", res)
          put("folder", folderLabel)
          put("fileName", fileName)
        }
        val resultFile = File(resultsDir, reqFile.name)
        val tmp = File(resultsDir, "\${reqFile.name}.tmp")
        tmp.writeText(outObj.toString())
        tmp.renameTo(resultFile)
        val resultIntent = Intent(ACTION_SAVE_RESULT).apply {
          setPackage(packageName)
          putExtra("jobId", jobId)
          putExtra("generation", generation)
          putExtra("ok", res == "ok")
          putExtra("error", res)
          putExtra("folder", folderLabel)
          putExtra("fileName", fileName)
        }
        sendBroadcast(resultIntent)
      } catch (_: Exception) {
        reqFile.delete()
      }
    }
  }

  private fun tick() {
    processPendingSaves()
    val stateFile = File(cacheDir, "service_state.json")
    val langPref = readPreferredLang()
    lastLang = langPref

    if (!stateFile.isFile) {
      if (System.currentTimeMillis() - startedAtMs > 5000L && !sawActive) {
        finishAndStop(false)
      }
      return
    }

    val obj = JSONObject(stateFile.readText())
    val activeCount = obj.optInt("activeCount", 0)
    val doneCount = obj.optInt("doneCount", 0)
    val errorCount = obj.optInt("errorCount", 0)
    val canceledCount = obj.optInt("canceledCount", 0)
    val totalCount = obj.optInt("totalCount", 0)
    val paused = obj.optBoolean("paused", false)
    val throttleLevel = obj.optString("throttleLevel", "none")
    val currentFile = if (obj.isNull("currentFile")) null else obj.optString("currentFile", "")
    val currentStatus = if (obj.isNull("currentStatus")) "queued" else obj.optString("currentStatus", "queued")
    val currentMode = if (obj.isNull("currentMode")) "compress" else obj.optString("currentMode", "compress")
    val currentPercent = if (obj.isNull("currentPercent")) null else obj.optInt("currentPercent")
    val currentEta = if (obj.isNull("currentEtaSecs")) null else obj.optLong("currentEtaSecs")
    val stateLang = obj.optString("lang", langPref)
    val supported = setOf("fa", "en", "ar", "es", "fr", "de", "tr", "ru", "zh")
    val lang = if (stateLang in supported) stateLang else langPref
    lastLang = lang
    lastPaused = paused
    lastThrottle = throttleLevel

    lastDone = doneCount
    lastErrors = errorCount
    lastCanceled = canceledCount
    lastTotal = totalCount

    if (activeCount > 0) {
      sawActive = true
      val key = "\$lang|\$paused|\$throttleLevel|\$currentFile|\$currentStatus|\$currentMode|\$currentPercent|\$doneCount|\$totalCount|\$currentEta"
      if (key != lastNotifKey) {
        lastNotifKey = key
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        nm?.notify(
          NOTIF_PROGRESS_ID,
          buildProgressNotification(lang, currentFile, currentStatus, currentMode, currentPercent, doneCount, totalCount, currentEta, paused, throttleLevel)
        )
      }
      return
    }

    // No active jobs left: flush any remaining pending saves, then stop cleanly.
    val pendingDir = File(cacheDir, "pending_saves")
    val hasPending = pendingDir.isDirectory && (pendingDir.listFiles()?.any { it.name.endsWith(".json") } == true)
    if (!hasPending && (sawActive || System.currentTimeMillis() - startedAtMs > 4000L)) {
      finishAndStop(sawActive && totalCount > 0)
    }
  }

  private fun finishAndStop(showSummary: Boolean) {
    releaseWakeLock()
    if (showSummary) {
      val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
      nm?.notify(NOTIF_COMPLETE_ID, buildCompleteNotification(lastLang, lastDone, lastErrors, lastCanceled, lastTotal))
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
      stopForeground(STOP_FOREGROUND_REMOVE)
    } else {
      @Suppress("DEPRECATION")
      stopForeground(true)
    }
    stopSelf()
  }

  private fun toFaDigits(input: String): String {
    val fa = charArrayOf('۰', '۱', '۲', '۳', '۴', '۵', '۶', '۷', '۸', '۹')
    val sb = StringBuilder(input.length)
    for (ch in input) {
      if (ch in '0'..'9') sb.append(fa[ch - '0']) else sb.append(ch)
    }
    return sb.toString()
  }

  private fun toArDigits(input: String): String {
    val ar = charArrayOf('٠', '١', '٢', '٣', '٤', '٥', '٦', '٧', '٨', '٩')
    val sb = StringBuilder(input.length)
    for (ch in input) {
      if (ch in '0'..'9') sb.append(ar[ch - '0']) else sb.append(ch)
    }
    return sb.toString()
  }

  private fun fmtNum(n: Int, lang: String): String {
    val s = n.toString()
    return when (lang) {
      "fa" -> toFaDigits(s)
      "ar" -> toArDigits(s)
      else -> s
    }
  }

  private fun fmtEta(secs: Long, lang: String): String {
    val clamped = secs.coerceAtLeast(0L)
    val m = clamped / 60L
    val s = clamped % 60L
    val raw = String.format("%d:%02d", m, s)
    return when (lang) {
      "fa" -> toFaDigits(raw)
      "ar" -> toArDigits(raw)
      else -> raw
    }
  }

  private fun openAppIntent(): PendingIntent {
    val launch = Intent(this, MainActivity::class.java).apply {
      flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
    }
    val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
    return PendingIntent.getActivity(this, 100, launch, piFlags)
  }

  private fun cancelIntent(): PendingIntent {
    val cancel = Intent(this, NotificationActionReceiver::class.java).apply {
      action = ACTION_CANCEL_ALL
    }
    val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
    return PendingIntent.getBroadcast(this, 101, cancel, piFlags)
  }

  private fun pauseToggleIntent(): PendingIntent {
    val toggle = Intent(this, NotificationActionReceiver::class.java).apply {
      action = ACTION_PAUSE_TOGGLE
    }
    val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
    return PendingIntent.getBroadcast(this, 102, toggle, piFlags)
  }

  private fun buildProgressNotification(
    lang: String,
    fileName: String?,
    status: String,
    mode: String,
    percent: Int?,
    done: Int,
    total: Int,
    etaSecs: Long?,
    paused: Boolean,
    throttleLevel: String
  ): Notification {
    val isFa = lang == "fa"
    val isAr = lang == "ar"
    val isConvert = mode == "convert"
    val isFinalizing = status == "processing" && (percent ?: 0) >= 98
    val title = when {
      paused -> when (lang) {
        "fa" -> "صف موقتاً متوقف شده"
        "ar" -> "القائمة متوقفة مؤقتاً"
        "es" -> "Cola en pausa"
        "fr" -> "File en pause"
        "de" -> "Warteschlange pausiert"
        "tr" -> "Kuyruk duraklatıldı"
        "ru" -> "Очередь на паузе"
        "zh" -> "队列已暂停"
        else -> "Queue paused"
      }
      status == "importing" -> when (lang) {
        "fa" -> "در حال آماده‌سازی فایل…"
        "ar" -> "جارٍ تحضير الملف…"
        "es" -> "Preparando archivo…"
        "fr" -> "Préparation du fichier…"
        "de" -> "Datei wird vorbereitet…"
        "tr" -> "Dosya hazırlanıyor…"
        "ru" -> "Подготовка файла…"
        "zh" -> "正在准备文件…"
        else -> "Preparing file…"
      }
      status == "probing" -> when (lang) {
        "fa" -> "در حال بررسی مشخصات…"
        "ar" -> "جارٍ تحليل الملف…"
        "es" -> "Analizando archivo…"
        "fr" -> "Analyse du fichier…"
        "de" -> "Datei wird analysiert…"
        "tr" -> "Dosya inceleniyor…"
        "ru" -> "Анализ файла…"
        "zh" -> "正在分析文件…"
        else -> "Analyzing file…"
      }
      status == "canceling" -> when (lang) {
        "fa" -> "در حال لغو…"
        "ar" -> "جارٍ الإلغاء…"
        "es" -> "Cancelando…"
        "fr" -> "Annulation…"
        "de" -> "Abbruch…"
        "tr" -> "İptal ediliyor…"
        "ru" -> "Отмена…"
        "zh" -> "正在取消…"
        else -> "Canceling…"
      }
      status == "queued" -> when (lang) {
        "fa" -> "در صف پردازش…"
        "ar" -> "في انتظار المعالجة…"
        "es" -> "En cola…"
        "fr" -> "En attente…"
        "de" -> "In Warteschlange…"
        "tr" -> "Sırada…"
        "ru" -> "В очереди…"
        "zh" -> "排队中…"
        else -> "Waiting in queue…"
      }
      isFinalizing -> when (lang) {
        "fa" -> "در حال نهایی‌سازی…"
        "ar" -> "جارٍ الإنهاء…"
        "es" -> "Finalizando…"
        "fr" -> "Finalisation…"
        "de" -> "Abschluss…"
        "tr" -> "Tamamlanıyor…"
        "ru" -> "Завершение…"
        "zh" -> "正在收尾…"
        else -> "Finalizing…"
      }
      else -> if (isConvert) {
        when (lang) {
          "fa" -> "در حال تبدیل فرمت"
          "ar" -> "جارٍ تحويل الصيغة"
          "es" -> "Convirtiendo archivo"
          "fr" -> "Conversion en cours"
          "de" -> "Konvertiere Datei"
          "tr" -> "Dönüştürülüyor"
          "ru" -> "Конвертация файла"
          "zh" -> "正在转换格式"
          else -> "Converting file"
        }
      } else {
        when (lang) {
          "fa" -> "در حال فشرده‌سازی"
          "ar" -> "جارٍ الضغط"
          "es" -> "Comprimiendo archivo"
          "fr" -> "Compression en cours"
          "de" -> "Komprimiere Datei"
          "tr" -> "Sıkıştırılıyor"
          "ru" -> "Сжатие файла"
          "zh" -> "正在压缩"
          else -> "Compressing file"
        }
      }
    }

    val titleWithPct = if (percent != null && status == "processing" && !isFinalizing) {
      when {
        isFa || isAr -> "\$title · \${fmtNum(percent, lang)}٪"
        else -> "\$title · \${percent}%"
      }
    } else {
      title
    }

    val bodyParts = mutableListOf<String>()
    if (!fileName.isNullOrBlank()) bodyParts.add(fileName)
    if (etaSecs != null && etaSecs > 0L && status == "processing" && (percent ?: 0) >= 2) {
      bodyParts.add(
        when (lang) {
          "fa" -> "\${fmtEta(etaSecs, lang)} باقی‌مانده"
          "ar" -> "المتبقي \${fmtEta(etaSecs, lang)}"
          "es" -> "\${fmtEta(etaSecs, lang)} restante"
          "fr" -> "\${fmtEta(etaSecs, lang)} restant"
          "de" -> "\${fmtEta(etaSecs, lang)} übrig"
          "tr" -> "\${fmtEta(etaSecs, lang)} kaldı"
          "ru" -> "осталось \${fmtEta(etaSecs, lang)}"
          "zh" -> "剩余 \${fmtEta(etaSecs, lang)}"
          else -> "\${fmtEta(etaSecs, lang)} left"
        }
      )
    }
    if (throttleLevel == "moderate" || throttleLevel == "severe") {
      bodyParts.add(
        when (lang) {
          "fa" -> "کاهش سرعت برای خنک ماندن دستگاه"
          "ar" -> "تم تقليل السرعة للحفاظ على برودة الجهاز"
          "es" -> "Velocidad reducida por temperatura"
          "fr" -> "Vitesse réduite (température)"
          "de" -> "Gedrosselt wegen Temperatur"
          "tr" -> "Sıcaklık nedeniyle yavaşlatıldı"
          "ru" -> "Снижена скорость (температура)"
          "zh" -> "因设备温度已降速"
          else -> "Throttled for device temperature"
        }
      )
    }
    val bodyText = if (bodyParts.isEmpty()) {
      when (lang) {
        "fa" -> "پردازش به‌صورت آفلاین ادامه دارد"
        "ar" -> "تستمر المعالجة بدون إنترنت"
        "es" -> "El procesamiento continúa sin conexión"
        "fr" -> "Le traitement continue hors ligne"
        "de" -> "Verarbeitung läuft offline weiter"
        "tr" -> "İşleme çevrimdışı devam ediyor"
        "ru" -> "Обработка продолжается офлайн"
        "zh" -> "正在离线继续处理"
        else -> "Processing continues offline"
      }
    } else {
      bodyParts.joinToString(" · ")
    }

    val subText = if (total > 0) {
      when (lang) {
        "fa" -> "\${fmtNum(done, lang)} از \${fmtNum(total, lang)}"
        "ar" -> "\${fmtNum(done, lang)} من \${fmtNum(total, lang)}"
        else -> "\$done / \$total"
      }
    } else null

    val indeterminate = percent == null || status != "processing"
    val cancelLabel = when (lang) {
      "fa" -> "لغو همه"
      "ar" -> "إلغاء الكل"
      "es" -> "Cancelar todo"
      "fr" -> "Tout annuler"
      "de" -> "Alle abbrechen"
      "tr" -> "Tümünü iptal et"
      "ru" -> "Отменить все"
      "zh" -> "全部取消"
      else -> "Cancel all"
    }
    val pauseLabel = if (paused) {
      when (lang) {
        "fa" -> "ادامه صف"
        "ar" -> "استئناف القائمة"
        "es" -> "Reanudar"
        "fr" -> "Reprendre"
        "de" -> "Fortsetzen"
        "tr" -> "Devam et"
        "ru" -> "Продолжить"
        "zh" -> "恢复队列"
        else -> "Resume queue"
      }
    } else {
      when (lang) {
        "fa" -> "توقف صف"
        "ar" -> "إيقاف مؤقت"
        "es" -> "Pausar"
        "fr" -> "Pause"
        "de" -> "Pausieren"
        "tr" -> "Duraklat"
        "ru" -> "Пауза"
        "zh" -> "暂停队列"
        else -> "Pause queue"
      }
    }

    val builder = NotificationCompat.Builder(this, CHANNEL_PROGRESS)
      .setSmallIcon(R.drawable.ic_stat_dropshrink)
      .setColor(Color.parseColor("#3DF9CA"))
      .setContentTitle(titleWithPct)
      .setContentText(bodyText)
      .setOnlyAlertOnce(true)
      .setOngoing(true)
      .setCategory(NotificationCompat.CATEGORY_PROGRESS)
      .setContentIntent(openAppIntent())
      .setProgress(100, (percent ?: 0).coerceIn(0, 100), indeterminate)
      .addAction(0, pauseLabel, pauseToggleIntent())
      .addAction(0, cancelLabel, cancelIntent())

    if (subText != null) builder.setSubText(subText)
    return builder.build()
  }

  private fun buildCompleteNotification(
    lang: String,
    done: Int,
    errors: Int,
    canceled: Int,
    total: Int
  ): Notification {
    val isFa = lang == "fa"
    val isAr = lang == "ar"
    val title = when {
      errors > 0 && done == 0 -> when (lang) {
        "fa" -> "پردازش با خطا متوقف شد"
        "ar" -> "فشلت المعالجة"
        "es" -> "El procesamiento falló"
        "fr" -> "Échec du traitement"
        "de" -> "Verarbeitung fehlgeschlagen"
        "tr" -> "İşleme başarısız"
        "ru" -> "Ошибка обработки"
        "zh" -> "处理失败"
        else -> "Processing failed"
      }
      canceled > 0 && done == 0 -> when (lang) {
        "fa" -> "پردازش لغو شد"
        "ar" -> "تم إلغاء المعالجة"
        "es" -> "Procesamiento cancelado"
        "fr" -> "Traitement annulé"
        "de" -> "Verarbeitung abgebrochen"
        "tr" -> "İşleme iptal edildi"
        "ru" -> "Обработка отменена"
        "zh" -> "处理已取消"
        else -> "Processing canceled"
      }
      errors > 0 -> when (lang) {
        "fa" -> "پردازش کامل شد (با چند خطا)"
        "ar" -> "اكتملت المعالجة مع أخطاء"
        "es" -> "Completado con errores"
        "fr" -> "Terminé avec des erreurs"
        "de" -> "Mit Fehlern abgeschlossen"
        "tr" -> "Hatalarla tamamlandı"
        "ru" -> "Завершено с ошибками"
        "zh" -> "完成（含错误）"
        else -> "Completed with errors"
      }
      else -> when (lang) {
        "fa" -> "پردازش کامل شد"
        "ar" -> "اكتملت المعالجة"
        "es" -> "Procesamiento completado"
        "fr" -> "Traitement terminé"
        "de" -> "Verarbeitung abgeschlossen"
        "tr" -> "İşlem tamamlandı"
        "ru" -> "Обработка завершена"
        "zh" -> "处理完成"
        else -> "Processing complete"
      }
    }
    val details = mutableListOf<String>()
    if (done > 0) {
      details.add(
        when (lang) {
          "fa" -> "\${fmtNum(done, lang)} فایل موفق"
          "ar" -> "نجح \${fmtNum(done, lang)}"
          "es" -> "\$done correctos"
          "fr" -> "\$done réussi(s)"
          "de" -> "\$done erfolgreich"
          "tr" -> "\$done başarılı"
          "ru" -> "успешно: \$done"
          "zh" -> "成功 \$done"
          else -> "\$done succeeded"
        }
      )
    }
    if (errors > 0) {
      details.add(
        when (lang) {
          "fa" -> "\${fmtNum(errors, lang)} خطا"
          "ar" -> "فشل \${fmtNum(errors, lang)}"
          "es" -> "\$errors fallidos"
          "fr" -> "\$errors échec(s)"
          "de" -> "\$errors fehlgeschlagen"
          "tr" -> "\$errors hatalı"
          "ru" -> "ошибок: \$errors"
          "zh" -> "失败 \$errors"
          else -> "\$errors failed"
        }
      )
    }
    if (canceled > 0) {
      details.add(
        when (lang) {
          "fa" -> "\${fmtNum(canceled, lang)} لغوشده"
          "ar" -> "ملغى \${fmtNum(canceled, lang)}"
          "es" -> "\$canceled cancelados"
          "fr" -> "\$canceled annulé(s)"
          "de" -> "\$canceled abgebrochen"
          "tr" -> "\$canceled iptal"
          "ru" -> "отменено: \$canceled"
          "zh" -> "已取消 \$canceled"
          else -> "\$canceled canceled"
        }
      )
    }
    if (details.isEmpty()) {
      details.add(
        when (lang) {
          "fa" -> "\${fmtNum(total, lang)} فایل بررسی شد"
          "ar" -> "تمت معالجة \${fmtNum(total, lang)}"
          else -> "\$total processed"
        }
      )
    }
    if (savedCount > 0) {
      details.add(
        when (lang) {
          "fa" -> "ذخیره شد در پوشه DropShrink"
          "ar" -> "تم الحفظ في مجلد DropShrink"
          "es" -> "Guardado en DropShrink"
          "fr" -> "Enregistré dans DropShrink"
          "de" -> "In DropShrink gespeichert"
          "tr" -> "DropShrink klasörüne kaydedildi"
          "ru" -> "Сохранено в DropShrink"
          "zh" -> "已保存到 DropShrink"
          else -> "Saved to DropShrink folder"
        }
      )
    }

    return NotificationCompat.Builder(this, CHANNEL_COMPLETE)
      .setSmallIcon(R.drawable.ic_stat_dropshrink)
      .setColor(Color.parseColor("#3DF9CA"))
      .setContentTitle(title)
      .setContentText(details.joinToString(" · "))
      .setAutoCancel(true)
      .setContentIntent(openAppIntent())
      .build()
  }
}
EOF

cat > "$MAIN_KT" << EOF
$PKG_LINE

import android.Manifest
import android.app.ActivityManager
import android.app.UiModeManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.PowerManager
import android.os.StatFs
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
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.io.RandomAccessFile
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.MessageDigest
import java.util.Collections
import java.util.LinkedHashMap
import java.util.UUID
import java.util.concurrent.Executors

class MainActivity : TauriActivity() {
  private var cachedWebView: WebView? = null
  private var bridgeAttached = false
  private var lastAppliedDark: Boolean? = null
  private var mediaServer: ServerSocket? = null
  private var mediaServerPort = 0
  private val mediaServerToken = UUID.randomUUID().toString().replace("-", "")
  private val mediaPool = Executors.newFixedThreadPool(8)
  private val pendingIntentLock = Any()
  private var thermalListener: Any? = null
  private var saveResultReceiver: BroadcastReceiver? = null
  private val saveResultRegistered = java.util.concurrent.atomic.AtomicBoolean(false)

  // LRU-capped allowlist (max 24 preview media paths) preventing unbounded growth.
  private val allowedPreviewMedia: MutableMap<String, String> = Collections.synchronizedMap(
    object : LinkedHashMap<String, String>(24, 0.75f, true) {
      override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, String>?): Boolean {
        return size > 24
      }
    }
  )

  // Session allowlist of zero-copy input paths resolved natively from OS intents
  // (never populated by arbitrary JS strings).
  private val allowedDirectInputs: MutableMap<String, Boolean> = Collections.synchronizedMap(
    object : LinkedHashMap<String, Boolean>(64, 0.75f, true) {
      override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Boolean>?): Boolean {
        return size > 64
      }
    }
  )

  private val notificationPermission = registerForActivityResult(
    ActivityResultContracts.RequestPermission()
  ) { }

  private val folderPicker = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
    if (uri == null) return@registerForActivityResult
    try {
      val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
      contentResolver.takePersistableUriPermission(uri, flags)
    } catch (_: Exception) {
    }
    val uriStr = JSONObject.quote(uri.toString())
    val label = JSONObject.quote(SaveHelper.formatTreeLabel(uri))
    dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-folder-picked', { detail: { uri: \$uriStr, label: \$label } }));")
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
    if (lastAppliedDark == dark) return
    lastAppliedDark = dark
    val barColor = if (dark) Color.parseColor("#09090B") else Color.parseColor("#F3F4F6")
    window.setBackgroundDrawable(ColorDrawable(barColor))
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
      // Bind explicitly to IPv4 loopback 127.0.0.1 so URL host & socket family always match.
      val server = ServerSocket(0, 32, InetAddress.getByName("127.0.0.1"))
      mediaServer = server
      mediaServerPort = server.localPort
      Thread {
        while (!server.isClosed) {
          val client = try {
            server.accept()
          } catch (_: Exception) {
            break
          }
          try {
            mediaPool.execute { handleMediaClient(client) }
          } catch (_: Exception) {
            try { client.close() } catch (_: Exception) {}
          }
        }
      }.apply { isDaemon = true }.start()
      return mediaServerPort
    }
  }

  private fun isAllowedPreviewPath(file: File): Boolean {
    if (SaveHelper.isInsideDir(file, File(cacheDir, "imports")) ||
      SaveHelper.isInsideDir(file, File(cacheDir, "outputs")) ||
      SaveHelper.isInsideDir(file, File(cacheDir, "previews"))
    ) {
      return true
    }
    return try {
      val canonical = file.canonicalPath
      allowedDirectInputs.containsKey(canonical) && file.canonicalFile.isFile
    } catch (_: Exception) {
      false
    }
  }

  private fun writeHttpError(out: java.io.OutputStream, code: String, extraHeaders: String = "") {
    val body = "\$code\r\n"
    val resp = "HTTP/1.1 \$code\r\nContent-Type: text/plain\r\nContent-Length: \${body.toByteArray().size}\r\n\$extraHeaders" + "Connection: close\r\n\r\n\$body"
    try {
      out.write(resp.toByteArray(Charsets.UTF_8))
      out.flush()
    } catch (_: Exception) {
    }
  }

  private fun handleMediaClient(socket: Socket) {
    socket.use { s ->
      try {
        s.soTimeout = 15_000
        s.tcpNoDelay = true
        val reader = BufferedReader(InputStreamReader(s.getInputStream()))
        val out = s.getOutputStream()
        val requestLine = reader.readLine() ?: return
        val parts = requestLine.split(" ")
        if (parts.size < 2) {
          writeHttpError(out, "400 Bad Request")
          return
        }
        val method = parts[0].uppercase()
        if (method != "GET" && method != "HEAD" && method != "OPTIONS") {
          writeHttpError(out, "405 Method Not Allowed")
          return
        }
        val rawTarget = parts[1].substringBefore('?')
        var rangeHeader: String? = null
        var hostHeader: String? = null
        var originHeader: String? = null
        var headerCount = 0
        while (headerCount < 64) {
          val line = reader.readLine() ?: break
          if (line.isEmpty()) break
          headerCount++
          if (line.startsWith("Range:", ignoreCase = true)) {
            rangeHeader = line.substringAfter(':').trim()
          } else if (line.startsWith("Host:", ignoreCase = true)) {
            hostHeader = line.substringAfter(':').trim().lowercase()
          } else if (line.startsWith("Origin:", ignoreCase = true)) {
            originHeader = line.substringAfter(':').trim().lowercase()
          }
        }
        val expectedHostA = "127.0.0.1:\$mediaServerPort"
        val expectedHostB = "localhost:\$mediaServerPort"
        if (hostHeader != expectedHostA && hostHeader != expectedHostB) {
          writeHttpError(out, "403 Forbidden")
          return
        }
        val allowedOrigin = when (originHeader) {
          "http://tauri.localhost", "https://tauri.localhost", "http://localhost:1420" -> originHeader
          else -> null
        }
        val corsHeaders = if (allowedOrigin != null) {
          "Access-Control-Allow-Origin: \$allowedOrigin\r\nVary: Origin\r\nAccess-Control-Allow-Headers: Range\r\nAccess-Control-Expose-Headers: Content-Range, Accept-Ranges, Content-Length\r\n"
        } else {
          ""
        }
        if (method == "OPTIONS") {
          val preflight = "HTTP/1.1 204 No Content\r\n\$corsHeaders" + "Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nConnection: close\r\n\r\n"
          out.write(preflight.toByteArray(Charsets.UTF_8))
          out.flush()
          return
        }

        val segs = rawTarget.split("/")
        // Expected: ["", "media", "<token>", "<id>"]
        if (segs.size != 4 || segs[1] != "media") {
          writeHttpError(out, "404 Not Found")
          return
        }
        val tokenOk = MessageDigest.isEqual(
          segs[2].toByteArray(Charsets.UTF_8),
          mediaServerToken.toByteArray(Charsets.UTF_8)
        )
        if (!tokenOk) {
          writeHttpError(out, "403 Forbidden")
          return
        }

        val id = segs[3]
        val filePath = allowedPreviewMedia[id]
        if (filePath == null) {
          writeHttpError(out, "404 Not Found")
          return
        }
        val file = File(filePath)
        if (!isAllowedPreviewPath(file)) {
          writeHttpError(out, "403 Forbidden")
          return
        }
        val total = file.length()
        if (total <= 0L) {
          writeHttpError(out, "404 Not Found")
          return
        }
        val mime = SaveHelper.mimeForFileName(file.name)
        var start = 0L
        var end = total - 1L
        var partial = false
        if (rangeHeader != null && rangeHeader.startsWith("bytes=")) {
          val spec = rangeHeader.removePrefix("bytes=").substringBefore(',').trim()
          val bounds = spec.split("-")
          if (bounds.size == 2) {
            if (bounds[0].isNotEmpty()) {
              val reqStart = bounds[0].toLongOrNull()
              if (reqStart == null || reqStart >= total) {
                writeHttpError(out, "416 Range Not Satisfiable", "Content-Range: bytes */\$total\r\n")
                return
              }
              start = reqStart.coerceAtLeast(0L)
              end = if (bounds[1].isNotEmpty()) {
                (bounds[1].toLongOrNull() ?: (total - 1L)).coerceIn(start, total - 1L)
              } else {
                total - 1L
              }
              partial = true
            } else if (bounds[1].isNotEmpty()) {
              val suffix = bounds[1].toLongOrNull() ?: 0L
              if (suffix <= 0L) {
                writeHttpError(out, "416 Range Not Satisfiable", "Content-Range: bytes */\$total\r\n")
                return
              }
              start = (total - suffix).coerceAtLeast(0L)
              end = total - 1L
              partial = true
            }
          }
        }
        val contentLength = (end - start + 1L).coerceAtLeast(0L)
        val status = if (partial) "206 Partial Content" else "200 OK"
        val headers = StringBuilder()
          .append("HTTP/1.1 \$status\r\n")
          .append("Content-Type: \$mime\r\n")
          .append("Accept-Ranges: bytes\r\n")
          .append("Content-Length: \$contentLength\r\n")
          .append("Cache-Control: no-store\r\n")
          .append("X-Content-Type-Options: nosniff\r\n")
          .append(corsHeaders)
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

    applySystemBars(isSystemDark())
    writeDeviceCapabilities()
    registerThermalListener()
    registerSaveResultReceiver()

    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val wv = findWebView(window.decorView)
        if (wv != null) {
          wv.evaluateJavascript(
            "(function(){var d=document.querySelector('[role=\"dialog\"]');if(!d)return 'exit';window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));return 'handled';})()"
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
    writeDeviceCapabilities()
    if (bridgeAttached) {
      dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-theme'));")
    }
  }

  override fun onDestroy() {
    unregisterThermalListener()
    unregisterSaveResultReceiver()
    try { mediaServer?.close() } catch (_: Exception) {}
    try { mediaPool.shutdownNow() } catch (_: Exception) {}
    allowedPreviewMedia.clear()
    super.onDestroy()
  }

  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    writeDeviceCapabilities()
    dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-theme'));")
  }

  private fun registerSaveResultReceiver() {
    if (saveResultRegistered.getAndSet(true)) return
    val receiver = object : BroadcastReceiver() {
      override fun onReceive(context: Context, intent: Intent) {
        val jobId = JSONObject.quote(intent.getStringExtra("jobId") ?: "")
        val generation = intent.getLongExtra("generation", 0L)
        val ok = intent.getBooleanExtra("ok", false)
        val err = JSONObject.quote(intent.getStringExtra("error") ?: "")
        val folder = JSONObject.quote(intent.getStringExtra("folder") ?: "Download/DropShrink")
        val fileName = JSONObject.quote(intent.getStringExtra("fileName") ?: "")
        dispatchJs(
          "window.dispatchEvent(new CustomEvent('dropshrink:android-save-result', { detail: { jobId: \$jobId, generation: \$generation, ok: \$ok, error: \$err, folder: \$folder, fileName: \$fileName } }));"
        )
      }
    }
    saveResultReceiver = receiver
    val filter = IntentFilter(CompressionService.ACTION_SAVE_RESULT)
    try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
      } else {
        @Suppress("UnspecifiedRegisterReceiverFlag")
        registerReceiver(receiver, filter)
      }
    } catch (_: Exception) {
      saveResultRegistered.set(false)
    }
  }

  private fun unregisterSaveResultReceiver() {
    val receiver = saveResultReceiver ?: return
    if (saveResultRegistered.getAndSet(false)) {
      try { unregisterReceiver(receiver) } catch (_: Exception) {}
    }
    saveResultReceiver = null
  }

  private fun registerThermalListener() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
    try {
      val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
      val listener = PowerManager.OnThermalStatusChangedListener { status ->
        writeDeviceCapabilities(status)
      }
      pm.addThermalStatusListener(listener)
      thermalListener = listener
    } catch (_: Exception) {
    }
  }

  private fun unregisterThermalListener() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
    val listener = thermalListener as? PowerManager.OnThermalStatusChangedListener ?: return
    try {
      val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager
      pm?.removeThermalStatusListener(listener)
    } catch (_: Exception) {
    }
    thermalListener = null
  }

  private fun writeDeviceCapabilities(thermalOverride: Int? = null) {
    Thread {
      try {
        val am = getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
        val memInfo = ActivityManager.MemoryInfo()
        am?.getMemoryInfo(memInfo)
        val freeStorageMb = try {
          StatFs(cacheDir.absolutePath).availableBytes / (1024L * 1024L)
        } catch (_: Exception) {
          0L
        }
        val thermalStatus = thermalOverride ?: if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
          try {
            val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager
            pm?.currentThermalStatus ?: 0
          } catch (_: Exception) {
            0
          }
        } else {
          0
        }

        val hwEncoders = JSONArray()
        val seenCodecs = mutableSetOf<String>()
        try {
          val list = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos
          for (info in list) {
            if (!info.isEncoder) continue
            val isHw = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
              info.isHardwareAccelerated && !info.isSoftwareOnly
            } else {
              val n = info.name.lowercase()
              !n.startsWith("omx.google.") && !n.startsWith("c2.android.")
            }
            if (!isHw) continue
            for (mime in info.supportedTypes) {
              val (ffmpegEnc, codecKey) = when (mime.lowercase()) {
                "video/avc" -> "h264_mediacodec" to "h264"
                "video/hevc" -> "hevc_mediacodec" to "hevc"
                else -> continue
              }
              if (!seenCodecs.add(ffmpegEnc)) continue
              val caps = try { info.getCapabilitiesForType(mime) } catch (_: Exception) { continue }
              val vc = caps.videoCapabilities
              val formats = JSONArray()
              for (cf in caps.colorFormats) {
                if (cf == MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420SemiPlanar) {
                  formats.put("nv12")
                } else if (cf == MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Planar) {
                  formats.put("yuv420p")
                }
              }
              val entry = JSONObject().apply {
                put("encoder", ffmpegEnc)
                put("codecName", info.name)
                put("codec", codecKey)
                put("hardwareAccelerated", true)
                if (vc != null) {
                  put("maxWidth", vc.supportedWidths.upper)
                  put("maxHeight", vc.supportedHeights.upper)
                }
                put("pixelFormats", formats)
              }
              hwEncoders.put(entry)
            }
          }
        } catch (_: Exception) {
        }

        val payload = JSONObject().apply {
          put("isAndroid", true)
          put("cpuCores", Runtime.getRuntime().availableProcessors().coerceAtLeast(1))
          put("totalRamMb", memInfo.totalMem / (1024L * 1024L))
          put("availableRamMb", memInfo.availMem / (1024L * 1024L))
          put("freeStorageMb", freeStorageMb)
          put("lowRamDevice", am?.isLowRamDevice ?: false)
          put("thermalStatus", thermalStatus)
          put("hwEncoders", hwEncoders)
          put("updatedAtMs", System.currentTimeMillis())
        }
        val target = File(cacheDir, "android_device_caps.json")
        val tmp = File(cacheDir, "android_device_caps.json.tmp")
        tmp.writeText(payload.toString())
        tmp.renameTo(target)
      } catch (_: Exception) {
      }
    }.start()
  }

  private fun tryResolveDirectPath(uri: Uri): String? {
    return try {
      val dataRoot = File(applicationInfo.dataDir).canonicalPath
      val candidate: String? = when {
        uri.scheme.equals("file", ignoreCase = true) -> uri.path
        uri.scheme.equals("content", ignoreCase = true) && uri.authority == "com.android.externalstorage.documents" -> {
          val docId = DocumentsContract.getDocumentId(uri)
          val parts = docId.split(":", limit = 2)
          if (parts.size == 2 && parts[0].equals("primary", ignoreCase = true)) {
            File(Environment.getExternalStorageDirectory(), parts[1]).path
          } else null
        }
        uri.scheme.equals("content", ignoreCase = true) -> {
          var found: String? = null
          contentResolver.query(uri, arrayOf(MediaStore.MediaColumns.DATA), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
              val idx = cursor.getColumnIndex(MediaStore.MediaColumns.DATA)
              if (idx >= 0 && !cursor.isNull(idx)) {
                found = cursor.getString(idx)
              }
            }
          }
          found
        }
        else -> null
      }
      if (candidate.isNullOrBlank()) return null
      val f = File(candidate).canonicalFile
      if (!f.path.startsWith(dataRoot) && f.isFile && f.canRead() && f.length() > 0L) {
        f.path
      } else {
        null
      }
    } catch (_: Exception) {
      null
    }
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleIncomingIntent(intent)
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

  private fun maybeRequestNotificationPermission() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      val granted = ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
      if (!granted) {
        runOnUiThread {
          try { notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS) } catch (_: Exception) {}
        }
      }
    }
  }

  private fun configureWebView(wv: WebView) {
    wv.settings.apply {
      setSupportZoom(false)
      builtInZoomControls = false
      displayZoomControls = false
      textZoom = 100
      mediaPlaybackRequiresUserGesture = false
      allowFileAccess = false
      allowContentAccess = false
    }
    wv.overScrollMode = View.OVER_SCROLL_NEVER
    wv.isVerticalScrollBarEnabled = false
    wv.isHorizontalScrollBarEnabled = false
    wv.isLongClickable = false
    wv.setOnLongClickListener { true }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      try {
        // Keep the UI renderer responsive while FFmpeg runs in background service,
        // while allowing the OS to waive priority whenever the activity is hidden.
        wv.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, true)
      } catch (_: Exception) {
      }
    }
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
          fun startCompressionService() {
            maybeRequestNotificationPermission()
            writeDeviceCapabilities()
            try {
              val svc = Intent(this@MainActivity, CompressionService::class.java)
              ContextCompat.startForegroundService(this@MainActivity, svc)
            } catch (_: Exception) {
            }
          }

          @JavascriptInterface
          fun shareFile(cachePath: String, rawFileName: String): String {
            return try {
              val outputsRoot = File(cacheDir, "outputs")
              val src = File(cachePath)
              if (!SaveHelper.isInsideDir(src, outputsRoot)) {
                return "error:unauthorized_share"
              }
              val suffix = try {
                val id = resources.getIdentifier("dropshrink_fp_suffix", "string", packageName)
                if (id != 0) getString(id) else ".fileprovider"
              } catch (_: Exception) {
                ".fileprovider"
              }
              val uri = FileProvider.getUriForFile(this@MainActivity, packageName + suffix, src)
              val safeName = SaveHelper.sanitizeFileName(rawFileName, src.name)
              val shareIntent = Intent(Intent.ACTION_SEND).apply {
                type = SaveHelper.mimeForFileName(safeName)
                putExtra(Intent.EXTRA_STREAM, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
              }
              val chooser = Intent.createChooser(shareIntent, safeName).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
              }
              startActivity(chooser)
              "ok"
            } catch (e: Exception) {
              "error:\${e.message ?: "share_failed"}"
            }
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
          fun autoSaveFile(cachePath: String, fileName: String, @Suppress("UNUSED_PARAMETER") mimeType: String, treeUri: String): String {
            Thread {
              val res = SaveHelper.saveOutput(this@MainActivity, cachePath, fileName, treeUri)
              val ok = res == "ok"
              val errJson = JSONObject.quote(res)
              val labelJson = JSONObject.quote(
                if (treeUri.startsWith("content://")) SaveHelper.formatTreeLabel(Uri.parse(treeUri)) else "Download/DropShrink"
              )
              dispatchJs("window.dispatchEvent(new CustomEvent('dropshrink:android-save-result', { detail: { ok: \$ok, error: \$errJson, folder: \$labelJson } }));")
            }.start()
            return "started"
          }

          @JavascriptInterface
          fun registerPreviewVideo(filePath: String): String {
            return try {
              val f = File(filePath)
              if (!isAllowedPreviewPath(f)) return ""
              val canonical = f.canonicalPath
              val port = ensureMediaServer()
              val id = synchronized(allowedPreviewMedia) {
                allowedPreviewMedia.entries.firstOrNull { it.value == canonical }?.key
                  ?: UUID.randomUUID().toString().replace("-", "").also { allowedPreviewMedia[it] = canonical }
              }
              "http://127.0.0.1:\$port/media/\$mediaServerToken/\$id"
            } catch (_: Exception) {
              ""
            }
          }

          @JavascriptInterface
          fun clearPreviewVideos() {
            // Retain active entries under the LRU cap (24) so in-flight WebView
            // Range requests never race against a closing dialog; cleared on destroy.
          }

          @JavascriptInterface
          fun installApk(apkPath: String): String {
            return try {
              val apkFile = File(apkPath)
              val updatesRoot = File(cacheDir, "updates")
              if (!SaveHelper.isInsideDir(apkFile, updatesRoot) || !apkFile.name.lowercase().endsWith(".apk")) {
                return "error:unauthorized_apk"
              }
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

  private fun isSafeIncomingUri(uri: Uri): Boolean {
    val scheme = uri.scheme?.lowercase() ?: return false
    if (scheme == "content") return true
    if (scheme == "file") {
      val path = uri.path ?: return false
      return try {
        val canonical = File(path).canonicalPath
        val dataRoot = File(applicationInfo.dataDir).canonicalPath
        !canonical.startsWith(dataRoot)
      } catch (_: Exception) {
        false
      }
    }
    return false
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

    val safeUris = uris.filter { isSafeIncomingUri(it) }.take(200)
    if (safeUris.isEmpty()) return

    val entries = JSONArray()
    for (uri in safeUris) {
      val obj = JSONObject()
      obj.put("uri", uri.toString())
      try {
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
          if (cursor.moveToFirst()) {
            val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (nameIdx >= 0 && !cursor.isNull(nameIdx)) {
              obj.put("displayName", SaveHelper.sanitizeFileName(cursor.getString(nameIdx), "media"))
            }
            val sizeIdx = cursor.getColumnIndex(OpenableColumns.SIZE)
            if (sizeIdx >= 0 && !cursor.isNull(sizeIdx)) {
              obj.put("size", cursor.getLong(sizeIdx))
            }
          }
        }
      } catch (_: Exception) {
      }
      val direct = tryResolveDirectPath(uri)
      if (direct != null) {
        allowedDirectInputs[direct] = true
        obj.put("directPath", direct)
      }
      entries.put(obj)
    }

    synchronized(pendingIntentLock) {
      try {
        val pendingFile = File(cacheDir, "pending_intents.json")
        val tmpFile = File(cacheDir, "pending_intents.json.tmp")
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
          if (existing.length() < 200) {
            existing.put(entries.getJSONObject(i))
          }
        }
        tmpFile.writeText(existing.toString())
        tmpFile.renameTo(pendingFile)
      } catch (_: Exception) {
      }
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

echo "✓ Generated SaveHelper.kt, NotificationActionReceiver.kt, CompressionService.kt, and hardened MainActivity.kt"
