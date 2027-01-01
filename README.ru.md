<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>Быстрое офлайн-сжатие и конвертация видео, изображений и аудио</strong>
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
  <strong>Русский</strong> ·
  <a href="README.zh.md">简体中文</a>
</p>

**DropShrink** — лёгкое, на 100% офлайн-приложение для **Windows, macOS, Linux и Android**. Сжимайте и конвертируйте видео, фото и аудио за секунды — без загрузок в облако, аккаунтов и телеметрии.

## Основные возможности

- **100% офлайн и приватно:** Вся обработка выполняется локально с помощью оптимизированных **FFmpeg** и **FFprobe**.
- **Сжатие и конвертация:** Видео (`MP4`, `MKV`, `MOV`, `WebM`, `AVI`, `WMV`, `FLV`, `3GP`…), изображения (`JPG`, `PNG`, `WebP`, `GIF`, `TIFF`, `BMP`, `AVIF`, `HEIC`…) и аудио (`MP3`, `M4A`, `AAC`, `OGG`, `Opus`, `FLAC`, `WAV`, `WMA`, `AC3`, `AIFF`), плюс видео → GIF и извлечение звука.
- **Простой и расширенный режимы:** **Сбалансированный**, **Меньший размер** или **Выше качество** в один клик, либо ручной выбор качества, целевого размера (МБ), разрешения и кодеков.
- **Аппаратное ускорение:** `NVENC`, `QSV`, `VAAPI`, `VideoToolbox` и Android `MediaCodec` с автоматическим откатом на CPU.
- **Предпросмотр и сравнение:** Слайдер «до/после», режим «рядом», синхронное воспроизведение видео и A/B-сравнение аудио.
- **Комфорт на ПК и смартфоне:** Анимация запуска, тёмная/светлая/системная темы, автосохранение в `DropShrink/`, уведомления Android и продолжение работы в фоне.
- **Безопасные обновления внутри приложения:** Краткий список изменений в Markdown и обязательная проверка `SHA-256`.
- **9 языков** с полной поддержкой RTL/LTR.

## Скачивание и установка

Последний выпуск доступен на [странице Releases](https://github.com/SamRonin/dropshrink/releases/latest):

| Платформа | Архитектура | Пакет |
| --- | --- | --- |
| 🪟 Windows | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 macOS | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 Linux | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 Android | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | Отдельный APK для каждой ABI |

> Уже установлено? Обновитесь прямо из **Настройки → Проверить обновления**.

## Документация

- [Бинарные файлы FFmpeg](docs/ffmpeg-binaries.md) · [Безопасность](docs/security.md) · [Сторонние лицензии](THIRD_PARTY_NOTICES.md) · [Тестирование](docs/testing.md) · [Участие](CONTRIBUTING.md)

## Лицензия

Исходный код DropShrink распространяется под лицензией **MIT** ([LICENSE](LICENSE)). Отдельные исполняемые файлы `ffmpeg`/`ffprobe` подчиняются своим открытым лицензиям (`GPL v2+ / GPL v3+ / BSD-3-Clause`).
