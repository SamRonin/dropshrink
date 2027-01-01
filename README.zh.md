<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>快速、离线的视频、图片与音频压缩和格式转换工具</strong>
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
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.tr.md">Türkçe</a> ·
  <a href="README.ru.md">Русский</a> ·
  <strong>简体中文</strong>
</p>

**DropShrink** 是一款轻量、100% 离线的跨平台工具，支持 **Windows、macOS、Linux 与 Android**。无需上传云端、无需账号，几秒内即可完成视频、图片与音频的压缩和转换。

## 核心亮点

- **100% 离线与隐私保护：** 所有处理均在本地通过精简优化的 **FFmpeg** 与 **FFprobe** 完成。
- **全面压缩与格式转换：** 视频（`MP4`、`MKV`、`MOV`、`WebM`、`AVI`、`WMV`、`FLV`、`3GP`…）、图片（`JPG`、`PNG`、`WebP`、`GIF`、`TIFF`、`BMP`、`AVIF`、`HEIC`…）与音频（`MP3`、`M4A`、`AAC`、`OGG`、`Opus`、`FLAC`、`WAV`、`WMA`、`AC3`、`AIFF`），并支持视频转 GIF 与提取音频。
- **简洁与高级模式：** 一键选择**均衡**、**更小体积**或**更高画质**，或在高级模式中自定义画质、目标大小（MB）、分辨率与编码器。
- **硬件加速：** 支持 `NVENC`、`QSV`、`VAAPI`、`VideoToolbox` 与 Android `MediaCodec`，失败时自动回退至 CPU。
- **预览与对比：** 前后对比滑块、并排查看、双视频同步播放以及 A/B 音频试听。
- **桌面与移动体验：** 启动动效、深色/浅色/系统主题、自动保存至 `DropShrink/`、Android 实时通知与后台持续处理。
- **安全的应用内更新：** 精简 Markdown 更新摘要与强制 `SHA-256` 校验。
- **支持 9 种语言**，完整适配 RTL/LTR 排版。

## 下载与安装

请前往 [Releases 页面](https://github.com/SamRonin/dropshrink/releases/latest) 下载最新版本：

| 平台 | 架构 | 安装包 |
| --- | --- | --- |
| 🪟 Windows | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 macOS | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 Linux | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 Android | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | 按架构拆分 APK |

> 已安装旧版本？可在 **设置 → 检查更新** 中直接在线升级。

## 相关文档

- [FFmpeg 构建说明](docs/ffmpeg-binaries.md) · [安全性](docs/security.md) · [第三方许可证](THIRD_PARTY_NOTICES.md) · [测试](docs/testing.md) · [参与贡献](CONTRIBUTING.md)

## 开源许可

DropShrink 源代码采用 **MIT** 许可证（[LICENSE](LICENSE)）。随附的独立 `ffmpeg`/`ffprobe` 可执行文件遵循各自开源许可证（`GPL v2+ / GPL v3+ / BSD-3-Clause`）。
