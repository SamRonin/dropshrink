<p align="center">
  <img src="assets/logo-readme.png" alt="DropShrink" width="220" />
</p>

<p align="center">
  <strong>Compresseur et convertisseur rapide et hors ligne de vidéos, images et audios</strong>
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
  <strong>Français</strong> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.tr.md">Türkçe</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh.md">简体中文</a>
</p>

**DropShrink** est une application légère et 100% hors ligne pour **Windows, macOS, Linux et Android**. Compressez et convertissez vidéos, images et fichiers audio en quelques secondes — sans envoi sur le cloud ni compte requis.

## Points forts

- **100% hors ligne et privé :** Tout est traité localement grâce à **FFmpeg** et **FFprobe** optimisés.
- **Compression & conversion polyvalentes :** Vidéo (`MP4`, `MKV`, `MOV`, `WebM`, `AVI`, `WMV`, `FLV`, `3GP`…), images (`JPG`, `PNG`, `WebP`, `GIF`, `TIFF`, `BMP`, `AVIF`, `HEIC`…) et audio (`MP3`, `M4A`, `AAC`, `OGG`, `Opus`, `FLAC`, `WAV`, `WMA`, `AC3`, `AIFF`), plus vidéo → GIF et extraction audio.
- **Modes simple et avancé :** Choisissez **Équilibré**, **Fichier plus petit** ou **Qualité supérieure**, ou ouvrez le mode avancé (qualité, taille cible, redimensionnement, codecs).
- **Accélération matérielle :** `NVENC`, `QSV`, `VAAPI`, `VideoToolbox` et Android `MediaCodec` avec repli automatique CPU.
- **Aperçu et comparaison :** Curseur avant/après, affichage côte à côte, lecture vidéo synchronisée et écoute audio A/B.
- **Confort desktop & mobile :** Animation de lancement, thèmes Sombre/Clair/Système, enregistrement automatique dans `DropShrink/`, notifications Android et traitement en arrière-plan.
- **Mises à jour intégrées sécurisées :** Notes de version concises en Markdown et contrôle obligatoire `SHA-256`.
- **9 langues** avec support RTL/LTR complet.

## Téléchargement

Téléchargez la dernière version sur [Releases](https://github.com/SamRonin/dropshrink/releases/latest) :

| Plateforme | Architecture | Paquet |
| --- | --- | --- |
| 🪟 Windows | `x64` · `ARM64` | EXE (NSIS) / MSI |
| 🍎 macOS | `Apple Silicon (arm64)` · `Intel (x64)` | DMG |
| 🐧 Linux | `x86_64` · `ARM64` | AppImage / DEB / RPM |
| 🤖 Android | `arm64-v8a` · `armeabi-v7a` · `x86_64` · `x86` | APK par architecture |

> Déjà installé ? Mettez à jour depuis **Paramètres → Vérifier les mises à jour**.

## Documentation

- [Binaires FFmpeg](docs/ffmpeg-binaries.md) · [Sécurité](docs/security.md) · [Licences tierces](THIRD_PARTY_NOTICES.md) · [Tests](docs/testing.md) · [Contribuer](CONTRIBUTING.md)

## Licence

DropShrink est sous licence **MIT** ([LICENSE](LICENSE)). Les exécutables indépendants `ffmpeg`/`ffprobe` suivent leurs licences (`GPL v2+ / GPL v3+ / BSD-3-Clause`).
