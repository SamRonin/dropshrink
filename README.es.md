<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>Compresor y conversor rápido y sin conexión de vídeo, imagen y audio</strong>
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
  <strong>Español</strong> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.tr.md">Türkçe</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh.md">简体中文</a>
</p>

**DropShrink** es una app ligera y 100% sin conexión para **Windows, macOS, Linux y Android**. Comprime y convierte vídeos, imágenes y audios en segundos, sin subir archivos y sin cuentas.

## Características principales

- **100% offline y privado:** Todo se procesa en tu dispositivo con **FFmpeg** y **FFprobe** optimizados.
- **Compresión y conversión completa:** Vídeo (`MP4`, `MKV`, `MOV`, `WebM`, `AVI`, `WMV`, `FLV`, `3GP`…), imágenes (`JPG`, `PNG`, `WebP`, `GIF`, `TIFF`, `BMP`, `AVIF`, `HEIC`…) y audio (`MP3`, `M4A`, `AAC`, `OGG`, `Opus`, `FLAC`, `WAV`, `WMA`, `AC3`, `AIFF`), además de vídeo → GIF y extracción de audio.
- **Modo simple y avanzado:** Elige entre **Equilibrado**, **Archivo más pequeño** y **Mayor calidad**, o ajusta calidad, tamaño objetivo (MB), redimensionado y códecs.
- **Aceleración por hardware:** `NVENC`, `QSV`, `VAAPI`, `VideoToolbox` y `MediaCodec` en Android con respaldo automático a CPU.
- **Vista previa y comparación:** Deslizador antes/después, comparación lado a lado, reproducción dual sincronizada y prueba A/B de audio.
- **Fluido en escritorio y móvil:** Animación inicial, temas Oscuro/Claro/Sistema, guardado automático en `DropShrink/`, notificaciones en vivo en Android y ejecución en segundo plano.
- **Actualizaciones integradas seguras:** Resumen de cambios en Markdown con verificación obligatoria `SHA-256`.
- **9 idiomas** con soporte completo RTL/LTR.

## Descarga e instalación

Obtén la última versión en [Releases](https://github.com/SamRonin/dropshrink/releases/latest):

| Sistema | Arquitectura | Paquete |
| --- | --- | --- |
| 🪟 Windows | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 macOS | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 Linux | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 Android | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | APK por arquitectura |

> ¿Ya tienes DropShrink instalado? Actualízalo desde **Ajustes → Buscar actualizaciones**.

## Documentación

- [Binarios FFmpeg](docs/ffmpeg-binaries.md) · [Seguridad](docs/security.md) · [Licencias de terceros](THIRD_PARTY_NOTICES.md) · [Pruebas](docs/testing.md) · [Contribuir](CONTRIBUTING.md)

## Licencia

DropShrink se distribuye bajo **MIT** ([LICENSE](LICENSE)). Los binarios independientes `ffmpeg`/`ffprobe` siguen sus licencias abiertas (`GPL v2+ / GPL v3+ / BSD-3-Clause`).
