use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::jobs::{JobKind, JobStatus, JobUpdate};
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

pub fn emit(app: &AppHandle, update: JobUpdate) {
    let _ = app.emit("job-update", update);
}

/// Schedule a job on the async runtime (the queue picks it up via slots).
/// The worker captures the job's current generation so a stale worker (one
/// that was still queued when the job got canceled and retried) exits instead
/// of running alongside its replacement.
pub fn spawn_job(app: AppHandle, state: &AppState, id: &str) {
    let Some(generation) = state.job_generation(id) else {
        return; // job vanished between registration and spawn
    };
    let id = id.to_string();
    tauri::async_runtime::spawn(async move {
        run_job(app, id, generation).await;
    });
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
fn reserve_output_path(dir: &Path, stem: &str, ext: &str) -> io::Result<(PathBuf, PathBuf)> {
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
    let mut child = match tokio::process::Command::new(ffmpeg_path)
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

    // --- stderr collector (last lines become the error message) --------------
    let stderr_handle = tokio::spawn(async move {
        let mut tail: Vec<String> = Vec::new();
        if let Some(stderr) = stderr {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tail.len() >= 12 {
                    tail.remove(0);
                }
                tail.push(line);
            }
        }
        tail
    });

    // Wait for a natural exit, or stop the process as soon as cancel_job
    // signals the kill switch. select! drops the losing future before running
    // the handler, so the child is safely reborrowed in the kill branch.
    let status = tokio::select! {
        status = child.wait() => status,
        _ = kill_switch.notified() => {
            let _ = child.start_kill();
            child.wait().await
        }
    };
    let exit_code = status.ok().and_then(|s| s.code());

    // Release the kill switch in the registry.
    {
        let mut jobs = state.jobs.lock().unwrap();
        if let Some(control) = jobs.get_mut(id) {
            control.kill = None;
        }
    }

    let _ = progress_handle.await;
    let stderr_tail = stderr_handle.await.unwrap_or_default();

    EncodeOutcome {
        exit_code,
        stderr_tail,
    }
}

