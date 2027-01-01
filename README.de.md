<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>Schneller Offline-Komprimierer und Konverter für Video, Bild &amp; Audio</strong>
</p>

<p align="center">
  <a href="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml"><img src="https://github.com/SamRonin/dropshrink/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/SamRonin/dropshrink/releases"><img src="https://img.shields.io/github/v/release/SamRonin/dropshrink" alt="Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2dd4bf" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-2dd4bf" alt="Platforms" />
</p>

<p align="center">
  <a href="README.md">فارسی</a> ·
  <a href="README.en.md">English</a> ·
  <a href="README.ar.md">العربية</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.fr.md">Français</a> ·
  <strong>Deutsch</strong> ·
  <a href="README.tr.md">Türkçe</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh.md">简体中文</a>
</p>

**DropShrink** ist eine schlanke, 100% offline funktionierende App für **Windows, macOS, Linux und Android**. Komprimieren und konvertieren Sie Videos, Bilder und Audio in Sekunden — ohne Uploads, ohne Konto, ohne Tracking.

## Highlights

- **100% offline & privat:** Alles läuft lokal mit optimierten **FFmpeg**- und **FFprobe**-Binaries.
- **Komprimieren & konvertieren:** Video (`MP4`, `MKV`, `MOV`, `WebM`, `AVI`, `WMV`, `FLV`, `3GP`…), Bilder (`JPG`, `PNG`, `WebP`, `GIF`, `TIFF`, `BMP`, `AVIF`, `HEIC`…) und Audio (`MP3`, `M4A`, `AAC`, `OGG`, `Opus`, `FLAC`, `WAV`, `WMA`, `AC3`, `AIFF`) — inkl. Video → GIF und Audio-Extraktion.
- **Einfacher & erweiterter Modus:** **Ausgewogen**, **Kleinere Datei** oder **Höhere Qualität** mit einem Klick — oder Qualitätsregler, Zielgröße (MB), Skalierung und Codecs im erweiterten Modus.
- **Hardwarebeschleunigung:** `NVENC`, `QSV`, `VAAPI`, `VideoToolbox` und Android `MediaCodec` mit automatischem CPU-Fallback.
- **Vorschau & Vergleich:** Vorher/Nachher-Schieberegler, Nebeneinander-Ansicht, synchrone Videowiedergabe und A/B-Audiotest.
- **Desktop & Mobile:** Start-Animation, Dunkel/Hell/System-Design, automatisches Speichern in `DropShrink/`, Live-Benachrichtigungen und Hintergrundverarbeitung auf Android.
- **Sichere In-App-Updates:** Kompakte Markdown-Changelogs mit verpflichtender `SHA-256`-Prüfung.
- **9 Sprachen** mit vollständiger RTL/LTR-Unterstützung.

## Download & Installation

Laden Sie die neueste Version auf der [Releases-Seite](https://github.com/SamRonin/dropshrink/releases/latest) herunter:

| Plattform | Architektur | Paket |
| --- | --- | --- |
| 🪟 Windows | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 macOS | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 Linux | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 Android | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | APK pro Architektur |

> Bereits installiert? Aktualisieren Sie direkt über **Einstellungen → Nach Updates suchen**.

## Dokumentation

- [FFmpeg-Binaries](docs/ffmpeg-binaries.md) · [Sicherheit](docs/security.md) · [Drittanbieter-Lizenzen](THIRD_PARTY_NOTICES.md) · [Tests](docs/testing.md) · [Mitwirken](CONTRIBUTING.md)

## Lizenz

DropShrink steht unter der **MIT-Lizenz** ([LICENSE](LICENSE)). Die separaten `ffmpeg`/`ffprobe`-Programme unterliegen ihren jeweiligen Open-Source-Lizenzen (`GPL v2+ / GPL v3+ / BSD-3-Clause`).
