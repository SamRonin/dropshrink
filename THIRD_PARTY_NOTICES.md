# Third-Party Notices & Corresponding Source

DropShrink's own source code (Rust backend, React/TypeScript frontend, build scripts, and assets) is licensed under the **MIT License** — see [`LICENSE`](LICENSE).

Official DropShrink release packages also distribute **separate, standalone command-line executables** (`ffmpeg` and `ffprobe`; packaged on Android as `libffmpeg.so` and `libffprobe.so` PIE executables invoked out-of-process). DropShrink does **not** statically or dynamically link FFmpeg, x264, x265, or libwebp into the DropShrink application binary; it communicates with them exclusively via OS process spawning (`tokio::process::Command`), CLI flags, standard pipes, and exit codes. Consequently, DropShrink itself remains under the MIT License while the bundled FFmpeg/FFprobe binaries remain under their respective open-source licenses below.

## Bundled Third-Party Media Components

| Component | Platforms | License | Upstream Source / Pin |
| --- | --- | --- | --- |
| **FFmpeg** (`ffmpeg` / `ffprobe`) | Android (`arm64-v8a`, `x86_64`) | GPL v2+ (`--enable-gpl`) | `https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz` (SHA-256: `1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433`) |
| **x264** (`libx264`, statically linked into Android `libffmpeg.so`) | Android (`arm64-v8a`, `x86_64`) | GPL v2+ | `https://code.videolan.org/videolan/x264.git` commit `b35605ace3ddf7c1a5d67a2eb553f034aef41d55` |
| **libwebp / libsharpyuv** (statically linked into Android `libffmpeg.so`) | Android (`arm64-v8a`, `x86_64`) | BSD-3-Clause | `https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-1.6.0.tar.gz` (SHA-256: `e4ab7009bf0629fd11982d4c2aa83964cf244cffba7347ecd39019a9e38c4564`) |
| **LAME** (`libmp3lame`, statically linked into Android `libffmpeg.so`) | Android (`arm64-v8a`, `x86_64`) | LGPL v2+ | `https://downloads.sourceforge.net/project/lame/lame/3.100/lame-3.100.tar.gz` (SHA-256: `ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e`) |
| **libopus** (statically linked into Android `libffmpeg.so`) | Android (`arm64-v8a`, `x86_64`) | BSD-3-Clause | `https://downloads.xiph.org/releases/opus/opus-1.5.2.tar.gz` (SHA-256: `65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1`) |
| **FFmpeg** (`ffmpeg` / `ffprobe`, including `libx264`, `libx265`, `libvpx`, `libwebp`) | Linux x64, Windows x64/ARM64, macOS arm64/x64 | GPL v3+ (BtbN, evermeet) / GPL v2+ (martin-riedl) | See exact pinned upstream URLs and SHA-256 checksums in [`docs/ffmpeg-binaries.md`](docs/ffmpeg-binaries.md) |

## Corresponding Source & Reproducible Build

To comply with the GNU General Public License (GPL v2 Section 3 / GPL v3 Section 6), the complete Corresponding Source and build scripts for every distributed binary are identified and reproducible directly from this repository:

- **Android (`libffmpeg.so` & `libffprobe.so`)**: Built with [`scripts/build-android-ffmpeg.sh`](scripts/build-android-ffmpeg.sh) using Android NDK `27.2.12479018` and the exact pinned source archives/commits listed above (`--enable-gpl --enable-libx264 --enable-libwebp --enable-zlib --enable-static --disable-shared`).
- **Desktop (`ffmpeg` / `ffprobe`)**: Fetched and SHA-256 verified from the pinned upstream releases listed in [`docs/ffmpeg-binaries.md`](docs/ffmpeg-binaries.md) via [`scripts/fetch-binaries.sh`](scripts/fetch-binaries.sh) and [`scripts/fetch-binaries.ps1`](scripts/fetch-binaries.ps1).

### Written Offer for Corresponding Source

If you received a distributed DropShrink binary and need the exact Corresponding Source for any bundled GPL component (including in the event an upstream URL becomes unavailable), please open an issue at <https://github.com/SamRonin/dropshrink/issues> referencing the DropShrink release version, and the exact source archive and build script will be provided.

## License Texts

- **GNU General Public License v2.0**: <https://www.gnu.org/licenses/old-licenses/gpl-2.0.html>
- **GNU General Public License v3.0**: <https://www.gnu.org/licenses/gpl-3.0.html>
- **BSD 3-Clause License (libwebp / libvpx)**: <https://opensource.org/license/bsd-3-clause>
- **MIT License (DropShrink)**: [`LICENSE`](LICENSE)
