<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>Video, resim ve ses için hızlı, çevrimdışı sıkıştırma ve dönüştürme aracı</strong>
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
  <strong>Türkçe</strong> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh.md">简体中文</a>
</p>

**DropShrink**, **Windows, macOS, Linux ve Android** için hafif ve %100 çevrimdışı bir uygulamadır. Dosyalarınız cihazınızdan hiç çıkmadan video, resim ve sesleri saniyeler içinde sıkıştırın veya dönüştürün.

## Öne Çıkan Özellikler

- **%100 çevrimdışı ve gizli:** Her şey yerel olarak, optimize edilmiş **FFmpeg** ve **FFprobe** ile işlenir.
- **Sıkıştırma ve format dönüştürme:** Video (`MP4`, `MKV`, `MOV`, `WebM`, `AVI`, `WMV`, `FLV`, `3GP`…), resim (`JPG`, `PNG`, `WebP`, `GIF`, `TIFF`, `BMP`, `AVIF`, `HEIC`…) ve ses (`MP3`, `M4A`, `AAC`, `OGG`, `Opus`, `FLAC`, `WAV`, `WMA`, `AC3`, `AIFF`), ayrıca video → GIF ve ses çıkarma.
- **Basit ve gelişmiş mod:** **Dengeli**, **Daha küçük dosya** veya **Daha yüksek kalite** seçin ya da gelişmiş modda kalite, hedef boyut (MB), yeniden boyutlandırma ve kodekleri ayarlayın.
- **Donanım hızlandırma:** `NVENC`, `QSV`, `VAAPI`, `VideoToolbox` ve Android `MediaCodec` (hata durumunda otomatik CPU yedeği).
- **Önizleme ve karşılaştırma:** Önce/sonra kaydırıcısı, yan yana görünüm, eşzamanlı video oynatma ve A/B ses testi.
- **Masaüstü ve mobil deneyimi:** Açılış animasyonu, Koyu/Açık/Sistem teması, `DropShrink/` klasörüne otomatik kayıt, Android bildirimleri ve arka planda kesintisiz işlem.
- **Güvenli uygulama içi güncelleme:** Kısa Markdown özetleri ve zorunlu `SHA-256` doğrulaması.
- **9 dil** ve tam RTL/LTR desteği.

## İndirme ve Kurulum

En son sürümü [Releases sayfasından](https://github.com/SamRonin/dropshrink/releases/latest) indirin:

| Platform | Mimari | Paket |
| --- | --- | --- |
| 🪟 Windows | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 macOS | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 Linux | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 Android | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | Mimariye özel APK |

> Kurulu bir sürümünüz varsa **Ayarlar → Güncellemeleri kontrol et** üzerinden doğrudan güncelleyebilirsiniz.

## Belgeler

- [FFmpeg ikilileri](docs/ffmpeg-binaries.md) · [Güvenlik](docs/security.md) · [Üçüncü taraf lisansları](THIRD_PARTY_NOTICES.md) · [Testler](docs/testing.md) · [Katkı](CONTRIBUTING.md)

## Lisans

DropShrink kaynak kodu **MIT** lisansı altındadır ([LICENSE](LICENSE)). Ayrı çalıştırılan `ffmpeg`/`ffprobe` ikilileri kendi açık kaynak lisanslarına (`GPL v2+ / GPL v3+ / BSD-3-Clause`) tabidir.
