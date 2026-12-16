# Testing

## Frontend (Vitest)

```bash
npm test          # single run (used by CI)
npm run test:watch
```

Coverage highlights:

- Zustand store: job add/update/remove/clear, late-event guards (events for
  unknown jobs and progress ticks racing with a cancel are ignored),
  retry reset, toasts.
- Queue action matrix (`src/lib/jobActions.ts`): which buttons a FileCard
  shows per status — including **cancel during `probing`**.
- Backend error translation (`unsupported_file: <path>`, `error.*` codes).
- i18n: fa/en key **parity**, non-empty values, identical `{placeholder}`
  sets per key, lookup + fallback behaviour.
- `fileExtension` validation and the supported-extension list.
- `FileCard` component tests (jsdom + Testing Library): status visuals,
  cancel/retry/remove wiring against mocked Tauri commands.

The suite is self-contained: no network, no Tauri runtime, no user files.

## Rust

```bash
cd src-tauri
cargo test --locked
```

Unit tests live next to the code (`#[cfg(test)] mod tests`):

- **state.rs** — slot scheduler (capacity respected, FIFO order, live
  capacity increase wakes every waiter), job registry rules
  (`set_job_status` never un-finishes, `remove_finished_job` refuses active
  jobs, `clear_finished_jobs` keeps active ones).
- **runner.rs** — atomic output reservation (unique under repetition and
  multi-threaded contention, skips pre-existing files, temp names keep the
  muxer extension) and **fake-ffmpeg integration tests**: a shell script
  standing in for the ffmpeg executable is spawned through the real
  `run_encode` path to verify progress piping and cancel/kill handling.
- **progress.rs** — the ffmpeg `-progress` stream parser (microsecond
  timestamps, clock strings, speed→ETA math, 99% cap, throttling, `N/A`
  tolerance).
- **presets.rs** — encoder argument plans per preset (CPU/HW paths, VP9,
  x265, metadata stripping, GIF palette filter, progress flags) and
  `output_ext` matrix.
- **settings.rs** — serde round-trip, camelCase contract with the frontend,
  forward-compatible loading of older settings files, `maxConcurrent`
  clamping (1..=8) so legacy settings stay readable.
- **commands.rs** — file extension → `JobKind` mapping.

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
