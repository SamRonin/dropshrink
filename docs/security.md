# Security notes

How DropShrink's attack surface is kept small. This file documents the exact
security posture of `src-tauri/tauri.conf.json`,
`src-tauri/capabilities/default.json`, `src-tauri/src/updater.rs`, the Android
bridge/service, and the FFmpeg fetch/build scripts.

## CSP (`app.security.csp`)

```
default-src 'self';
script-src 'self';
style-src 'self' 'unsafe-inline';
font-src 'self';
img-src 'self' asset: http://asset.localhost https://asset.localhost;
media-src 'self' asset: http://asset.localhost https://asset.localhost http://127.0.0.1:*;
connect-src 'self' ipc: http://ipc.localhost;
object-src 'none';
base-uri 'self';
form-action 'self'
```

- `script-src 'self'` — no inline or eval-able scripts; all app code ships as
  hashed build output.
- `style-src 'unsafe-inline'` is required because Framer Motion writes inline
  `style` attributes during animations.
- `img-src` allows only `self` and Tauri's asset-protocol origins.
- `media-src` additionally permits `http://127.0.0.1:*` solely so Android
  WebView can stream seekable byte-range (`206 Partial Content`) previews from
  the app's local loopback server. That server:
  - binds exclusively to `127.0.0.1` (`InetAddress.getLoopbackAddress()`),
  - validates the `Host` header against `127.0.0.1:<port>` / `localhost:<port>`,
  - verifies a per-session random token using constant-time comparison,
  - serves only `GET`/`HEAD` requests from an LRU-capped allowlist of canonical
    files inside `cacheDir/imports`, `cacheDir/outputs`, or OS-intent-resolved
    zero-copy input paths (`allowedDirectInputs`, never populated by JS strings), and
  - uses a bounded 4-thread executor pool.
- Android `network_security_config.xml` enables cleartext traffic **only** for
  `127.0.0.1` and `localhost`; all external traffic must use HTTPS.

## Capabilities (`src-tauri/capabilities/default.json`)

The `main` window is granted:
- `core:default` (window/event basics),
- `dialog:default` (native file/folder pickers),
- `core:window:allow-set-theme` (light/dark/system theme switch), and
- `opener:allow-open-url` (used only by `UpdateDialog` to open verified
  `https://github.com/SamRonin/dropshrink/releases/...` URLs).

`tauri-plugin-fs` is **not** granted to the WebView (`fs:default` was removed);
it is invoked strictly from Rust commands for Android `content://` URI streams.

## Asset-protocol scope

- Static scope: `$APPCACHE/**` (extracted diff frames under
  `<app-cache>/previews/` and staged outputs/imports).
- Dynamic per-file scope: enqueued inputs and reserved outputs are granted
  individually via `allow_file(...)` with atomic rollback on batch failure.

## In-app updater security (`src-tauri/src/updater.rs`)

- Metadata is fetched exclusively from
  `https://api.github.com/repos/SamRonin/dropshrink/releases/latest`.
- Initial asset URLs must match the exact prefix
  `https://github.com/SamRonin/dropshrink/releases/download/v<ver>/<asset>`.
- Redirects are followed manually (`redirects(0)`, max 5 hops); every hop must
  use HTTPS on default port 443 without userinfo (`@`) and match GitHub's
  official asset CDN hosts (`objects.githubusercontent.com` /
  `release-assets.githubusercontent.com`) or the exact repository download
  path.
- `download_and_install_update` accepts only the exact asset verified and
  cached server-side by `check_for_update` (rejecting downgrades, wrong OS/arch,
  arbitrary URLs, and missing checksums).
- Every download enforces a 512 MiB ceiling, exact size verification (when
  advertised), **mandatory SHA-256 verification** (against GitHub asset
  `digest` and/or `SHA256SUMS.txt`; fails closed if absent or conflicting), and
  file-header magic byte checks (`.apk`, `.exe`, `.msi`, `.AppImage`, `.deb`).
- Partial `.part-*` files are cleaned up on every failure path.

## Android permissions & JavaScript bridge

Declared Android permissions:
- `INTERNET` — HTTPS update checks/downloads from GitHub Releases and local
  loopback preview streaming (`127.0.0.1` only).
- `REQUEST_INSTALL_PACKAGES` — user-confirmed in-app APK updates via
  `FileProvider` (restricted to `cacheDir/updates/*.apk`).
- `POST_NOTIFICATIONS` — optional Android 13+ notification progress bar for
  compression/conversion jobs.
- `FOREGROUND_SERVICE` & `FOREGROUND_SERVICE_DATA_SYNC` — keeps compression
  alive when the app moves to Recents or is swiped away.
- `WAKE_LOCK` — partial wake lock held only while active jobs are processing
  and released immediately when the queue completes.

The `__DROPSHRINK_ANDROID__` JS bridge enforces strict canonical path
allowlists:
- `autoSaveFile`: source must be a regular file inside `cacheDir/outputs`;
  destination `treeUri` must be empty (MediaStore `Downloads/DropShrink`) or a
  persisted SAF tree URI with write permission. Partial MediaStore `IS_PENDING`
  rows and failed SAF documents are deleted automatically on any error.
- `registerPreviewVideo`: source must be a regular file inside
  `cacheDir/imports`, `cacheDir/outputs`, or the session's natively resolved
  `allowedDirectInputs` set (never populated from arbitrary JS strings).
- `shareFile`: source must be a regular file strictly inside `cacheDir/outputs`,
  shared via `FileProvider` (`dropshrink_outputs` cache root) with temporary
  `FLAG_GRANT_READ_URI_PERMISSION`.
- `installApk`: source must be a regular `.apk` file strictly inside
  `cacheDir/updates`.

All incoming Android filenames (`OpenableColumns.DISPLAY_NAME` and URI leaves)
and output stems pass `sanitize_filename` (strips traversal segments, control
and Unicode BiDi characters, reserved Windows names, and caps UTF-8 byte length).

## Process spawning, timeouts & supply chain

- All FFmpeg/FFprobe subprocesses spawn through `src-tauri/src/proc.rs`
  (`CREATE_NO_WINDOW` on Windows, `kill_on_drop(true)` on async helpers).
- Detection, probing, and preview frame extraction enforce hard timeouts with
  explicit child termination (`start_kill` + bounded wait) and bounded output
  buffers. Preview extraction supports immediate cancellation on dialog close.
- Desktop FFmpeg sidecars and Android source archives (`ffmpeg`, `x264`,
  `libwebp`, `libmp3lame`, `libopus`) are version-pinned and SHA-256 verified.
  See `docs/ffmpeg-binaries.md` and `THIRD_PARTY_NOTICES.md`.
