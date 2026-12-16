# Pinned FFmpeg/FFprobe sidecar sources

DropShrink bundles FFmpeg/FFprobe as Tauri `externalBin` sidecars. Every
artifact is **version-pinned** and verified against a **SHA256 checksum**
before it may enter a build (`scripts/fetch-binaries.sh` /
`scripts/fetch-binaries.ps1`). A mismatching or failed download aborts the
build — nothing unverified is ever packaged.

## Current pins

| Platform | Target triple | Source | Pinned artifact | SHA256 |
| --- | --- | --- | --- | --- |
| Linux x64 | `x86_64-unknown-linux-gnu` | [BtbN FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-12-15-12-47), tag `autobuild-2026-12-15-12-47` | `ffmpeg-N-129999-g28c10b376f-linux64-gpl.tar.xz` (ffmpeg + ffprobe) | `89000e43508399194da3fd15f9923a15b874ab9a52893138f6ef2d641a8473fa` |
| Windows x64 | `x86_64-pc-windows-msvc` | [BtbN FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds/releases/tag/autobuild-2026-12-15-12-47), tag `autobuild-2026-12-15-12-47` | `ffmpeg-N-129999-g28c10b376f-win64-gpl.zip` (ffmpeg.exe + ffprobe.exe) | `42a2eb5b633e469b5db993d4c75ab1d5434bf9d6f0dfbe8079d0f396208940af` |
| Windows ARM64 | `aarch64-pc-windows-msvc` | Same BtbN artifact as x64 — the x64 build runs under Windows' built-in x64 emulation | (as above) | (as above) |
| macOS Intel + Apple Silicon | `x86_64-apple-darwin`, `aarch64-apple-darwin` | [evermeet.cx](https://evermeet.cx/ffmpeg/), version `9.1` (`9.1-tessus`, `--enable-gpl --enable-version3`, includes libx264/libx265/libvpx) | `ffmpeg-9.1.zip` | `9962f7b3c01af9ac89673c91df9ef998343a280ac0857c295e2d2a301820598a` |
| macOS Intel + Apple Silicon | (ffprobe) | evermeet.cx version `9.1` | `ffprobe-9.1.zip` | `fe81b028c213d6387a5c6b315692b3ceddcd31eb6dae55bbcae257a862573918` |

Notes:

- The evermeet.cx macOS builds are x86_64 Mach-O binaries; Apple Silicon runs
  them through Rosetta 2 (this was the pre-existing fallback path, now the
  primary pinned source).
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

## License considerations

Both pinned artifacts are GPL builds (BtbN: GPL v3, evermeet: GPL v3+, see
`--enable-gpl --enable-version3`). Distributing DropShrink together with
these binaries means the bundled FFmpeg binaries remain under the GPL and
their source must be offered to recipients (the app itself stays MIT;
the two licenses are kept separate). The FFmpeg project requires an
acknowledgement in the documentation — a "FFmpeg" mention with a link to
<https://ffmpeg.org> satisfies this; the README already credits FFmpeg.

## How to bump a pin (deliberate, auditable change)

1. Pick the exact new artifact URL (a BtbN release tag, an evermeet version).
2. Download it **once** on a trusted machine and compute the SHA256
   (`sha256sum file` / `Get-FileHash -Algorithm SHA256`).
3. Update the constants at the top of `scripts/fetch-binaries.sh` and
   `scripts/fetch-binaries.ps1` (URL/file name + SHA256) in one commit, and
   the table above in the same commit.
4. Run the fetch script locally — the checksum gate must pass before merging.
