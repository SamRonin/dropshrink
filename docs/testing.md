# Testing

## Frontend (Vitest)

```bash
npm test          # single run (used by CI)
npm run test:watch
```

Coverage highlights:

- Zustand store: job add/update/remove/clear, late-event guards (events for
  unknown jobs and progress ticks racing with a cancel are ignored),
  **generation filtering** (events from a superseded retry attempt are
  dropped; a newer generation is adopted), the fast-finished-job regression
  (final state of an instantly finished file is never lost), `canceling`
  status handling, retry reset, toasts.
- Queue action matrix (`src/lib/jobActions.ts`): which buttons a FileCard
  shows per status — including **cancel during `probing`** — and the full
  status-label key map (incl. `canceling`).
- Backend error translation (`unsupported_file: <path>`, `file_not_readable`,
  `file_permission_denied`, `settings_*_failed`, `error.*` codes).
- i18n: fa/en key **parity**, non-empty values, identical `{placeholder}`
  sets per key, lookup + fallback behaviour.
- `fileExtension` validation and the supported-extension list.
- `FileCard` component tests (jsdom + Testing Library): status visuals,
  cancel/retry/remove wiring against mocked Tauri commands.

The suite is self-contained: no network, no Tauri runtime, no user files.

## Fetch scripts (bash, offline)

```bash
bash scripts/test-fetch-binaries.sh
```

Exercises the real `fetch-binaries.sh` logic with a stubbed downloader (no
network): fresh install + manifest write, **no re-download for verified
leftovers**, replacement on tampered/corrupt binaries or a missing/corrupt
manifest, replacement when the recorded pin no longer matches the script's
pin, and abort-without-install on download failure. Runs in CI (frontend
job).

## Rust

```bash
cd src-tauri
cargo test --locked
```

Unit tests live next to the code (`#[cfg(test)] mod tests`):

- **state.rs** — slot scheduler (capacity respected, FIFO order, live
  capacity increase wakes every waiter), the **central atomic update gate**
  (`apply_update`: generation stamping, stale-generation drops, work-state
  drops after a cancel request, no resurrection of finished attempts), job
  registry rules (`remove_finished_job`/`clear_finished_jobs` require a
  terminal status **and** an exited worker).
- **commands.rs** — file extension → `JobKind` mapping, input validation
  (unsupported extension, missing file, directory, **unreadable file**),
  **enqueue all-or-nothing** (an invalid path rejects the whole batch and
  registers nothing; enqueue never starts workers), `start_jobs` all-or-
  nothing + single-spawn guard, cancel core (`Canceling` + flag + prompt
  wake), retry core (refuses until the attempt really settled, then bumps
  the generation).
- **runner.rs** — atomic output reservation (unique under repetition and
  multi-threaded contention, skips pre-existing files, temp names keep the
  muxer extension) and **fake-ffmpeg integration tests**: a shell script
  standing in for the ffmpeg executable is spawned through the real
  `run_encode` path to verify progress piping and cancel/kill handling
  (Unix; a powershell twin covers the Windows kill path), plus **mock-app
  lifecycle tests** (`tauri::test`): cancel before start / while queued,
  retry gating across generations with stale-event rejection, fast job
  publishing its final state, cancel during encode (process killed, files
  cleaned, worker settled) and cancellable probing.
- **probe.rs**-covered cancellable probe paths are exercised through the
  runner mock-app tests (probe registers a kill switch, a cancel stops
  ffprobe and releases it).
- **progress.rs** — the ffmpeg `-progress` stream parser (microsecond
  timestamps, clock strings, speed→ETA math, 99% cap, throttling, `N/A`
  tolerance).
- **presets.rs** — encoder argument plans per preset (CPU/HW paths, VP9,
  x265, metadata stripping, GIF palette filter, progress flags) and
  `output_ext` matrix.
- **settings.rs** — serde round-trip, camelCase contract with the frontend,
  forward-compatible loading of older settings files, `maxConcurrent`
  clamping (1..=8), atomic save round-trip and **explicit failure reporting**
  (uncreatable directory / read-only parent).

### Fake FFmpeg vs. real FFmpeg

The fake-ffmpeg integration tests are the *only* tests that spawn processes;
they run a platform-specific stub and are therefore gated `#[cfg(unix)]`
(they exercise the real `tokio::process` code path without needing an actual
FFmpeg install). No test in the suite requires a real FFmpeg binary, a GUI
session, or any file outside a temporary directory, so `cargo test --locked`
works unchanged on any developer machine and on CI.

### Known environment notes

- On Linux the crate links GTK/WebKit (Tauri). CI installs the standard
  Tauri Linux packages (see `.github/workflows/ci.yml`); the same list is
  documented in the README's development section.
- Windows runs the full unit suite (the fake-ffmpeg tests are skipped by
  `#[cfg(unix)]`).

## Real-device Android performance benchmarks

Run the ADB benchmark harness against low-end, mid-range, and flagship Android
devices before cutting a release:

```bash
bash scripts/android-perf-bench.sh app.dropshrink.desktop /path/to/sample.mp4
```

It measures cold-start latency (`am start -W`), memory PSS (`dumpsys meminfo`),
thermal state (`dumpsys thermalservice`), UI frame drops (`dumpsys gfxinfo`),
and compares `h264_mediacodec` (NDK VBR NV12) against `libx264` on the bundled
`libffmpeg.so`.

See [docs/performance-budgets.md](performance-budgets.md) for official
Android & Desktop performance budgets and [docs/ux-validation.md](ux-validation.md)
for the usability testing protocol.
