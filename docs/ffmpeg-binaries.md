# Pinned FFmpeg/FFprobe sidecar sources

DropShrink bundles FFmpeg/FFprobe as Tauri `externalBin` sidecars. Every
artifact is **version-pinned** and verified against a **SHA256 checksum**
before it may enter a build (`scripts/fetch-binaries.sh` /
`scripts/fetch-binaries.ps1`). A mismatching or failed download aborts the
build — nothing unverified is ever packaged.

## Re-validation of existing binaries (no blind reuse)

Sidecars left over from a previous run are **never** reused blindly. Right
after a verified install, each fetch script writes a per-target manifest —
`src-tauri/binaries/manifest-<triple>.sha256` — recording the SHA256 of the
installed `ffmpeg`/`ffprobe` sidecars **and** the exact pin (source tag /
version) they came from. On every run the fetch scripts:

1. verify the existing binaries against that manifest (real SHA256 hashing);
2. treat ANY mismatch as untrusted — a missing/stale manifest, a modified or
   corrupt binary, or a pin that changed in the script — and replace the
   leftovers with a fresh download that must itself pass the pinned archive
   checksum;
3. abort the build when the re-download fails, so nothing unverified can ever
   reach the packaging step; the manifest is only ever written after a fully
   verified install.

The shell-side logic (install / verify / refetch / abort, offline, with a
stubbed downloader) is covered by `scripts/test-fetch-binaries.sh`, which
runs in CI.

## Current pins