async fn run_job(app: AppHandle, id: String, generation: u64) {
    // Clone before borrowing state so the handle can move into sub-tasks.
    let task_app = app.clone();
    let state = app.state::<AppState>();

    // Snapshot the job spec + cancel flag without holding the lock across awaits.
    let (spec, cancel) = {
        let jobs = state.jobs.lock().unwrap();
        match jobs.get(&id) {
            Some(control) => (control.spec.clone(), std::sync::Arc::clone(&control.cancel)),
            None => return, // job was removed before its worker started
        }
    };

    // NOTE: the cancel flag is intentionally NOT reset here. A cancel recorded
    // while the job was queued or waiting for a slot must survive the worker
    // actually starting; only retry_job resets the flag, and only once the
    // previous attempt is fully stopped.
    if cancel.load(Ordering::SeqCst) {
        // cancel_job already set the status and notified the frontend.
        return;
    }

    state.acquire_slot().await;
    let _slot_guard = SlotGuard(&state);

    // A retry that superseded this worker (generation moved on) or a cancel
    // that arrived while waiting for a slot both stop the job right here.
    if !state.is_current_generation(&id, generation) || cancel.load(Ordering::SeqCst) {
        return;
    }

    // --- FFmpeg availability -------------------------------------------------
    let ffmpeg_status = {
        let guard = state.ffmpeg.read().unwrap();
        guard.clone()
    };
    let Some(ffmpeg_status) = ffmpeg_status.filter(|s| s.ffmpeg_path.is_some()) else {
        state.set_job_status(&id, JobStatus::Error);
        emit(
            &app,
            JobUpdate {
                status: Some(JobStatus::Error),
                error: Some(Some(ERROR_FFMPEG_MISSING.into())),
                ..JobUpdate::new(&id)
            },
        );
        return;
    };

    let settings = state.settings.lock().unwrap().clone();

    state.set_job_status(&id, JobStatus::Probing);
    // Reset any stale error/progress/warning from a previous attempt.
    emit(
        &app,
        JobUpdate {
            status: Some(JobStatus::Probing),
            progress: Some(Some(0.0)),
            error: Some(None),
            warning: Some(None),
            output_size: Some(None),
            ..JobUpdate::new(&id)
        },
    );

    // GIF output is decided before probing: GIFs keep their format.
    let is_gif = presets::is_gif(&spec.input_path);

    // --- Probe (videos, and GIFs for their frame rate) -----------------------
    let mut media = None;
    if spec.kind == JobKind::Video {
        let Some(ffprobe) = ffmpeg_status.ffprobe_path.clone() else {
            state.set_job_status(&id, JobStatus::Error);
            emit(
                &app,
                JobUpdate {
                    status: Some(JobStatus::Error),
                    error: Some(Some(ERROR_FFMPEG_MISSING.into())),
                    ..JobUpdate::new(&id)
                },
            );
            return;
        };
        match probe::probe(&ffprobe, Path::new(&spec.input_path)).await {
            Ok(info) => media = Some(info),
            Err(err) => {
                let message = if err.contains("unsupported") {
                    ERROR_UNSUPPORTED.to_string()
                } else {
                    format!("{ERROR_ENCODE_FAILED}: {err}")
                };
                state.set_job_status(&id, JobStatus::Error);
                emit(
                    &app,
                    JobUpdate {
                        status: Some(JobStatus::Error),
                        error: Some(Some(message)),
                        ..JobUpdate::new(&id)
                    },
                );
                return;
            }
        }
    }

    // A GIF probe is best effort: without it the frame-rate cap is skipped,
    // and the encode itself still reports any real problem.
    if is_gif {
        if let Some(ffprobe) = ffmpeg_status.ffprobe_path.clone() {
            if let Ok(info) = probe::probe(&ffprobe, Path::new(&spec.input_path)).await {
                media = Some(info);
            }
        }
    }

    // A cancel recorded while probing stops the job here — before any encoder
    // process is spawned. (cancel_job already reported the cancellation.)
    if !state.is_current_generation(&id, generation) || cancel.load(Ordering::SeqCst) {
        return;
    }

    // --- Compute the output path --------------------------------------------
    // GIFs stay GIFs (animation kept); everything else follows the preset.
    let ext = if is_gif {
        "gif"
    } else {
        presets::output_ext(
            spec.preset,
            spec.kind,
            settings.web_codec,
            ffmpeg_status.has_vp9,
        )
    };
    let stem = spec
        .file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem.to_string())
        .unwrap_or_else(|| spec.file_name.clone());
    let dir: PathBuf = match settings.output_dir.as_ref() {
        Some(custom) => PathBuf::from(custom),
        None => Path::new(&spec.input_path)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    let (output, temp_output) = match reserve_output_path(&dir, &stem, ext) {
        Ok(paths) => paths,
        Err(err) => {
            state.set_job_status(&id, JobStatus::Error);
            emit(
                &app,
                JobUpdate {
                    status: Some(JobStatus::Error),
                    error: Some(Some(format!("output_reserve_failed: {err}"))),
                    ..JobUpdate::new(&id)
                },
            );
            return;
        }
    };
    let output_str = output.to_string_lossy().to_string();

    state.set_job_status(&id, JobStatus::Processing);
    emit(
        &app,
        JobUpdate {
            status: Some(JobStatus::Processing),
            output_path: Some(output_str.clone()),
            ..JobUpdate::new(&id)
        },
    );

    // --- Encode loop: HW first (when enabled), one CPU retry on HW failure ---
    let mut settings_eff = settings.clone();
    let mut warning: Option<String> = None;
    let total_secs = media.as_ref().and_then(|m| m.duration_secs);
    let ffmpeg_path = ffmpeg_status.ffmpeg_path.clone().unwrap_or_default();

    let on_update: Arc<dyn Fn(JobUpdate) + Send + Sync> = {
        let emit_app = task_app.clone();
        Arc::new(move |update: JobUpdate| emit(&emit_app, update))
    };

    let outcome = loop {
        // A cancel that arrives between attempts must not spawn another encode.
        if cancel.load(Ordering::SeqCst) || !state.is_current_generation(&id, generation) {
            break EncodeOutcome {
                exit_code: None,
                stderr_tail: Vec::new(),
            };
        }
        let plan = if spec.kind == JobKind::Video {
            presets::plan_video(
                spec.preset,
                &settings_eff,
                &ffmpeg_status,
                &spec.input_path,
                &temp_output.to_string_lossy(),
                media.as_ref().expect("video jobs are always probed"),
            )
        } else {
            let args = if is_gif {
                presets::build_gif_args(
                    spec.preset,
                    &spec.input_path,
                    &temp_output.to_string_lossy(),
                    settings_eff.strip_metadata,
                    media.as_ref().and_then(|m| m.fps),
                )
            } else {
                presets::build_image_args(
                    spec.preset,
                    &spec.input_path,
                    &temp_output.to_string_lossy(),
                    settings_eff.strip_metadata,
                )
            };
            presets::EncodePlan {
                args,
                hw_encoder: None,
            }
        };

        let outcome = run_encode(
            &state,
            &id,
            &ffmpeg_path,
            &plan.args,
            total_secs,
            Arc::clone(&on_update),
        )
        .await;

        // Killed via cancel_job → report "canceled" regardless of exit code.
        if cancel.load(Ordering::SeqCst) {
            break outcome;
        }
        if outcome.success() {
            break outcome;
        }

        // Hardware encoder failed → fall back to the CPU path exactly once.
        if plan.hw_encoder.is_some() && settings_eff.hw_accel {
            settings_eff.hw_accel = false;
            warning = Some(WARNING_HW_FALLBACK.to_string());
            emit(
                &task_app,
                JobUpdate {
                    status: Some(JobStatus::Processing),
                    progress: Some(Some(0.0)),
                    error: Some(None),
                    warning: Some(warning.clone()),
                    ..JobUpdate::new(&id)
                },
            );
            continue;
        }

        break outcome;
    };

    drop(_slot_guard);

    // --- Final status ---------------------------------------------------------
    if !state.is_current_generation(&id, generation) {
        // Superseded by a retry: the replacement worker owns this job now.
        // Nothing is emitted — the retry already announced the fresh attempt.
        cleanup_output_files(&output, &temp_output);
        return;
    }

    if cancel.load(Ordering::SeqCst) {
        cleanup_output_files(&output, &temp_output);
        emit(
            &app,
            JobUpdate {
                status: Some(JobStatus::Canceled),
                error: Some(Some(ERROR_CANCELED.into())),
                warning: Some(warning),
                eta_secs: Some(None),
                fps: Some(None),
                kbps: Some(None),
                ..JobUpdate::new(&id)
            },
        );
        return;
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
        state.set_job_status(&id, JobStatus::Error);
        emit(
            &app,
            JobUpdate {
                status: Some(JobStatus::Error),
                error: Some(Some(message)),
                warning: Some(warning),
                eta_secs: Some(None),
                fps: Some(None),
                kbps: Some(None),
                ..JobUpdate::new(&id)
            },
        );
        return;
    }

    // --- Size guard: never keep an output that got *bigger* ------------------
    // Checked on the temp file, before the result is published at all.
    let Some(output_size) = std::fs::metadata(&temp_output).ok().map(|m| m.len()) else {
        // ffmpeg exited 0 but produced no file — never report success.
        cleanup_output_files(&output, &temp_output);
        state.set_job_status(&id, JobStatus::Error);
        emit(
            &app,
            JobUpdate {
                status: Some(JobStatus::Error),
                error: Some(Some(format!("{ERROR_ENCODE_FAILED} (no output file)"))),
                ..JobUpdate::new(&id)
            },
        );
        return;
    };

    if spec.input_size > 0 && output_size >= spec.input_size {
        // Compression gained nothing → remove the file and tell the user.
        cleanup_output_files(&output, &temp_output);
        state.set_job_status(&id, JobStatus::Done);
        emit(
            &app,
            JobUpdate {
                status: Some(JobStatus::Done),
                progress: Some(Some(100.0)),
                warning: Some(Some(WARNING_OUTPUT_REMOVED.into())),
                eta_secs: Some(None),
                fps: Some(None),
                kbps: Some(None),
                output_size: Some(None),
                error: Some(None),
                ..JobUpdate::new(&id)
            },
        );
        return;
    }

    // --- Publish atomically ---------------------------------------------------
    // The rename only ever replaces the empty reservation this job owns, so
    // no pre-existing user file can be overwritten.
    if let Err(err) = std::fs::rename(&temp_output, &output) {
        cleanup_output_files(&output, &temp_output);
        state.set_job_status(&id, JobStatus::Error);
        emit(
            &app,
            JobUpdate {
                status: Some(JobStatus::Error),
                error: Some(Some(format!("output_rename_failed: {err}"))),
                ..JobUpdate::new(&id)
            },
        );
        return;
    }

    state.set_job_status(&id, JobStatus::Done);
    emit(
        &app,
        JobUpdate {
            status: Some(JobStatus::Done),
            progress: Some(Some(100.0)),
            eta_secs: Some(None),
            fps: Some(None),
            kbps: Some(None),
            output_size: Some(Some(output_size)),
            warning: Some(warning),
            error: Some(None),
            ..JobUpdate::new(&id)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;

    use crate::jobs::Preset;
    use crate::settings::Settings;
    use crate::state::{JobControl, JobSpec};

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
            preset: Preset::Telegram,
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

    #[cfg(unix)]
    type UpdateCollector = Arc<Mutex<Vec<JobUpdate>>>;

    #[cfg(unix)]
    type UpdateSink = Arc<dyn Fn(JobUpdate) + Send + Sync>;

    #[cfg(unix)]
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
}
