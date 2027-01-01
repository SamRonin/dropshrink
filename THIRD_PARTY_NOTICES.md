# Third-Party Notices & Corresponding Source

DropShrink's own source code (Rust backend, React/TypeScript frontend, build scripts, and assets) is licensed under the **MIT License** — see [`LICENSE`](LICENSE).

Official DropShrink release packages also distribute **separate, standalone command-line executables** (`ffmpeg` and `ffprobe`; packaged on Android as `libffmpeg.so` and `libffprobe.so` PIE executables invoked out-of-process). DropShrink does **not** statically or dynamically link FFmpeg, x264, x265, libvpx, SVT-AV1, or libwebp into the DropShrink application binary; it communicates with them exclusively via OS process spawning (`tokio::process::Command`), CLI flags, standard pipes, and exit codes. Consequently, DropShrink itself remains under the MIT License while the bundled FFmpeg/FFprobe binaries remain under their respective open-source licenses below.

## Bundled Third-Party Media Components

| Component | Platforms | License | Upstream Source / Pin |
| --- | --- | --- | --- |
| **FFmpeg** (`ffmpeg` / `ffprobe`) | Desktop (Linux x64/ARM64, macOS arm64/x64, Windows x64/ARM64) & Android (`arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86`) | GPL v3+ (desktop) / GPL v2+ (Android) | `https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz` (SHA-256: `1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433`) |
| **x264** (`libx264`) | Desktop & Android | GPL v2+ | `https://code.videolan.org/videolan/x264.git` commit `b35605ace3ddf7c1a5d67a2eb553f034aef41d55` |
| **x265** (`libx265`) | Desktop | GPL v2+ | `https://bitbucket.org/multicoreware/x265_git/downloads/x265_4.1.tar.gz` (SHA-256: `a31699c6a89806b74b0151e5e6a7df65de4b49050482fe5ebf8a4379d7af8f29`) |
| **libvpx** (VP8 / VP9) | Desktop | BSD-3-Clause | `https://github.com/webmproject/libvpx/archive/refs/tags/v1.15.2.tar.gz` (SHA-256: `26fcd3db88045dee380e581862a6ef106f49b74b6396ee95c2993a260b4636aa`) |
| **SVT-AV1** (`libsvtav1`) | Desktop (Linux, macOS) | BSD-3-Clause-Clear | `https://gitlab.com/AOMediaCodec/SVT-AV1/-/archive/v3.0.2/SVT-AV1-v3.0.2.tar.gz` (SHA-256: `5af7f4376aa00a4dee32df04be1cdd1983c9940bcc019ee6b29bb8a216bae2f8`) |
| **libwebp / libsharpyuv** | Desktop & Android | BSD-3-Clause | `https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-1.6.0.tar.gz` (SHA-256: `e4ab7009bf0629fd11982d4c2aa83964cf244cffba7347ecd39019a9e38c4564`) |
| **LAME** (`libmp3lame`) | Desktop & Android | LGPL v2+ | `https://downloads.sourceforge.net/project/lame/lame/3.100/lame-3.100.tar.gz` (SHA-256: `ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e`) |
| **libopus** | Desktop & Android | BSD-3-Clause | `https://downloads.xiph.org/releases/opus/opus-1.5.2.tar.gz` (SHA-256: `65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1`) |
| **libogg** | Desktop | BSD-3-Clause | `https://downloads.xiph.org/releases/ogg/libogg-1.3.5.tar.gz` (SHA-256: `0eb4b4b9420a0f51db142ba3f9c64b333f826532dc0f48c6410ae51f4799b664`) |
| **libvorbis** | Desktop | BSD-3-Clause | `https://downloads.xiph.org/releases/vorbis/libvorbis-1.3.7.tar.gz` (SHA-256: `0e982409a9c3fc82ee06e08205b1355e5c6aa4c36bca58146ef399621b0ce5ab`) |
| **nv-codec-headers** | Linux x64, Windows x64 | MIT | `https://github.com/FFmpeg/nv-codec-headers/releases/download/n12.2.72.0/nv-codec-headers-12.2.72.0.tar.gz` (SHA-256: `c295a2ba8a06434d4bdc5c2208f8a825285210d71d91d572329b2c51fd0d4d03`) |

## Corresponding Source & Reproducible Build

To comply with the GNU General Public License (GPL v2 Section 3 / GPL v3 Section 6), the complete Corresponding Source and build scripts for every distributed binary are identified and reproducible directly from this repository:

- **Desktop (Linux x64/ARM64, macOS arm64/x64, Windows x64/ARM64)**: Built from source using two independent minimal profiles (`ffmpeg` and `ffprobe`) via [`scripts/build-desktop-ffmpeg.sh`](scripts/build-desktop-ffmpeg.sh) and [`scripts/build-desktop-ffmpeg.ps1`](scripts/build-desktop-ffmpeg.ps1).
- **Android (`arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86`)**: Built from source via [`scripts/build-android-ffmpeg.sh`](scripts/build-android-ffmpeg.sh) using Android NDK `27.2.12479018`.
- **Fallback fetchers (local dev/offline tests)**: [`scripts/fetch-binaries.sh`](scripts/fetch-binaries.sh) and [`scripts/fetch-binaries.ps1`](scripts/fetch-binaries.ps1) remain documented in [`docs/ffmpeg-binaries.md`](docs/ffmpeg-binaries.md).

### Written Offer for Corresponding Source

If you received a distributed DropShrink binary and need the exact Corresponding Source for any bundled GPL component (including in the event an upstream URL becomes unavailable), please open an issue at <https://github.com/SamRonin/dropshrink/issues> referencing the DropShrink release version, and the exact source archive and build script will be provided.

## License Texts

- **GNU General Public License v2.0**: <https://www.gnu.org/licenses/old-licenses/gpl-2.0.html>
- **GNU General Public License v3.0**: <https://www.gnu.org/licenses/gpl-3.0.html>
- **BSD 3-Clause License**: <https://opensource.org/license/bsd-3-clause>
- **MIT License (DropShrink)**: [`LICENSE`](LICENSE)
