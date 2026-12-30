# Performance Budgets & Stage Telemetry

DropShrink tracks measurable stage metrics and defines release budgets across
Desktop (Windows, macOS, Linux) and Android (`arm64-v8a`).

## Stage Metrics Schema

Every job records local-only timing & encoder diagnostics in `StageMetrics`
(visible in **Advanced mode → Technical details** on each `FileCard`):

| Field | Unit | Meaning |
| --- | --- | --- |
| `importMs` | ms | Time spent preparing/importing input (`0` on Android zero-copy direct paths) |
| `probeMs` | ms | Wall time for `ffprobe` metadata inspection |
| `encodeMs` | ms | Wall time for the FFmpeg encode/convert pass |
| `saveMs` | ms | Export time to MediaStore / SAF / user folder (when applicable) |
| `encoderUsed` | string | Exact encoder used (e.g. `h264_mediacodec`, `hevc_mediacodec`, `libx264`) |
| `hwFallbackReason` | string | Last stderr detail when HW failed and fell back to CPU |

Hardware fallback counts are aggregated locally in `ResourcePolicy.hwFallbackCounts`
(never transmitted over the network).

## Official Performance Budgets

| Metric | Desktop Budget | Android (mid-range) Budget |
| --- | --- | --- |
| UI progress update rate | ≤ 3 Hz (330 ms coalescing) | ≤ 3 Hz (330 ms coalescing) |
| Queue re-renders on progress tick | 0 (`QueueList` + card identity isolated) | 0 |
| Slider settings disk writes while dragging | 0 (commit on release / 400 ms debounce) | 0 |
| Preview / thumbnail concurrency | ≤ 2 (`preview_sem`) | ≤ 2 (disabled under thermal/low-RAM pressure) |
| Cold app launch (to interactive UI) | ≤ 1.5 s | ≤ 2.5 s |
| Video `1080p` H.264 encode (HW vs SW) | Real-time ≥ 2× on GPU | Real-time ≥ 1.0× on MediaCodec HW |
| Max FFmpeg CPU threads on Android | `0` (auto on desktop) | `2–4` normal, `2` warm/low-RAM, `1` critical |
| Queue memory with 100 items | Virtualized (> 20 items) | Virtualized (> 20 items) |
| Thumbnail / preview cache cap | 100 thumbs / 50 previews (7-day TTL) | 100 thumbs / 50 previews (7-day TTL) |

## Thermal & Memory Tiers (Android)

Read natively from `PowerManager.getCurrentThermalStatus()` and
`ActivityManager.MemoryInfo` into `android_device_caps.json`:

| `throttleLevel` | Trigger | Threads | Max Parallel Jobs | Thumbnails |
| --- | --- | --- | --- | --- |
| `none` | Normal temp & RAM | `clamp(cores - 2, 2, 4)` | `1` (<6 cores) or `2` | Enabled |
| `moderate` | Thermal ≥ 2 (`MODERATE`), low-RAM, or `<512 MB` free RAM | `min(cores, 2)` | `1` | Disabled |
| `severe` | Thermal ≥ 4 (`CRITICAL`+) | `1` | `1` | Disabled |

## Regression Check

Before tagging a release:
1. Run `npm test` (verifies progress-batch reference stability and slider debouncing).
2. Run `cargo test` in `src-tauri/` (verifies resource policies, MediaCodec capability gating, and stage metrics).
3. Run `scripts/android-perf-bench.sh` across at least one low-end, mid-range, and flagship Android device and archive the resulting report alongside release notes.
