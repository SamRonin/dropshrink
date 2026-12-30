<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="260" />
</p>

<p align="center">
  <strong>Fast, offline video &amp; image compressor</strong><br />
  <em>فشرده‌ساز سریع و آفلاینِ ویدیو و تصویر</em>
</p>

<p align="center">
  <a href="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml"><img src="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/SamRonin/dropshrink/releases"><img src="https://img.shields.io/github/v/release/SamRonin/dropshrink" alt="Release" /></a>
  <a href="https://github.com/SamRonin/dropshrink/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-2dd4bf" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-2dd4bf" alt="Windows | macOS | Linux | Android" />
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB" alt="Tauri v2" />
</p>

<p align="center">
  <strong>English</strong> · <a href="README.md">فارسی</a>
</p>

## 📦 Introduction

**DropShrink** is a lightweight desktop & mobile app for **Windows, macOS, Linux, and Android** that turns video & image compression into a simple drag-and-drop or file pick. Its processing engine is **FFmpeg**, running entirely on your device — your files never leave your computer or phone.

Drop a large file into the window, pick a preset (e.g. "Telegram"), and collect the slimmed-down output moments later — with a live progress bar, an ETA, and per-file cancel/retry controls.

## ✨ Why DropShrink?

- **100% offline & private** — no network requests, no telemetry, no accounts; everything is processed locally with FFmpeg.
- **No command-line gymnastics** — you don't need to know codecs or CRF; three ready-made presets cover real-world situations.
- **A real processing queue** — drop many files at once; controlled parallelism keeps things fast.
- **One-toggle metadata stripping** — camera & location data (EXIF/GPS) are removed from the output.
- **Bilingual** — Persian (RTL) and English (LTR), with automatic system-language detection and bundled fonts (fully offline).


## 📸 Screenshots

<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/images/Main-Page-En.png"
           width="100%" height="240"
           style="object-fit: cover;"
           alt="Screenshot 1" />
    </td>
    <td align="center" width="50%">
      <img src="assets/images/Main-Page-Fa.png"
           width="100%" height="240"
           style="object-fit: cover;"
           alt="Screenshot 2" />
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="assets/images/Setting-Page_En.png"
           width="100%" height="240"
           style="object-fit: cover;"
           alt="Screenshot 3" />
    </td>
    <td align="center" width="50%">
      <img src="assets/images/Setting-Page_Fa.png"
           width="100%" height="240"
           style="object-fit: cover;"
           alt="Screenshot 4" />
    </td>
  </tr>
</table>


## 🚀 Features

- 🖱️ Batch drag-and-drop + file picker
- 🔄 **Compress & convert formats** for video, image, and **audio** (including video → GIF and audio extraction)
- 🎞️ 6 ready-made presets: Telegram, Web, Balanced, High quality, Extreme shrink, and Lossless
- 🎚️ Custom quality slider, target size (MB), resize dimensions, plus selectable video (`H.264`/`H.265`/`VP9`/`VP8`/`AV1`/`MPEG-4`) and audio (`AAC`/`MP3`/`Opus`/`Vorbis`/`FLAC`) codecs
- 📊 Live progress bar parsed from FFmpeg's `-progress` output: percent, ETA, fps and bitrate
- 🔔 Live localized Android notifications + uninterrupted background & swiped-away continuity with native auto-save
- 🔁 Hardened in-app updater with mandatory **SHA-256** verification, version/arch validation, and official release pinning
- ⏯️ Per-file cancel, retry, and "reveal in folder" / default `DropShrink` auto-save folder
- ⚙️ Controlled parallelism (1–8 concurrent jobs)
- 🔒 Metadata stripping (EXIF/GPS)
- ⚡ Hardware acceleration — GPU encoders detected automatically (NVIDIA NVENC, Intel QSV, VAAPI, VideoToolbox) with automatic CPU fallback on failure
- 🔍 Preview & compare — before/after slider or side-by-side diff for images and videos, synchronized dual video playback, and A/B audio comparison
- 🛡 Size guard — in Compress mode (except Lossless & Convert), oversized outputs are removed and the user is warned
- 🌐 Persian & English with full RTL/LTR support
- ⌨️ Keyboard shortcuts for common actions

## 🎮 Presets

### Video

