use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::jobs::{JobKind, JobMode, JobStatus, JobUpdate, Preset, StageMetrics};
use crate::presets;
use crate::probe;
use crate::progress::ProgressParser;
use crate::state::{AppState, SlotGuard};

const ERROR_FFMPEG_MISSING: &str = "error.ffmpeg_missing";
const ERROR_UNSUPPORTED: &str = "error.unsupported_file";
const ERROR_CANCELED: &str = "error.canceled";
const ERROR_ENCODE_FAILED: &str = "error.encode_failed";

const WARNING_HW_FALLBACK: &str = "warning.hw_fallback";
const WARNING_OUTPUT_REMOVED: &str = "warning.output_removed";
const WARNING_ASSET_SCOPE: &str = "warning.asset_scope";

/// Sentinel returned by the cancellable probe when the attempt was stopped.
pub const PROBE_CANCELED: &str = "probe_canceled";

pub fn emit<R: Runtime>(app: &AppHandle<R>, update: JobUpdate) {
    let _ = app.emit("job-update", update);
}

/// Central worker-update path: validate the update against the job's current
/// generation **atomically** (`AppState::apply_update`) and only emit when it
/// was accepted. Every status/progress change and every event a worker
/// produces goes through here, so a superseded worker can never touch — or
/// even observe — the attempt that replaced it.
/// Sync Android's `CompressionService` foreground notification snapshot.
/// Throttles pure progress ticks (~350ms) while always flushing status changes
/// immediately so the notification stays responsive without wasting CPU/IO.
pub fn sync_android_service<R: Runtime>(app: &AppHandle<R>, force: bool) {
    #[cfg(target_os = "android")]
    {
        let state = app.state::<AppState>();
        let cache_dir = state.app_cache_dir.lock().unwrap().clone();
        let Some(cache_dir) = cache_dir else {
            return;
        };
        let now = crate::android_sync::now_ms();
        let last = state.last_service_write_ms.load(Ordering::Relaxed);
        if !force && now.saturating_sub(last) < 350 {
            return;
        }
        state.last_service_write_ms.store(now, Ordering::Relaxed);
        let lang = state.ui_lang.lock().unwrap().clone();
        let jobs = state.snapshot_jobs();
        let paused = state.queue_paused.load(Ordering::SeqCst);
        let policy = state.current_policy();
        crate::android_sync::write_service_state(
            &cache_dir,
            &lang,
            &jobs,
            paused,
            &policy.throttle_level,
        );
    }
    #[cfg(not(target_os = "android"))]
    let _ = (app, force);
}

pub fn apply_emit<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    generation: u64,
    update: JobUpdate,
) -> bool {
    let status_changed = update.status.is_some();
    let state = app.state::<AppState>();
    match state.apply_update(id, generation, update) {
        Some(stamped) => {
            emit(app, stamped);
            sync_android_service(app, status_changed);
            true
        }
        None => false,
    }
}

/// Resolve to `Ok` only while the cancel flag is clear; wakes on the job's
/// cancel notification (or notices the flag directly when the notification
/// raced ahead of this await). Used to abort waits that would otherwise keep
/// a canceled attempt alive (slot waiting, probe/encode running).
async fn wait_cancel(cancel: &Arc<std::sync::atomic::AtomicBool>, notify: &Arc<Notify>) {
    loop {
        if cancel.load(Ordering::SeqCst) {
            return;
        }
        notify.notified().await;
    }
}

async fn wait_while_paused(paused: &std::sync::atomic::AtomicBool, notify: &Arc<Notify>) {
    loop {
        if !paused.load(Ordering::SeqCst) {
            return;
        }
        notify.notified().await;
    }
}

/// The terminal update of a canceled attempt (process stopped, files cleaned).
pub(crate) fn canceled_update(id: &str) -> JobUpdate {
    JobUpdate {
        status: Some(JobStatus::Canceled),
        error: Some(Some(ERROR_CANCELED.into())),
        eta_secs: Some(None),
        fps: Some(None),
        kbps: Some(None),
        ..JobUpdate::new(id)
    }
}

/// The terminal update of a failed attempt.
fn error_update(id: &str, message: &str) -> JobUpdate {
    JobUpdate {
        status: Some(JobStatus::Error),
        error: Some(Some(message.to_string())),
        eta_secs: Some(None),
        fps: Some(None),
        kbps: Some(None),
        ..JobUpdate::new(id)
    }
}

/// Schedule a job on the async runtime (the queue picks it up via slots).
/// The worker captures the job's current generation so a stale worker (one
/// that was still queued when the job got canceled and retried) exits instead
/// of running alongside its replacement. The `started` marker is claimed
/// under the same lock that reads the generation, so a double `start_jobs`
/// can never spawn two workers for one attempt.
pub fn spawn_job<R: Runtime>(app: AppHandle<R>, state: &AppState, id: &str) {
    let generation = {
        let mut jobs = state.jobs.lock().unwrap();
        let Some(control) = jobs.get_mut(id) else {
            return; // job vanished between registration and spawn
        };
        if control.started || control.is_finished() {
            // A worker was already spawned (or the attempt already settled) —
            // a duplicated start request must not create a second worker.
            return;
        }
        control.started = true;
        control.generation
    };
    let id = id.to_string();
    tauri::async_runtime::spawn(async move {
        run_job(app, id, generation).await;
    });
}

/// Exit bookkeeping every worker runs as its very last step: mark the attempt
/// as really settled (worker exited, process stopped, cleanup done). Only the
/// worker of the **current** generation may mark the job settled, so a zombie
/// worker can never unlock retry or removal for the attempt that replaced it.
/// Together with the terminal status written just before, this is what allows
/// retry/removal — a bare terminal status alone never does.
fn settle_worker<R: Runtime>(app: &AppHandle<R>, id: &str, generation: u64) {
    let state = app.state::<AppState>();
    let mut fallback = false;
    {
        let mut jobs = state.jobs.lock().unwrap();
        if let Some(control) = jobs.get_mut(id) {
            if control.generation == generation {
                if !control.status.is_terminal() {
                    // Safety net for paths that could otherwise leave a
                    // non-terminal status behind forever.
                    control.status = JobStatus::Canceled;
                    fallback = true;
                }
                control.worker_done = true;
            }
        }
    }
    if fallback {
        let mut update = canceled_update(id);
        update.generation = Some(generation);
        emit(app, update);
    }
    sync_android_service(app, true);
}

