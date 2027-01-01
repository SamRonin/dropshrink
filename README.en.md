<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>Fast, offline video, image &amp; audio compressor and converter</strong>
</p>

<p align="center">
  <a href="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml"><img src="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/SamRonin/dropshrink/releases"><img src="https://img.shields.io/github/v/release/SamRonin/dropshrink" alt="Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2dd4bf" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-2dd4bf" alt="Platforms" />
</p>

<p align="center">
  <a href="README.md">فارسی</a> ·
  <strong>English</strong> ·
  <a href="README.ar.md">العربية</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.tr.md">Türkçe</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh.md">简体中文</a>
</p>

**DropShrink** is a fast, lightweight, 100% offline app for **Windows, macOS, Linux, and Android**. Compress or convert videos, images, and audio in seconds — no uploads, no accounts, no telemetry.

## Highlights

- **100% offline & private:** Everything runs locally using bundled, size-optimized **FFmpeg** and **FFprobe** sidecars.
- **Compress & convert everything popular:** Video (`MP4`, `MKV`, `MOV`, `WebM`, `AVI`, `WMV`, `FLV`, `3GP`, etc.), images (`JPG`, `PNG`, `WebP`, `GIF`, `TIFF`, `BMP`, `AVIF`, `HEIC`, etc.), and audio (`MP3`, `M4A`, `AAC`, `OGG`, `Opus`, `FLAC`, `WAV`, `WMA`, `AC3`, `AIFF`) — plus video → GIF and audio extraction.
- **Simple & Advanced modes:** Pick **Balanced**, **Smaller file**, or **Higher quality** in one tap, or switch to Advanced for quality sliders, target size (MB), custom resize, codecs, and specialized presets.
- **Hardware acceleration:** Auto-detects `NVENC`, `QSV`, `VAAPI`, `VideoToolbox`, and Android `MediaCodec`, with automatic CPU fallback.
- **Preview & compare:** Before/after wipe slider, side-by-side images/frames, synchronized dual video playback, and A/B audio comparison.
- **Desktop & mobile polish:** Launch splash motion, Dark/Light/System themes, auto-save to `DropShrink/`, live Android notifications, and background continuity even after swiping the app away.
- **Secure in-app updates:** Concise Markdown changelogs and mandatory `SHA-256` verification pinned strictly to official GitHub releases.
- **9 languages:** English, Persian, Arabic, Spanish, French, German, Turkish, Russian, and Simplified Chinese (full RTL/LTR).

## Download & Install

Grab the latest build from the [Releases page](https://github.com/SamRonin/dropshrink/releases/latest):

| Platform | Architecture | Package |
| --- | --- | --- |
| 🪟 Windows | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 macOS | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 Linux | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 Android | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | Per-ABI APK |

> **Tip:** Most modern Android phones use `arm64.apk`. Already installed? Update inside the app via **Settings → Check for updates**.

## Quick Start

1. Drop files onto the window or pick from files/gallery ("Open with" and Share supported).
2. Choose **Compress** or **Convert** and pick your quality option or target format.
3. Hit **Start**, then compare, save, or share the result.

Desktop shortcuts: `Ctrl/Cmd + O` (open) · `Ctrl/Cmd + ,` (settings) · `Ctrl/Cmd + L` (switch language)

## Documentation

- [FFmpeg binaries & custom builds](docs/ffmpeg-binaries.md)
- [Security](docs/security.md) · [Third-party licenses & GPL source](THIRD_PARTY_NOTICES.md)
- [Testing](docs/testing.md) · [Contributing](CONTRIBUTING.md)

## License

DropShrink source code is licensed under **MIT** ([LICENSE](LICENSE)). Standalone bundled `ffmpeg`/`ffprobe` binaries (invoked strictly out-of-process) follow their respective open-source licenses (`GPL v2+ / GPL v3+ / BSD-3-Clause`).