| Platform | Target triple | Source | Pinned artifact | SHA256 |
| --- | --- | --- | --- | --- |
| Linux x64 | `x86_64-unknown-linux-gnu` | [BtbN FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-12-15-12-47), tag `autobuild-2026-12-15-12-47` | `ffmpeg-N-129999-g28c10b376f-linux64-gpl.tar.xz` (ffmpeg + ffprobe) | `89000e43508399194da3fd15f9923a15b874ab9a52893138f6ef2d641a8473fa` |
| Windows x64 | `x86_64-pc-windows-msvc` | [BtbN FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-12-15-12-47), tag `autobuild-2026-12-15-12-47` | `ffmpeg-N-129999-g28c10b376f-win64-gpl.zip` (ffmpeg.exe + ffprobe.exe) | `42a2eb5b633e469b5db993d4c75ab1d5434bf9d6f0dfbe8079d0f396208940af` |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Same BtbN artifact as x64 — the x64 build runs under Windows' built-in x64 emulation | (as above) | (as above) |
| macOS Apple Silicon (native arm64) | `aarch64-apple-darwin` | [ffmpeg.martin-riedl.de](https://ffmpeg.martin-riedl.de) (listed on ffmpeg.org/download.html), release `9.1`, immutable dir `1795207104_9.1` — binaries are signed (installer notarized), x264/x265/vpx included | `ffmpeg.zip` / `ffprobe.zip` | ffmpeg: `1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1` · ffprobe: `6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd` |
| macOS Intel | `x86_64-apple-darwin` | [evermeet.cx](https://evermeet.cx/ffmpeg/), version `9.1` (`9.1-tessus`, `--enable-gpl --enable-version3`, includes libx264/libx265/libvpx) | `ffmpeg-9.1.zip` / `ffprobe-9.1.zip` | ffmpeg: `9962f7b3c01af9ac89673c91df9ef998343a280ac0857c295e2d2a301820598a` · ffprobe: `fe81b028c213d6387a5c6b315692b3ceddcd31eb6dae55bbcae257a862573918` |
| Android `arm64-v8a` | `aarch64-linux-android` | Built from source via [`scripts/build-android-ffmpeg.sh`](../scripts/build-android-ffmpeg.sh) (NDK `27.2.12479018`, `--enable-gpl --enable-libx264 --enable-libwebp --enable-zlib`) | `ffmpeg-9.1.tar.xz`, `x264` (`b35605ace3ddf7c1a5d67a2eb553f034aef41d55`), `libwebp-1.6.0.tar.gz` | ffmpeg: `1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433` · libwebp: `e4ab7009bf0629fd11982d4c2aa83964cf244cffba7347ecd39019a9e38c4564` |

Notes:

- **Apple Silicon builds run native arm64 FFmpeg** (no Rosetta 2): the
  `aarch64-apple-darwin` sidecar comes from the Martin Riedl build server,
  whose artifacts live at immutable versioned URLs and are published with a
  `.sha256` file per artifact (the recorded checksums above were taken from
  those published files and re-verified on download). The evermeet.cx Intel
  builds remain the `x86_64-apple-darwin` source. Each macOS bundle therefore
  ships an FFmpeg that matches its own architecture.
- Long-term note: the Martin Riedl server announced that regular Intel
  snapshots stopped in January 2026 and Intel release builds end in January
  2027 — the evermeet Intel pin stays until then, but the Intel target needs
  a deliberate re-source before that date.
- Both pinned sources keep their artifacts at stable, versioned URLs. The
  BtbN `latest` tag is intentionally **no longer used** — it is rebuilt
  continuously, which made builds non-reproducible.
- Hardware encoders (NVENC/QSV/VAAPI/VideoToolbox) are present in both the
  BtbN GPL builds and the evermeet build, so hardware acceleration and the
  CPU fallback behave exactly as before.

## Why these sources

- **BtbN** is the de-facto standard static FFmpeg provider for Linux/Windows,
  publishes per-date immutable release tags and keeps hardware encoders
  enabled. It publishes GPL builds (GPL v3).
- **evermeet.cx** keeps every past release at a stable, versioned URL and
  documents each build's configuration. The pinned build is compiled with
  `--enable-gpl` and includes `libx264`/`libx265`/`libvpx`, which the Web and
  Extreme presets rely on.
- **ffmpeg.martin-riedl.de** (a provider listed on the official
  ffmpeg.org/download.html page) publishes native Apple Silicon builds at
  immutable, versioned URLs with a `.sha256` file per artifact, signs its
  macOS binaries and notarizes the installer — the trust bar (stable URL +
  published checksum + identified provenance) that a native arm64 switch
  requires, so Apple Silicon no longer needs Rosetta 2.

## License considerations

All bundled FFmpeg/FFprobe binaries are GPL builds (BtbN: GPL v3, evermeet: GPL v3+, martin-riedl: GPL v2+, and Android: GPL v2+ with `--enable-gpl --enable-libx264` plus BSD-3-Clause `libwebp`). DropShrink invokes `ffmpeg` and `ffprobe` (including `libffmpeg.so` and `libffprobe.so` on Android) strictly as separate command-line processes, so DropShrink's own source code remains **MIT** (`LICENSE`), while the bundled binaries remain under their respective licenses (**GPL v2+ / GPL v3+ / BSD-3-Clause**) with Corresponding Source and build instructions documented in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md). The FFmpeg project requires an acknowledgement in the documentation — a "FFmpeg" mention with a link to <https://ffmpeg.org> satisfies this; the README already credits FFmpeg.

## How to bump a pin (deliberate, auditable change)

1. Pick the exact new artifact URL (a BtbN release tag, an evermeet version).
2. Download it **once** on a trusted machine and compute the SHA256
   (`sha256sum file` / `Get-FileHash -Algorithm SHA256`).
3. Update the constants at the top of `scripts/fetch-binaries.sh` and
   `scripts/fetch-binaries.ps1` (URL/file name + SHA256) in one commit, and
   the table above in the same commit.
4. Delete any stale `src-tauri/binaries/manifest-*.sha256` — or simply let
   the fetch scripts do it: a changed pin automatically invalidates the old
   manifest, so the next run re-downloads and re-verifies everything.
5. Run the fetch script locally — the checksum gate must pass before merging.