async fn run_job<R: Runtime>(app: AppHandle<R>, id: String, generation: u64) {
    // The attempt computes its outcome (and cleans up its files) without
    // emitting a terminal event; the terminal update goes through the same
    // atomic generation gate as everything else, right before the worker
    // marks the attempt settled.
    if let Some(update) = run_attempt(&app, &id, generation).await {
        apply_emit(&app, &id, generation, update);
    }
    settle_worker(&app, &id, generation);
}

/// Atomically claim an unused output name in `dir` and derive the temp file
/// that ffmpeg writes into. Returns `(final_path, temp_path)`.
///
/// Why this shape:
/// - The final name is claimed with `create_new`, which is atomic on Windows,
///   macOS and Linux. The old "check `exists()`, then use it" was a TOCTOU
///   race: two parallel jobs with the same file name could both observe "not
///   exists" and pick the same output path (and `-y` would overwrite).
/// - ffmpeg writes to the temp file, which keeps the real extension (so the
///   correct muxer is chosen) plus a unique marker. On success it is renamed
///   over the *empty reservation we own* — a rename can therefore never
///   replace a pre-existing user file.
/// - On failure or cancel the temp file and the reservation are removed, so
///   no half-written output or stale placeholder survives.
fn reserve_output_path(dir: &Path, raw_stem: &str, ext: &str) -> io::Result<(PathBuf, PathBuf)> {
    let stem = crate::proc::sanitize_stem(raw_stem);
    std::fs::create_dir_all(dir)?;

    let mut final_path = dir.join(format!("ds-{stem}.{ext}"));
    let mut counter = 0u32;
    loop {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&final_path)
        {
            Ok(_reservation) => break,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                counter += 1;
                final_path = dir.join(format!("ds-{stem}-{counter}.{ext}"));
            }
            Err(err) => return Err(err),
        }
    }

    let mut temp_path;
    let mut attempt = 0u32;
    loop {
        temp_path = dir.join(format!(
            "ds-{stem}.part-{}-{attempt}.{ext}",
            Uuid::new_v4().simple()
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(_) => break,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
            Err(err) => {
                // Keep the claim consistent: release the reserved final name.
                let _ = std::fs::remove_file(&final_path);
                return Err(err);
            }
        }
    }

    Ok((final_path, temp_path))
}

/// Best-effort cleanup of a failed or canceled attempt: the half-written temp
/// file and the (empty) reservation of the final name.
fn cleanup_output_files(final_path: &Path, temp_path: &Path) {
    let _ = std::fs::remove_file(temp_path);
    let _ = std::fs::remove_file(final_path);
}

/// Result of one ffmpeg encode attempt.
struct EncodeOutcome {
    exit_code: Option<i32>,
    stderr_tail: Vec<String>,
}

impl EncodeOutcome {
    fn success(&self) -> bool {
        self.exit_code == Some(0)
    }
}

/// Spawn ffmpeg once, wire up progress + stderr readers, wait for it to exit.
///
/// `on_update` receives progress ticks; it is injectable so tests can run
/// this function against a fake ffmpeg executable without a Tauri handle.
/// While the child runs, a kill switch (`Notify`) is registered on the job so
/// `cancel_job` can stop the encode immediately — the waiter exclusively owns
/// the child (with `kill_on_drop`), so nothing can block or leak the process.
async fn run_encode(
    state: &AppState,
    id: &str,
    ffmpeg_path: &str,
    args: &[String],
    total_secs: Option<f64>,
    on_update: Arc<dyn Fn(JobUpdate) + Send + Sync>,
) -> EncodeOutcome {
    let mut child = match crate::proc::tokio_command(ffmpeg_path)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            return EncodeOutcome {
                exit_code: None,
                stderr_tail: vec![format!("spawn_failed: {err}")],
            };
        }
    };

    // Take the pipes first; the child itself stays owned by the waiter below.
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    // Register the kill switch so cancel_job can stop this encode promptly.
    let kill_switch = Arc::new(Notify::new());
    {
        let mut jobs = state.jobs.lock().unwrap();
        if let Some(control) = jobs.get_mut(id) {
            let canceled = control.cancel.load(Ordering::SeqCst);
            control.kill = Some(Arc::clone(&kill_switch));
            if canceled {
                // cancel_job ran before the switch existed — kill right away.
                kill_switch.notify_one();
            }
        }
    }

    // --- Progress reader (stdout: `-progress pipe:1` key=value lines) --------
    let progress_handle = tokio::spawn({
        let id = id.to_string();
        let mut parser = ProgressParser::new(total_secs);
        async move {
            if let Some(stdout) = stdout {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Some(tick) = parser.feed(&line) else {
                        continue;
                    };
                    on_update(JobUpdate {
                        progress: Some(tick.percent),
                        eta_secs: Some(tick.eta_secs),
                        fps: Some(tick.fps),
                        kbps: Some(tick.kbps),
                        ..JobUpdate::new(&id)
                    });
                    if tick.finished {
                        break;
                    }
                }
            }
        }
    });

    // --- stderr collector (last lines become the error message, line-capped) -
    let stderr_handle = tokio::spawn(async move {
        let mut tail: Vec<String> = Vec::new();
        if let Some(stderr) = stderr {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tail.len() >= 12 {
                    tail.remove(0);
                }
                let capped: String = line.chars().take(512).collect();
                tail.push(capped);
            }
        }
        tail
    });

    // Wait for a natural exit, or stop the process as soon as cancel_job
    // signals the kill switch. Reaping after kill is bounded so a stuck child
    // or pipe can never deadlock `settle_worker`.
    let status = tokio::select! {
        status = child.wait() => status.ok(),
        _ = kill_switch.notified() => {
            let _ = child.start_kill();
            tokio::time::timeout(crate::proc::KILL_WAIT_TIMEOUT, child.wait())
                .await
                .ok()
                .and_then(Result::ok)
        }
    };
    let exit_code = status.and_then(|s| s.code());

    // Release the kill switch in the registry.
    {
        let mut jobs = state.jobs.lock().unwrap();
        if let Some(control) = jobs.get_mut(id) {
            control.kill = None;
        }
    }

    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), progress_handle).await;
    let stderr_tail = tokio::time::timeout(std::time::Duration::from_secs(2), stderr_handle)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();

    EncodeOutcome {
        exit_code,
        stderr_tail,
    }
}

