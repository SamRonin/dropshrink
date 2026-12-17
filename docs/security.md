# Security notes

How DropShrink's attack surface is kept small. This file explains the
technical reasoning behind the choices in `src-tauri/tauri.conf.json`,
`src-tauri/capabilities/default.json` and the fetch scripts.

## CSP (`app.security.csp`)

`default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
font-src 'self'; img-src 'self' asset: http://asset.localhost; media-src
'self' asset: http://asset.localhost; connect-src 'self' ipc:
http://ipc.localhost; object-src 'none'; base-uri 'self'; form-action 'self'`

- `script-src 'self'` — no inline or eval-able scripts; all app code ships
  as hashed build output.
- `style-src 'unsafe-inline'` is **required, not convenience**: framer-motion
  animates by writing element-level `style` attributes every frame
  (dialogs, toasts, the compare wipe). Removing `'unsafe-inline'` breaks
  every animation in the UI. All stylesheets themselves ship as `self`
  files; the directive does not loosen `script-src`.
- `img-src`/`media-src` allow only `asset:` / `http://asset.localhost` — the
  Tauri asset-protocol origins used for previews — plus `self`.
- `connect-src` is limited to `self`, the IPC bridge (`ipc:`,
  `http://ipc.localhost`) and, in dev only, the Vite dev server
  (`ws://localhost:1420` in `devCsp`).
- `object-src 'none'`, `base-uri 'self'`, `form-action 'self'` close the
  usual plugin/redirect injection vectors. There are no forms and no remote
  origins anywhere in the app.

## Asset-protocol scope

The static scope is deliberately narrow:

- `$APPCACHE/**` — the app's own cache directory; this is where the
  `video_preview` command writes extracted diff frames
  (`<app-cache>/previews/*.jpg`).
- **Everything else is granted per file at runtime**: every enqueued input
  (`enqueue_files`) and every reserved output (`run_attempt`) is allowed via
  `AppHandle::asset_protocol_scope().allow_file(...)`. The preview/diff UI
  reads exactly those files and nothing else.

The previous `$HOME/**` scope exposed every file in the user's home
directory to the WebView — far beyond what the preview features need.

Note on dotfiles: Tauri's Unix scope matcher sets
`require_literal_leading_dot = true`, so `**` will not match *hidden*
directories. That is safe here because the app-cache prefix in
`$APPCACHE/**` is expanded to the literal (absolute) path before matching —
hidden components like `~/.cache/...` are literal pattern text, and per-file
`allow_file` grants are exact, escaped paths. Files outside these grants
remain inaccessible to the WebView even if a renderer bug tried to read
them.

## Capabilities (`src-tauri/capabilities/default.json`)

The `main` window gets exactly: `core:default` (events, window basics),
`dialog:default` (the file pickers) and `core:window:allow-set-theme`
(light/dark/system switch). The `opener` plugin is only used from Rust
(`reveal_path`) — the WebView holds no opener permissions, so it cannot open
arbitrary paths on its own.

## Input validation & filesystem writes

- Enqueued files must have a supported extension, be real files, and —
  additionally — **open successfully for reading** before anything is
  registered (permission errors surface as dedicated messages).
- Outputs are claimed atomically (`create_new`) and ffmpeg always writes to
  a temp file that is renamed over the job's own empty reservation — a
  rename can never replace a pre-existing user file.
- Every job update (status/progress/event) passes one central, atomic
  generation gate; superseded workers cannot touch state or emit events for
  a newer attempt.

## FFmpeg sidecar supply chain

FFmpeg/FFprobe binaries are **version-pinned** and verified against
**SHA256 checksums** before entering a build; leftovers from previous runs
are re-validated against a per-target manifest and replaced (never reused)
on any mismatch. Details and the pin table: `docs/ffmpeg-binaries.md`.

## Known limitations

- On Linux the compare preview plays videos through WebKitGTK's media
  stack, which relies on the installed GStreamer plugin set (at minimum
  `gst-plugins-good`/`-bad` for common MP4/WebM demuxers and decoders).
  Frame extraction itself always works (it goes through the bundled FFmpeg);
  without GStreamer plugins the inline `<video>` playback of very large
  files may fall back to downloading the whole file via the asset protocol.
  Frame-based diffing is unaffected.