| Preset | Video codec | Quality | Max dimensions | Audio | Notes |
| --- | --- | --- | --- | --- | --- |
| 📱 Telegram | H.264 (libx264) | CRF 24 | 1280px ‹1› | AAC 128k | 30fps cap + `-movflags +faststart` for instant streaming playback |
| 🌐 Web | H.264 (or VP9) | CRF 25 (VP9: CRF 32) | 1080p | AAC 96k (VP9: Opus) | Web codec is switchable in Settings to VP9; VP9 output is `.webm` |
| 🗄 Extreme | H.265/HEVC (libx265) | CRF 32 | Original resolution | AAC 64k mono | Smallest size with good visual quality; auto-falls back to H.264 CRF 28 if `libx265` is unavailable |

‹1› For portrait videos, the 1280px cap is applied to the vertical edge.

### Images

| Preset | Output format | Quality | Max dimensions |
| --- | --- | --- | --- |
| 📱 Telegram | JPEG | ≈80 | 1280px |
| 🌐 Web | WebP | ≈78 | 1920px |
| 🗄 Extreme | WebP | ≈55 | 1600px |

## ⬇️ Download & Install

Grab the latest version from the [Releases page](https://github.com/SamRonin/dropshrink/releases):

| Platform | Package |
| --- | --- |
| 🪟 Windows | MSI / EXE installer |
| 🍎 macOS (Apple Silicon) | DMG |
| 🍎 macOS (Intel) | DMG |
| 🐧 Linux | AppImage / DEB |
| 🤖 Android | APK (`arm64-v8a`) |

The AppImage carries update information: tools such as [AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate) or AppManager can find newer releases on the Releases page and download only the changes.

### Installing FFmpeg

As of the current version, the FFmpeg/FFprobe binaries are **bundled with the app as Tauri sidecars**, so a separate installation is usually unnecessary. Otherwise, DropShrink locates FFmpeg in this order:

1. Sidecar binaries shipped with the app (`ffmpeg-<platform>` next to the executable)
2. A `binaries/` folder next to the installed app (portable mode — you can drop your own `ffmpeg` and `ffprobe` there)
3. The app's resources directory
4. The system `PATH`
5. Common install locations (e.g. `C:\ffmpeg\bin`, `/opt/homebrew/bin`, `/usr/local/bin`…)
6. A folder you pick yourself in Settings ("FFmpeg folder")

If FFmpeg is not on your system, run one of the following:

```bash
# Windows (PowerShell)
winget install Gyan.FFmpeg
# or: download from ffmpeg.org and add it to your PATH

# macOS
brew install ffmpeg

# Linux (Debian/Ubuntu)
sudo apt install ffmpeg
# or your distro's equivalent
```

Then restart the app once.

## 💡 Usage

1. Drag video or image files into the window (or press `Ctrl/Cmd+O`, tap to browse on mobile, or use Android's "Open with" / Share menu).
2. Files appear in the queue right away; pick a preset — "Telegram", "Web" or "Extreme" — and click **Start** (or **Start all**).
3. Watch each file's progress; you can cancel mid-encode, retry failed files, or save/reveal outputs.
4. Outputs are saved as `ds-<original-name>` next to the source file (or in your chosen output folder).

Common formats are supported: MP4, MKV, MOV, WebM for video; JPG, PNG, WebP for images.

### ⌨️ Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl/Cmd + O` | Open files |
| `Ctrl/Cmd + ,` | Open Settings |
| `Ctrl/Cmd + L` | Switch language (فارسی / English) |

## 🛠 Settings

| Setting | Description | Default |
| --- | --- | --- |
| Concurrent jobs | How many files encode at the same time (1–8) | ≈ half of your CPU cores |
| Web preset codec | H.264 (faster encode) or VP9 (smaller files, slower encode, WebM output) | H.264 |
| Theme | Dark, Light, or System (follows the operating system's light/dark setting) | Dark |
| Output folder | Next to the source file, or a folder you pick | Next to the source file |
| Strip metadata | Remove EXIF, location and other personal data from outputs; when disabled, metadata is carried over via `-map_metadata 0` | On |
| Hardware acceleration | Encode video on the GPU when a working encoder (NVENC/QSV/VAAPI/VideoToolbox) is detected, with automatic CPU fallback | On (when available) |
| FFmpeg folder | Manual path to a folder containing ffmpeg & ffprobe; used only when no bundled or system copy exists | Auto-detect |

## 🔒 Privacy

- No network requests, no telemetry, no accounts — never, anywhere.
- All processing happens on your device via FFmpeg; your files never leave your computer.
- Enabling "Strip metadata" removes camera and location information from outputs.
- Even the fonts (Vazirmatn & Inter) are bundled with the app, so nothing is fetched from the internet.

## 🧱 Building from Source

Prerequisites:

- **Rust** (stable, via [rustup](https://rustup.rs))
- **Node.js ≥ 18** + npm
- Linux only — the webkit system dependencies:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Then:

```bash
git clone https://github.com/SamRonin/dropshrink.git
cd dropshrink
npm install
bash scripts/fetch-binaries.sh   # fetch sidecar binaries for your platform (Windows: scripts/fetch-binaries.ps1)
npm run tauri dev    # run in development mode
npm run tauri build  # build installers
```

The installers land in `src-tauri/target/release/bundle/`.

FFmpeg sidecars are version-pinned and verified with SHA256 — the pin table
and the bump guide live in [`docs/ffmpeg-binaries.md`](docs/ffmpeg-binaries.md).

## 🧪 Tests

```bash
npm test                              # frontend tests (Vitest)
cd src-tauri && cargo test --locked   # Rust tests
```

See [`docs/testing.md`](docs/testing.md) for coverage details.

## 🏗 Architecture

```
dropshrink/
├── src/                  # React frontend (components, hooks, i18n, store)
├── src-tauri/
│   ├── src/              # Rust: ffmpeg detection/probing/presets/progress + queue scheduler
│   ├── capabilities/     # Tauri v2 capability permissions
│   └── icons/
├── .github/workflows/    # ci.yml (PR quality gates) and release.yml (tag-based releases)
└── ...
```

## 🗺 Roadmap

- [x] Light theme
- [x] Android app (APK)
- [ ] More languages
- [ ] Audio preset
- [ ] Preset customization UI
- [ ] Drag-reorder for the queue
- [ ] HEIC support
- [x] "Open with" integration

## 🛟 Troubleshooting

### "FFmpeg not found"

- Install FFmpeg as described in [Installing FFmpeg](#installing-ffmpeg) and restart the app.
- Prefer not to rely on `PATH`? Put `ffmpeg` and `ffprobe` in the `binaries/` folder next to the installed app (portable mode).
- The detected FFmpeg source and version are shown at the bottom of the app window.

### Encoding is slow

- Tune "Concurrent jobs" in Settings: a higher number means more throughput, a lower number means quieter fans and a cooler machine.
- VP9 and H.265 are inherently slower to encode than H.264; if speed matters most, use the "Web" preset with H.264 or the "Telegram" preset.

### The "Extreme" (HEVC) output won't play

- Older players usually don't support HEVC; install a modern player (e.g. VLC) or use the "Web" preset instead.

### Known limitations

- Animated GIFs are compressed with all frames kept, and the output stays a GIF. Frame rates above the preset's cap are reduced, and small images are never enlarged.
- The Windows ARM64 build uses the x64 FFmpeg build, which runs under Windows' built-in x64 emulation, so it may be slower than the x64 build.
- HEIC/AVIF support depends on the FFmpeg build installed on your system.

## 🤝 Contributing

Contributions are welcome! 🎉 See [CONTRIBUTING.md](CONTRIBUTING.md) for full environment setup and contribution guidelines. Please use the issue templates for bug reports and feature requests.

## 📄 License

DropShrink's source code is released under the **MIT** license — see [LICENSE](LICENSE).
Bundled `ffmpeg` and `ffprobe` executables (including `x264` on Android and desktop, invoked strictly as separate command-line processes) are distributed under their respective open-source licenses (**GPL v2+ / GPL v3+ / BSD-3-Clause**). Full third-party notices and Corresponding Source details live in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [docs/ffmpeg-binaries.md](docs/ffmpeg-binaries.md).

## ❤️ Credits

Built on the shoulders of giants:

- [FFmpeg](https://ffmpeg.org) — processing engine
- [Tauri](https://tauri.app) — desktop app framework
- [React](https://react.dev) + [Tailwind CSS](https://tailwindcss.com) — UI
- [Vazirmatn](https://github.com/rastikerdar/vazirmatn) — Persian typography
- [Lucide](https://lucide.dev), [Framer Motion](https://www.framer.com/motion/), [Zustand](https://github.com/pmndrs/zustand) — icons, animation & state
