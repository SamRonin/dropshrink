# FFmpeg / FFprobe Sidecar Binaries

DropShrink ships minimal, custom-compiled, SHA-256-verified `ffmpeg` and `ffprobe` sidecars built from pinned upstream source archives using two independent profiles:

1. **`ffmpeg` profile:** keeps only the codecs, decoders, demuxers, muxers, filters, `lavfi`, `file`/`pipe` protocols, and platform hardware encoders (`NVENC`, `QSV`, `VAAPI`, `VideoToolbox`, Android `MediaCodec`) that DropShrink uses. Strips `ffplay`, `ffprobe`, docs, debug symbols, network protocols, and unused devices/encoders/muxers/filters.
2. **`ffprobe` profile:** strips **all** encoders, muxers, filters, hwaccels, and devices — retaining only decoders, demuxers, parsers, `file`/`pipe` protocols, and JSON stream/format probing.

## Build Scripts

- **Linux (`x86_64`, `aarch64`) & macOS (`arm64`, `x86_64` cross-compile):** [`scripts/build-desktop-ffmpeg.sh`](../scripts/build-desktop-ffmpeg.sh)
  - Supports `--link-mode static|shared` and `--compare-links` to measure static vs shared totals honestly.
- **Windows (`x64`, `ARM64`):** [`scripts/build-desktop-ffmpeg.ps1`](../scripts/build-desktop-ffmpeg.ps1) (wraps the same pinned builder inside MSYS2 `MINGW64` / `CLANGARM64`).
- **Android (`arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86`):** [`scripts/build-android-ffmpeg.sh`](../scripts/build-android-ffmpeg.sh) (NDK `27.2.12479018`).
- **Parity & size verification:** [`scripts/feature-parity-test.sh`](../scripts/feature-parity-test.sh), [`scripts/feature-parity-test.ps1`](../scripts/feature-parity-test.ps1), [`scripts/measure-release-size.sh`](../scripts/measure-release-size.sh), [`scripts/measure-release-size.ps1`](../scripts/measure-release-size.ps1).

Every source pin and SHA-256 checksum is recorded in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md).

## Static vs Shared Linking

Release builds default to **static** linking (`--link-mode static`) so every bundle stays self-contained, avoids system library mismatches, and keeps macOS code signing and Windows packaging straightforward. Use `--compare-links` (or the `compare_links` input on `release.yml`) to measure static vs shared totals side-by-side in `$GITHUB_STEP_SUMMARY`.

## Re-validation & Local Dev Fallback

Both build scripts and the legacy fetch scripts (`scripts/fetch-binaries.sh` / `scripts/fetch-binaries.ps1`) write a per-target `src-tauri/binaries/manifest-<triple>.sha256` recording exact installed binary checksums and pin identifiers. Leftover binaries are never blindly reused if their checksum or pin no longer matches.
