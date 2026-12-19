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
| Android arm64-v8a | `aarch64-linux-android` | Built from source by `scripts/build-android-ffmpeg.sh`: FFmpeg `9.1`, libwebp `1.6.0`, x264 commit `b35605a` (see the license section) | `libffmpeg.so` / `libffprobe.so` (source build, not a download) | source-verified: FFmpeg and libwebp archive SHA256 checked in the script |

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

DropShrink's own source code is MIT-licensed (see `LICENSE`). The FFmpeg,
FFprobe, and x264 binaries that ship with the app are **separate programs**
under their own licenses, and the app runs them as external processes. Those
binaries are GPL-licensed, so the GPL terms apply to them, not to the MIT code.

| Build | Binary | License of the binary | Why |
| --- | --- | --- | --- |
| Desktop (Linux, Windows) | BtbN `*-gpl` builds | GPL v3 | the `gpl` variant of BtbN's pinned builds (see the pin table) |
| Desktop (macOS arm64) | martin-riedl build | GPL | see the pin table |
| Desktop (macOS Intel) | evermeet.cx `9.1-tessus` | GPL v3+ | `--enable-gpl --enable-version3` |
| Android arm64-v8a | `scripts/build-android-ffmpeg.sh` | **GPL v2 or later** | `--enable-gpl` without `--enable-version3`, `--enable-libx264` |

The Android build is GPL v2 or later, not v3, because it does not pass
`--enable-version3`. Its GPL component is **libx264**, which upstream
licenses as GPL-2+ (a commercial license is also offered by the x264 project).
**libwebp** is BSD-3-Clause and **zlib** has the zlib license. Those are
permissive and don't change the GPL status of the combined binary.

### Corresponding source (what must be offered)

Anyone who receives a DropShrink build that contains these binaries can get
the matching source from the locations below. They are pinned and
checksum-verified, so the offer does not depend on a moving target:

- **DropShrink (this repository, MIT):** the tag of the release, for example
  `v0.6.1`. It includes the build scripts and patches used for the Android
  binaries.
- **FFmpeg 9.1** (Android, and the source of the desktop builds):
  `https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz`, SHA256
  `1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433`.
- **x264** (Android): commit `b35605ace3ddf7c1a5d67a2eb553f034aef41d55` of
  `https://code.videolan.org/videolan/x264.git`.
- **libwebp 1.6.0** (Android): `https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-1.6.0.tar.gz`,
  SHA256 `e4ab7009bf0629fd11982d4c2aa83964cf244cffba7347ecd39019a9e38c4564`.
- **Desktop sidecars:** the BtbN and evermeet/martin-riedl artifacts listed
  in the pin table above. Each one has a stable, versioned URL.

The Android APK ships `libffmpeg.so` and `libffprobe.so`, which are native
executables. Their GPL obligations apply to the binaries themselves: they
must stay available with the corresponding source, and the license texts
must be provided. The FFmpeg project asks for an acknowledgement, and the
README credits FFmpeg with a link to <https://ffmpeg.org>.

This section documents the licensing for maintainers. It is not legal
advice. Changing the GPL build options (`--enable-gpl`, `--enable-version3`,
`--enable-libx264`) or the pinned versions changes these obligations, so
update this section in the same change.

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