/// One full encode attempt: probe → reserve output → encode → publish.
async fn run_attempt<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    generation: u64,
) -> Option<JobUpdate> {
    // Clone before borrowing state so the handle can move into sub-tasks.
    let task_app = app.clone();
    let state = app.state::<AppState>();

    // Snapshot the job spec + cancel flag without holding the lock across awaits.
    let (spec, cancel, cancel_notify) = {
        let jobs = state.jobs.lock().unwrap();
        match jobs.get(id) {
            Some(control) => (
                control.spec.clone(),
                std::sync::Arc::clone(&control.cancel),
                std::sync::Arc::clone(&control.cancel_notify),
            ),
            None => return None, // job was removed before its worker started
        }
    };

    // NOTE: the cancel flag is intentionally NOT reset here. A cancel recorded
    // while the job was queued or waiting for a slot must survive the worker
    // actually starting; only retry_job resets the flag, and only once the
    // previous attempt is fully stopped.
    if cancel.load(Ordering::SeqCst) {
        // cancel_job already switched the UI to `Canceling`; this worker only
        // reports the real end of the attempt (nothing ran, nothing to clean).
        return Some(canceled_update(id));
    }

    // Wait while the queue is paused (clean scheduler-level pause avoids
    // SIGSTOPing Android MediaCodec hardware sessions).
    if state.queue_paused.load(Ordering::SeqCst) {
        tokio::select! {
            _ = wait_while_paused(&state.queue_paused, &state.pause_notify) => {}
            _ = wait_cancel(&cancel, &cancel_notify) => return Some(canceled_update(id)),
        }
    }

    // Acquire a slot respecting both user settings and active thermal/RAM cap,
    // aborting instantly if canceled while waiting.
    let policy_at_acquire = state.current_policy();
    let _slot_guard = tokio::select! {
        _ = state.acquire_slot_limited(policy_at_acquire.effective_max_concurrent) => Some(SlotGuard(&state)),
        _ = wait_cancel(&cancel, &cancel_notify) => None,
    };
    if _slot_guard.is_none() {
        return Some(canceled_update(id));
    }

    // A retry that superseded this worker (generation moved on) stops the job
    // right here — silently; the replacement attempt owns the job now.
    if !state.is_current_generation(id, generation) {
        return None;
    }
    if cancel.load(Ordering::SeqCst) {
        return Some(canceled_update(id));
    }

    // --- FFmpeg availability -------------------------------------------------
    let ffmpeg_status = {
        let guard = state.ffmpeg.read().unwrap();
        guard.clone()
    };
    let Some(ffmpeg_status) = ffmpeg_status.filter(|s| s.ffmpeg_path.is_some()) else {
        return Some(error_update(id, ERROR_FFMPEG_MISSING));
    };

    let settings = state.settings.lock().unwrap().clone();

    apply_emit(
        app,
        id,
        generation,
        JobUpdate {
            status: Some(JobStatus::Probing),
            progress: Some(Some(0.0)),
            error: Some(None),
            warning: Some(None),
            output_size: Some(None),
            ..JobUpdate::new(id)
        },
    );

    // GIF output is decided before probing: GIFs keep their format in Compress mode.
    let is_gif_input = spec.kind == JobKind::Image && presets::is_gif(&spec.input_path);

    // --- Probe (videos, audio, and GIFs for frame rate / duration) -----------
    let mut media = None;
    let mut probe_ms: Option<u64> = None;
    if matches!(spec.kind, JobKind::Video | JobKind::Audio) {
        let Some(ffprobe) = ffmpeg_status.ffprobe_path.clone() else {
            return Some(error_update(id, ERROR_FFMPEG_MISSING));
        };
        let probe_start = std::time::Instant::now();
        match probe::probe_cancellable(&state, id, &ffprobe, Path::new(&spec.input_path)).await {
            Ok(info) => {
                probe_ms = Some(probe_start.elapsed().as_millis() as u64);
                media = Some(info);
            }
            Err(err) => {
                if err == PROBE_CANCELED {
                    return Some(canceled_update(id));
                }
                let message = if err.contains("unsupported") {
                    ERROR_UNSUPPORTED.to_string()
                } else {
                    format!("{ERROR_ENCODE_FAILED}: {err}")
                };
                return Some(error_update(id, &message));
            }
        }
    }

    if is_gif_input && spec.mode == JobMode::Compress {
        if let Some(ffprobe) = ffmpeg_status.ffprobe_path.clone() {
            let probe_start = std::time::Instant::now();
            if let Ok(info) =
                probe::probe_cancellable(&state, id, &ffprobe, Path::new(&spec.input_path)).await
            {
                probe_ms = Some(probe_start.elapsed().as_millis() as u64);
                media = Some(info);
            }
        }
    }

    if !state.is_current_generation(id, generation) {
        return None;
    }
    if cancel.load(Ordering::SeqCst) {
        return Some(canceled_update(id));
    }

    // --- Compute the output path --------------------------------------------
    let raw_ext = presets::resolve_output_ext(
        spec.mode,
        spec.preset,
        spec.kind,
        &spec.input_path,
        spec.target_format.as_deref(),
        &settings,
        &ffmpeg_status,
    );
    let ext = presets::refine_output_ext(raw_ext, spec.kind, spec.mode, &ffmpeg_status);
    let stem = spec
        .file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem.to_string())
        .unwrap_or_else(|| spec.file_name.clone());
    let dir: PathBuf = if !settings.auto_save {
        crate::settings::staging_output_dir(app)
    } else if cfg!(target_os = "android") {
        // Android stages the encoded file in app cache; the MediaStore bridge
        // immediately exports it to `Download/DropShrink` when the job finishes.
        crate::settings::staging_output_dir(app)
    } else {
        match settings
            .output_dir
            .as_ref()
            .filter(|d| !d.trim().is_empty())
        {
            Some(custom) => PathBuf::from(custom),
            None => crate::settings::resolve_default_output_dir(app),
        }
    };
    let (output, temp_output) = match reserve_output_path(&dir, &stem, &ext) {
        Ok(paths) => paths,
        Err(err) => {
            return Some(error_update(id, &format!("output_reserve_failed: {err}")));
        }
    };
    // The preview/diff UI reads the compressed output through the asset
    // protocol once the job is done — allow exactly this file and record any
    // scope error so it is never silently swallowed.
    let mut scope_warning = crate::commands::allow_asset_file(app, &output).err();
    let output_str = output.to_string_lossy().to_string();

    apply_emit(
        app,
        id,
        generation,
        JobUpdate {
            status: Some(JobStatus::Processing),
            output_path: Some(output_str.clone()),
            ..JobUpdate::new(id)
        },
    );

    // --- Encode loop: HW first (when enabled), one CPU retry on HW failure ---
    let mut settings_eff = settings.clone();
    let mut warning: Option<String> = None;
    let mut encoder_used: Option<String> = None;
    let mut hw_fallback_reason: Option<String> = None;
    let mut encode_ms: Option<u64> = None;
    let total_secs = media.as_ref().and_then(|m| m.duration_secs);
    let ffmpeg_path = ffmpeg_status.ffmpeg_path.clone().unwrap_or_default();
    let ffmpeg_threads = state.current_policy().ffmpeg_threads;

    let on_update: Arc<dyn Fn(JobUpdate) + Send + Sync> = {
        let emit_app = task_app.clone();
        let id = id.to_string();
        Arc::new(move |update: JobUpdate| {
            apply_emit(&emit_app, &id, generation, update);
        })
    };

    let outcome = loop {
        // A cancel that arrives between attempts must not spawn another encode.
        if cancel.load(Ordering::SeqCst) || !state.is_current_generation(id, generation) {
            break EncodeOutcome {
                exit_code: None,
                stderr_tail: Vec::new(),
            };
        }
        let plan = match spec.kind {
            JobKind::Video => presets::plan_video_for_ext_with_threads(
                spec.mode,
                spec.preset,
                &ext,
                &settings_eff,
                &ffmpeg_status,
                &spec.input_path,
                &temp_output.to_string_lossy(),
                media.as_ref().expect("video jobs are always probed"),
                ffmpeg_threads,
            ),
            JobKind::Audio => {
                let mut args = presets::build_audio_args_with_threads(
                    spec.mode,
                    spec.preset,
                    &ext,
                    &spec.input_path,
                    &temp_output.to_string_lossy(),
                    &settings_eff,
                    &ffmpeg_status,
                    media.as_ref().expect("audio jobs are always probed"),
                    true,
                    ffmpeg_threads,
                );
                if let Some(out) = args.pop() {
                    args.extend(["-progress".into(), "pipe:1".into(), "-nostats".into(), out]);
                }
                presets::EncodePlan {
                    args,
                    hw_encoder: None,
                    encoder_label: format!("audio-{ext}"),
                }
            }
            JobKind::Image => {
                let (args, label) = if ext == "gif" {
                    (
                        presets::build_gif_args(
                            spec.preset,
                            &spec.input_path,
                            &temp_output.to_string_lossy(),
                            &settings_eff,
                            media.as_ref().and_then(|m| m.fps),
                        ),
                        "gif-palette".to_string(),
                    )
                } else {
                    (
                        presets::build_image_args_for_ext(
                            spec.mode,
                            spec.preset,
                            &ext,
                            &spec.input_path,
                            &temp_output.to_string_lossy(),
                            &settings_eff,
                        ),
                        format!("image-{ext}"),
                    )
                };
                presets::EncodePlan {
                    args,
                    hw_encoder: None,
                    encoder_label: label,
                }
            }
        };

        encoder_used = Some(plan.encoder_label.clone());
        let encode_start = std::time::Instant::now();
        let outcome = run_encode(
            &state,
            id,
            &ffmpeg_path,
            &plan.args,
            total_secs,
            Arc::clone(&on_update),
        )
        .await;
        encode_ms = Some(encode_start.elapsed().as_millis() as u64);

        // Killed via cancel_job → report "canceled" regardless of exit code.
        if cancel.load(Ordering::SeqCst) {
            break outcome;
        }
        if outcome.success() {
            break outcome;
        }

        // Hardware encoder failed → record diagnostic & fall back to CPU once.
        if let Some(hw_name) = plan.hw_encoder {
            if settings_eff.hw_accel {
                state.record_hw_fallback(hw_name);
                hw_fallback_reason =
                    outcome.stderr_tail.last().cloned().or_else(|| {
                        Some(format!("{hw_name} failed (exit={:?})", outcome.exit_code))
                    });
                settings_eff.hw_accel = false;
                warning = Some(WARNING_HW_FALLBACK.to_string());
                apply_emit(
                    &task_app,
                    id,
                    generation,
                    JobUpdate {
                        status: Some(JobStatus::Processing),
                        progress: Some(Some(0.0)),
                        error: Some(None),
                        warning: Some(warning.clone()),
                        ..JobUpdate::new(id)
                    },
                );
                continue;
            }
        }

        break outcome;
    };

    drop(_slot_guard);

    let existing_import_ms = state
        .jobs
        .lock()
        .unwrap()
        .get(id)
        .and_then(|c| c.last_metrics.as_ref())
        .and_then(|m| m.import_ms);
    let metrics = StageMetrics {
        import_ms: existing_import_ms,
        probe_ms,
        encode_ms,
        save_ms: None,
        encoder_used,
        hw_fallback_reason,
    };

    // --- Final status ---------------------------------------------------------
    if !state.is_current_generation(id, generation) {
        // Superseded by a retry: the replacement worker owns this job now.
        // Nothing is emitted — the retry already announced the fresh attempt.
        cleanup_output_files(&output, &temp_output);
        return None;
    }

    if cancel.load(Ordering::SeqCst) {
        cleanup_output_files(&output, &temp_output);
        let mut update = canceled_update(id);
        update.warning = Some(warning);
        return Some(update);
    }

    if !outcome.success() {
        cleanup_output_files(&output, &temp_output);
        let tail: Vec<String> = outcome
            .stderr_tail
            .iter()
            .rev()
            .take(4)
            .rev()
            .cloned()
            .collect();
        let message = if tail.is_empty() {
            format!("{ERROR_ENCODE_FAILED} (exit = {:?})", outcome.exit_code)
        } else {
            format!("{ERROR_ENCODE_FAILED}: {}", tail.join("\n"))
        };
        let mut update = error_update(id, &message);
        update.warning = Some(warning);
        update.metrics = Some(Some(metrics));
        return Some(update);
    }

    // --- Size guard: never keep an output that got *bigger* ------------------
    // Checked on the temp file, before the result is published at all.
    let Some(output_size) = std::fs::metadata(&temp_output).ok().map(|m| m.len()) else {
        // ffmpeg exited 0 but produced no file — never report success.
        cleanup_output_files(&output, &temp_output);
        return Some(error_update(
            id,
            &format!("{ERROR_ENCODE_FAILED} (no output file)"),
        ));
    };

    let enforce_size_guard = spec.mode == JobMode::Compress && spec.preset != Preset::Lossless;
    if enforce_size_guard && spec.input_size > 0 && output_size >= spec.input_size {
        // Compression gained nothing → remove the file and tell the user.
        cleanup_output_files(&output, &temp_output);
        return Some(JobUpdate {
            status: Some(JobStatus::Done),
            progress: Some(Some(100.0)),
            warning: Some(Some(WARNING_OUTPUT_REMOVED.into())),
            eta_secs: Some(None),
            fps: Some(None),
            kbps: Some(None),
            output_size: Some(None),
            error: Some(None),
            metrics: Some(Some(metrics)),
            ..JobUpdate::new(id)
        });
    }

    // --- Publish atomically ---------------------------------------------------
    if let Err(err) = std::fs::rename(&temp_output, &output) {
        cleanup_output_files(&output, &temp_output);
        return Some(error_update(id, &format!("output_rename_failed: {err}")));
    }

    // On Android, enqueue native auto-save directly from Rust so completed
    // files are saved to MediaStore/SAF even when MainActivity/WebView is dead.
    #[allow(unused_mut)]
    let mut initial_save_status: Option<String> = None;
    #[cfg(target_os = "android")]
    if settings.auto_save {
        if let Some(cache_dir) = state.app_cache_dir.lock().unwrap().clone() {
            let final_name = output
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| format!("ds-{}.{}", crate::proc::sanitize_stem(&stem), ext));
            crate::android_sync::enqueue_auto_save(
                &cache_dir,
                id,
                generation,
                &output,
                &final_name,
                settings.output_dir.as_deref(),
            );
            initial_save_status = Some("saving".to_string());
        }
    }
    if let Err(err) = crate::commands::allow_asset_file(app, &output) {
        scope_warning = Some(err);
    }
    if scope_warning.is_some() {
        warning = Some(match warning {
            Some(existing) => format!("{existing}\n{WARNING_ASSET_SCOPE}"),
            None => WARNING_ASSET_SCOPE.to_string(),
        });
    }

    let update = JobUpdate {
        status: Some(JobStatus::Done),
        progress: Some(Some(100.0)),
        eta_secs: Some(None),
        fps: Some(None),
        kbps: Some(None),
        output_size: Some(Some(output_size)),
        warning: Some(warning),
        error: Some(None),
        save_status: initial_save_status.map(Some),
        metrics: Some(Some(metrics)),
        ..JobUpdate::new(id)
    };
    Some(update)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;

    use crate::jobs::Preset;
    use crate::settings::Settings;
    use crate::state::{JobControl, JobSpec};
    use tauri::Manager;

    fn temp_base(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dropshrink-runner-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn spec(id: &str) -> JobSpec {
        JobSpec {
            id: id.to_string(),
            input_path: "/tmp/input.mp4".into(),
            file_name: "input.mp4".into(),
            kind: JobKind::Video,
            mode: JobMode::Compress,
            preset: Preset::Telegram,
            target_format: None,
            input_size: 100,
        }
    }

    fn register(state: &AppState, id: &str) {
        state
            .jobs
            .lock()
            .unwrap()
            .insert(id.to_string(), JobControl::new(spec(id)));
    }

    // --- Reservation ----------------------------------------------------------

    #[test]
    fn reserve_output_path_is_unique_under_repetition() {
        let dir = temp_base("reserve");
        let mut finals = Vec::new();
        let mut temps = Vec::new();
        for _ in 0..4 {
            let (final_path, temp_path) = reserve_output_path(&dir, "clip", "mp4").unwrap();
            assert!(final_path.is_file(), "reservation must exist on disk");
            assert!(temp_path.is_file());
            finals.push(final_path);
            temps.push(temp_path);
        }
        let names: Vec<String> = finals
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(names[0], "ds-clip.mp4");
        assert_eq!(names[1], "ds-clip-1.mp4");
        assert_eq!(names[2], "ds-clip-2.mp4");
        assert_eq!(names[3], "ds-clip-3.mp4");
        // Temp files are unique and keep the real extension for the muxer.
        let temp_names: Vec<String> = temps
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        for name in &temp_names {
            assert!(
                name.ends_with(".mp4"),
                "temp must keep the muxer extension: {name}"
            );
            assert!(
                name.contains(".part-"),
                "temp must be marked as partial: {name}"
            );
        }
        let unique: std::collections::HashSet<&String> = temp_names.iter().collect();
        assert_eq!(unique.len(), temp_names.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reserve_never_takes_a_pre_existing_file() {
        let dir = temp_base("reserve-existing");
        let existing = dir.join("ds-clip.mp4");
        std::fs::write(&existing, b"user file").unwrap();

        let (final_path, temp_path) = reserve_output_path(&dir, "clip", "mp4").unwrap();
        assert_eq!(
            final_path.file_name().unwrap().to_string_lossy(),
            "ds-clip-1.mp4",
            "the counter must skip the pre-existing file"
        );
        assert_eq!(
            std::fs::read(&existing).unwrap(),
            b"user file",
            "pre-existing user file must stay untouched"
        );

        // Cleanup must only ever touch this job's own files.
        cleanup_output_files(&final_path, &temp_path);
        assert!(!final_path.exists());
        assert!(!temp_path.exists());
        assert!(existing.is_file(), "user file survives cleanup");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reservation_survives_concurrent_claiming() {
        // Simulates the original race: N threads claim a name for the same
        // stem at the same time; every claim must produce a distinct path.
        let dir = temp_base("reserve-parallel");
        let dir_shared = Arc::new(dir.clone());
        let results: Vec<(PathBuf, PathBuf)> = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for _ in 0..8 {
                let dir = Arc::clone(&dir_shared);
                handles
                    .push(scope.spawn(move || reserve_output_path(&dir, "race", "webp").unwrap()));
            }
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut names: Vec<String> = results
            .iter()
            .map(|(f, _)| f.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        let total = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), total, "no two jobs may share an output path");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Fake-ffmpeg integration (Unix only: the fake is a shell script) ------

    #[cfg(unix)]
    fn write_fake_ffmpeg(dir: &Path, script: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("fake-ffmpeg.sh");
        std::fs::write(&path, script).unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&path, permissions).unwrap();
        path.to_string_lossy().to_string()
    }

    type UpdateCollector = Arc<Mutex<Vec<JobUpdate>>>;

    type UpdateSink = Arc<dyn Fn(JobUpdate) + Send + Sync>;

    fn collector() -> (UpdateCollector, UpdateSink) {
        let updates: UpdateCollector = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&updates);
        let on_update: UpdateSink =
            Arc::new(move |update: JobUpdate| sink.lock().unwrap().push(update));
        (updates, on_update)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_encode_reports_success_and_progress_with_fake_ffmpeg() {
        let dir = temp_base("encode-ok");
        let state = AppState::new(Settings::default());
        register(&state, "job-ok");

        let output = dir.join("out.mp4");
        // The last argument is the output path; emit progress on stdout and
        // write a small file, like a real ffmpeg would.
        let ffmpeg = write_fake_ffmpeg(
            &dir,
            "#!/bin/bash\nfor arg in \"$@\"; do out=\"$arg\"; done\nprintf 'out_time_us=5000000\\nfps=30\\nprogress=end\\n'\nprintf 'FAKEOUTPUT' > \"$out\"\nexit 0\n",
        );

        let (updates, on_update) = collector();
        let args = vec![output.to_string_lossy().to_string()];
        let outcome = run_encode(&state, "job-ok", &ffmpeg, &args, Some(10.0), on_update).await;

        assert!(outcome.success(), "fake ffmpeg must exit 0");
        assert!(output.is_file(), "fake ffmpeg must produce the output");
        let received = updates.lock().unwrap();
        assert!(
            received.iter().any(|u| u.progress.is_some()),
            "progress ticks must reach the collector"
        );
        assert!(
            received.iter().all(|u| u.id == "job-ok"),
            "updates must carry the job id"
        );
        drop(received);
        assert!(
            state.jobs.lock().unwrap()["job-ok"].kill.is_none(),
            "kill switch must be released after the encode"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancel_kills_the_running_child_and_releases_it() {
        let dir = temp_base("encode-cancel");
        let state = Arc::new(AppState::new(Settings::default()));
        register(&state, "job-cancel");

        let output = dir.join("out.mp4");
        // `exec` replaces the shell with sleep, so start_kill() takes down the
        // whole child (no orphaned grandchildren holding the pipes open).
        let ffmpeg = write_fake_ffmpeg(&dir, "#!/bin/bash\nexec sleep 30\n");

        let cancel_flag = Arc::clone(&state.jobs.lock().unwrap()["job-cancel"].cancel);
        let (_updates, on_update) = collector();
        let args = vec![output.to_string_lossy().to_string()];

        let encode = tokio::spawn({
            let state = Arc::clone(&state);
            let ffmpeg = ffmpeg.clone();
            let args = args.clone();
            async move { run_encode(&state, "job-cancel", &ffmpeg, &args, None, on_update).await }
        });

        // Wait until the kill switch is registered, then cancel exactly like
        // cancel_job does: flip the flag and signal the switch.
        let kill = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let kill = state.jobs.lock().unwrap()["job-cancel"].kill.clone();
                if let Some(kill) = kill {
                    return kill;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("kill switch must be registered while the fake ffmpeg runs");
        cancel_flag.store(true, Ordering::SeqCst);
        kill.notify_one();

        let outcome = tokio::time::timeout(Duration::from_secs(5), encode)
            .await
            .expect("encode must finish promptly after the kill")
            .expect("task must not panic");
        assert!(!outcome.success(), "a killed encode is not a success");
        assert!(!output.exists(), "the killed fake must not produce output");
        assert!(
            state.jobs.lock().unwrap()["job-cancel"].kill.is_none(),
            "kill switch must be cleared after the kill"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn cancel_kills_the_running_child_and_releases_it_windows() {
        // Windows twin of the kill test: powershell runs `Start-Sleep` as an
        // in-process cmdlet, so killing the powershell child takes down the
        // whole fake encode without orphaned grandchildren holding pipes open.
        let dir = temp_base("encode-cancel-win");
        let state = Arc::new(AppState::new(Settings::default()));
        register(&state, "job-cancel-win");

        let output = dir.join("out.mp4");
        let ffmpeg = "powershell".to_string();
        let args = vec![
            "-NoProfile".to_string(),
            "-Command".to_string(),
            "Start-Sleep -Seconds 30".to_string(),
        ];

        let cancel_flag = Arc::clone(&state.jobs.lock().unwrap()["job-cancel-win"].cancel);
        let (_updates, on_update) = collector();

        let encode = tokio::spawn({
            let state = Arc::clone(&state);
            async move { run_encode(&state, "job-cancel-win", &ffmpeg, &args, None, on_update).await }
        });

        let kill = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let kill = state.jobs.lock().unwrap()["job-cancel-win"].kill.clone();
                if let Some(kill) = kill {
                    return kill;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("kill switch must be registered while powershell runs");
        cancel_flag.store(true, Ordering::SeqCst);
        kill.notify_one();

        let outcome = tokio::time::timeout(Duration::from_secs(15), encode)
            .await
            .expect("encode must finish promptly after the kill")
            .expect("task must not panic");
        assert!(!outcome.success(), "a killed encode is not a success");
        assert!(!output.exists(), "the killed fake must not produce output");
        assert!(
            state.jobs.lock().unwrap()["job-cancel-win"].kill.is_none(),
            "kill switch must be cleared after the kill"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Worker lifecycle integration (mock Tauri app) ------------------------
    //
    // These tests drive the real `spawn_job → run_attempt → settle_worker`
    // pipeline against a mock Tauri app (tauri::test) — no windowing system
    // needed. Process-dependent scenarios use a fake ffmpeg/ffprobe (shell
    // scripts on Unix).

    type MockApp = tauri::App<tauri::test::MockRuntime>;

    #[cfg(unix)]
    fn fake_status(
        ffmpeg_path: Option<String>,
        ffprobe_path: Option<String>,
    ) -> crate::detect::FfmpegStatus {
        crate::detect::FfmpegStatus {
            ffmpeg_path,
            ffprobe_path,
            version: Some("fake".into()),
            source: "sidecar".into(),
            has_x265: true,
            has_vp9: false,
            has_vp8: false,
            has_av1: false,
            has_mpeg4: true,
            has_mp3: true,
            has_opus: true,
            has_vorbis: false,
            has_flac: true,
            has_wmav2: true,
            has_ac3: true,
            has_avif: false,
            av1_encoder: None,
            hw_accel: Default::default(),
        }
    }

    fn mock_app(
        max: u32,
        ffmpeg: Option<crate::detect::FfmpegStatus>,
        output_dir: Option<PathBuf>,
    ) -> MockApp {
        let app = tauri::test::mock_app();
        let settings = Settings {
            max_concurrent: max,
            output_dir: output_dir.map(|d| d.to_string_lossy().to_string()),
            ..Default::default()
        };
        let state = AppState::new(settings);
        if let Some(status) = ffmpeg {
            *state.ffmpeg.write().unwrap() = Some(status);
        }
        app.manage(state);
        app
    }

    #[cfg(unix)]
    fn register_input(state: &AppState, id: &str, input: &Path) {
        let mut job_spec = spec(id);
        job_spec.input_path = input.to_string_lossy().to_string();
        job_spec.file_name = input.file_name().unwrap().to_string_lossy().to_string();
        job_spec.input_size = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
        state
            .jobs
            .lock()
            .unwrap()
            .insert(id.to_string(), JobControl::new(job_spec));
    }

    /// Blocking, real-clock settle wait. Deliberately avoids tokio timers:
    /// the suite mixes `start_paused` runtimes with normal ones and the
    /// worker runs on the Tauri runtime, so a plain OS-clock poll is the
    /// only wait that is immune to runtime clock interactions.
    fn wait_for_settle(app: &MockApp, id: &str, secs: u64) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(secs);
        while std::time::Instant::now() < deadline {
            let settled = {
                let state = app.state::<AppState>();
                let found = state
                    .jobs
                    .lock()
                    .unwrap()
                    .get(id)
                    .is_some_and(|control| control.is_fully_finished());
                found
            };
            if settled {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// Blocking, real-clock wait for the job's kill switch to appear (i.e. a
    /// probe/encode process actually started). Same rationale as
    /// `wait_for_settle`: immune to runtime clock interactions.
    #[cfg(unix)]
    fn wait_for_kill(app: &MockApp, id: &str, secs: u64) -> Option<Arc<Notify>> {
        let deadline = std::time::Instant::now() + Duration::from_secs(secs);
        while std::time::Instant::now() < deadline {
            let kill = {
                let state = app.state::<AppState>();
                let found = state.jobs.lock().unwrap()[id].kill.clone();
                found
            };
            if let Some(kill) = kill {
                return Some(kill);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    #[cfg(unix)]
    fn write_fake_ffprobe(dir: &Path) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("fake-ffprobe.sh");
        std::fs::write(
            &path,
            "#!/bin/bash\nprintf '%s' '{\"format\":{\"duration\":\"10.0\"},\"streams\":[{\"codec_type\":\"video\",\"codec_name\":\"h264\",\"width\":640,\"height\":360,\"avg_frame_rate\":\"30/1\"}]}'\n",
        )
        .unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&path, permissions).unwrap();
        path.to_string_lossy().to_string()
    }

    /// A cancel recorded before the worker even starts (the two-phase
    /// enqueue/start window) must not be lost.
    #[tokio::test]
    async fn cancel_before_start_is_not_lost() {
        let app = mock_app(1, None, None);
        let id = "j-cancel-early";
        register(&app.state::<AppState>(), id);

        crate::commands::cancel_core(&app.state::<AppState>(), id)
            .expect("cancel before start must register");
        spawn_job(app.handle().clone(), &app.state::<AppState>(), id);

        assert!(
            wait_for_settle(&app, id, 5),
            "the worker must acknowledge the pre-start cancel"
        );
        let state = app.state::<AppState>();
        let control = &state.jobs.lock().unwrap()[id];
        assert!(matches!(control.status, JobStatus::Canceled));
        assert!(control.worker_done);
    }

    /// Retry is impossible until the attempt really settled, and a successful
    /// retry opens a fresh generation; stale workers cannot interfere.
    #[tokio::test]
    async fn retry_opens_only_after_settle_and_runs_a_fresh_generation() {
        let app = mock_app(1, None, None);
        let id = "j-retry";
        register(&app.state::<AppState>(), id);
        spawn_job(app.handle().clone(), &app.state::<AppState>(), id);
        assert!(wait_for_settle(&app, id, 5));

        {
            let state = app.state::<AppState>();
            let registry = state.jobs.lock().unwrap();
            let control = &registry[id];
            assert!(matches!(control.status, JobStatus::Error));
            assert!(control.worker_done);
            assert_eq!(control.generation, 0);
        }

        // A stale worker event (old generation) is inert — status and emit.
        let mut stale = JobUpdate::new(id);
        stale.progress = Some(Some(50.0));
        {
            let state = app.state::<AppState>();
            assert!(state.apply_update(id, 0, stale).is_none());
        }
        assert!(!apply_emit(
            app.handle(),
            id,
            0,
            JobUpdate {
                status: Some(JobStatus::Processing),
                ..JobUpdate::new(id)
            }
        ));

        // The settled attempt is retryable and opens generation 1.
        let job = crate::commands::retry_core(&app.state::<AppState>(), id)
            .expect("retry of a settled attempt succeeds")
            .expect("job exists");
        assert_eq!(job.generation, 1);
        spawn_job(app.handle().clone(), &app.state::<AppState>(), id);
        assert!(wait_for_settle(&app, id, 5));

        let state = app.state::<AppState>();
        let control = &state.jobs.lock().unwrap()[id];
        assert_eq!(control.generation, 1);
        assert!(matches!(control.status, JobStatus::Error));
        assert!(control.worker_done);
    }

    /// §4: a fast-finished job must never lose its final state — the worker
    /// starts only after the (frontend-visible) registration and the terminal
    /// state lands in the registry and on disk.
    #[cfg(unix)]
    #[tokio::test]
    async fn fast_job_publishes_its_final_state_after_start() {
        let dir = temp_base("fast-job");
        let ffmpeg = write_fake_ffmpeg(
            &dir,
            "#!/bin/bash\nfor arg in \"$@\"; do out=\"$arg\"; done\nprintf 'OUT' > \"$out\"\nexit 0\n",
        );
        let ffprobe = write_fake_ffprobe(&dir);
        let out_dir = dir.join("out");
        let input = dir.join("clip.mp4");
        std::fs::write(&input, b"input bytes").unwrap();

        let app = mock_app(
            2,
            Some(fake_status(Some(ffmpeg), Some(ffprobe))),
            Some(out_dir.clone()),
        );
        let id = "j-fast";
        // Two-phase start, mirroring the frontend: register → start.
        register_input(&app.state::<AppState>(), id, &input);
        spawn_job(app.handle().clone(), &app.state::<AppState>(), id);

        assert!(
            wait_for_settle(&app, id, 10),
            "the fast job must finish and settle"
        );
        let state = app.state::<AppState>();
        let control = &state.jobs.lock().unwrap()[id];
        assert!(
            matches!(control.status, JobStatus::Done),
            "the final state must not be lost"
        );
        assert!(control.worker_done);
        assert_eq!(control.generation, 0);

        // Exactly the published output remains — no temp file, no reservation.
        let files: Vec<String> = std::fs::read_dir(&out_dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(
            files.len(),
            1,
            "only the published output remains: {files:?}"
        );
        assert!(
            files[0].starts_with("ds-clip") && files[0].ends_with(".mp4"),
            "got {files:?}"
        );
        assert!(!files[0].contains(".part-"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Cancelling while the encode runs kills the process, waits for its exit,
    /// cleans up every output artifact and only then reports the final
    /// `Canceled` with the worker settled.
    #[cfg(unix)]
    #[tokio::test]
    async fn cancel_during_encode_kills_cleans_up_and_settles() {
        let dir = temp_base("cancel-encode-full");
        let ffmpeg = write_fake_ffmpeg(&dir, "#!/bin/bash\nexec sleep 30\n");
        let ffprobe = write_fake_ffprobe(&dir);
        let out_dir = dir.join("out");
        let input = dir.join("clip.mp4");
        std::fs::write(&input, b"input bytes").unwrap();

        let app = mock_app(
            2,
            Some(fake_status(Some(ffmpeg), Some(ffprobe))),
            Some(out_dir.clone()),
        );
        let id = "j-cancel-enc";
        register_input(&app.state::<AppState>(), id, &input);
        spawn_job(app.handle().clone(), &app.state::<AppState>(), id);

        // Wait until the encode is actually running (kill switch registered).
        let encode_kill =
            wait_for_kill(&app, id, 10).expect("encode must start and register its kill switch");

        // Cancel exactly like the command does: request + notify.
        let (cancel_kill, _generation, cancel_status) =
            crate::commands::cancel_core(&app.state::<AppState>(), id)
                .expect("a processing job must be cancelable");
        assert!(matches!(cancel_status, JobStatus::Canceling));
        assert!(cancel_kill.is_some());
        cancel_kill.expect("checked above").notify_one();
        drop(encode_kill);

        assert!(
            wait_for_settle(&app, id, 10),
            "the canceled attempt must settle after the process died"
        );
        {
            let state = app.state::<AppState>();
            let control = &state.jobs.lock().unwrap()[id];
            assert!(matches!(control.status, JobStatus::Canceled));
            assert!(control.worker_done);
            assert!(control.kill.is_none(), "kill switch must be released");
        }
        let leftovers: Vec<String> = std::fs::read_dir(&out_dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        assert!(
            leftovers.is_empty(),
            "cleanup must remove every output artifact: {leftovers:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cancel during probing stops ffprobe exactly like a running encode.
    #[cfg(unix)]
    #[tokio::test]
    async fn probe_cancel_stops_ffprobe_and_reports_canceled() {
        let dir = temp_base("probe-cancel");
        let state = Arc::new(AppState::new(Settings::default()));
        register(&state, "job-probe");
        let ffprobe =
            write_fake_ffmpeg_named(&dir, "fake-ffprobe.sh", "#!/bin/bash\nexec sleep 30\n");
        let input = dir.join("clip.mp4");
        std::fs::write(&input, b"bytes").unwrap();

        let probe_task = tokio::spawn({
            let state = Arc::clone(&state);
            let ffprobe = ffprobe.clone();
            let input = input.clone();
            async move {
                probe::probe_cancellable(&state, "job-probe", &ffprobe, Path::new(&input)).await
            }
        });

        let kill = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let found = state.jobs.lock().unwrap()["job-probe"].kill.clone();
                if let Some(kill) = found {
                    return kill;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("probe must register its kill switch");
        state.jobs.lock().unwrap()["job-probe"]
            .cancel
            .store(true, Ordering::SeqCst);
        kill.notify_one();

        let result = tokio::time::timeout(Duration::from_secs(5), probe_task)
            .await
            .expect("probe must end promptly after the kill")
            .expect("task must not panic");
        assert_eq!(
            result.unwrap_err(),
            PROBE_CANCELED,
            "a canceled probe reports cancellation"
        );
        assert!(
            state.jobs.lock().unwrap()["job-probe"].kill.is_none(),
            "probe kill switch must be released"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Real `enqueue_core → start_jobs_with_app → spawn_job → settle_worker`
    /// integration test: verifies `start_jobs` actually spawns the worker (and
    /// does not block `spawn_job` by pre-setting `started = true`).
    #[tokio::test]
    async fn enqueue_then_start_jobs_actually_spawns_worker_and_settles() {
        let dir = temp_base("start-jobs-e2e");
        let input = dir.join("clip.mp4");
        std::fs::write(&input, b"video bytes").unwrap();

        let app = mock_app(2, None, None);
        let created = crate::commands::enqueue_core(
            &app.state::<AppState>(),
            &[input.to_string_lossy().to_string()],
            Preset::Telegram,
        )
        .expect("enqueue_core must register the valid file");
        let id = created[0].id.clone();

        crate::commands::start_jobs_with_app(
            app.handle(),
            &app.state::<AppState>(),
            std::slice::from_ref(&id),
        )
        .expect("start_jobs_with_app must succeed");
        // Duplicate start call must be a safe no-op.
        crate::commands::start_jobs_with_app(
            app.handle(),
            &app.state::<AppState>(),
            std::slice::from_ref(&id),
        )
        .expect("duplicate start_jobs_with_app must be idempotent");

        assert!(
            wait_for_settle(&app, &id, 5),
            "worker spawned via start_jobs_with_app must run and settle"
        );
        let state = app.state::<AppState>();
        let control = &state.jobs.lock().unwrap()[&id];
        assert!(control.started);
        assert!(control.worker_done);
        assert!(matches!(control.status, JobStatus::Error));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Full Unix end-to-end test driving `enqueue_core → start_jobs_with_app`
    /// through fake ffprobe + ffmpeg all the way to `JobStatus::Done`.
    #[cfg(unix)]
    #[tokio::test]
    async fn enqueue_then_start_jobs_encodes_to_done_with_fake_ffmpeg() {
        let dir = temp_base("start-jobs-encode-e2e");
        let ffmpeg = write_fake_ffmpeg(
            &dir,
            "#!/bin/bash\nfor arg in \"$@\"; do out=\"$arg\"; done\nprintf 'OUT' > \"$out\"\nexit 0\n",
        );
        let ffprobe = write_fake_ffprobe(&dir);
        let out_dir = dir.join("out");
        let input = dir.join("clip.mp4");
        std::fs::write(&input, b"input bytes that are longer than OUT").unwrap();

        let app = mock_app(
            2,
            Some(fake_status(Some(ffmpeg), Some(ffprobe))),
            Some(out_dir.clone()),
        );
        let created = crate::commands::enqueue_core(
            &app.state::<AppState>(),
            &[input.to_string_lossy().to_string()],
            Preset::Web,
        )
        .expect("enqueue_core must succeed");
        let id = created[0].id.clone();

        crate::commands::start_jobs_with_app(
            app.handle(),
            &app.state::<AppState>(),
            std::slice::from_ref(&id),
        )
        .expect("start_jobs_with_app must start worker");

        assert!(
            wait_for_settle(&app, &id, 10),
            "job started through start_jobs_with_app must finish encoding"
        );
        let state = app.state::<AppState>();
        let control = &state.jobs.lock().unwrap()[&id];
        assert!(matches!(control.status, JobStatus::Done));
        assert!(control.worker_done);
        assert!(out_dir.join("ds-clip.mp4").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn write_fake_ffmpeg_named(dir: &Path, name: &str, script: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, script).unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&path, permissions).unwrap();
        path.to_string_lossy().to_string()
    }
}
