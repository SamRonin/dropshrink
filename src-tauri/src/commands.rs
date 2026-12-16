use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

use crate::detect::{self, FfmpegStatus};
use crate::jobs::{Job, JobKind, JobStatus, JobUpdate, Preset};
use crate::probe;
use crate::runner;
use crate::settings::{self, Settings};
use crate::state::{AppState, JobControl, JobSpec, MAX_CONCURRENT_SLOTS};

const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "mov", "webm", "m4v", "avi", "wmv", "flv", "ts", "mpg", "mpeg", "3gp",
];
const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff", "gif", "avif",
];

pub(crate) fn extension_kind(path: &str) -> Option<JobKind> {
    let ext = Path::new(path)
        .extension()?
        .to_string_lossy()
        .to_lowercase();
    if VIDEO_EXTS.contains(&ext.as_str()) {
        Some(JobKind::Video)
    } else if IMAGE_EXTS.contains(&ext.as_str()) {
        Some(JobKind::Image)
    } else {
        None
    }
}

fn job_from_spec(spec: &JobSpec) -> Job {
    Job {
        id: spec.id.clone(),
        input_path: spec.input_path.clone(),
        output_path: None,
        file_name: spec.file_name.clone(),
        kind: spec.kind,
        preset: spec.preset,
        input_size: spec.input_size,
        status: JobStatus::Queued,
        progress: None,
        eta_secs: None,
        fps: None,
        kbps: None,
        output_size: None,
        error: None,
        warning: None,
    }
}

#[tauri::command]
pub async fn detect_ffmpeg(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FfmpegStatus, String> {
    {
        let cached = state.ffmpeg.read().unwrap();
        if let Some(status) = cached.as_ref() {
            return Ok(status.clone());
        }
    }
    let custom = state.settings.lock().unwrap().custom_ffmpeg_dir.clone();
    let status = detect::detect(&app, custom.as_deref()).await;
    *state.ffmpeg.write().unwrap() = Some(status.clone());
    Ok(status)
}

/// Re-run detection from scratch — used after the user changes the custom
/// FFmpeg folder so the cached status is invalidated.
#[tauri::command]
pub async fn redetect_ffmpeg(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FfmpegStatus, String> {
    let custom = state.settings.lock().unwrap().custom_ffmpeg_dir.clone();
    let status = detect::detect(&app, custom.as_deref()).await;
    *state.ffmpeg.write().unwrap() = Some(status.clone());
    Ok(status)
}

/// Enqueue a batch of files. The batch is all-or-nothing:
///
/// 1. **Validation** — every path is checked (supported extension, the file
///    really exists and is readable) *before* any shared state is touched.
///    The first invalid input aborts with an error that names the file; no
///    job is registered and no worker is started.
/// 2. **Registration** — only when all inputs are valid are the jobs inserted
///    into the registry, in a single locked step (no partially registered
///    batch can leak on error).
/// 3. **Execution** — only after registration are the worker tasks spawned,
///    so no worker can ever run a job the frontend has not received yet.
///
/// Duplicate paths intentionally enqueue as separate jobs — each gets its own
/// id and its own uniquely reserved output path.
#[tauri::command]
pub async fn enqueue_files(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    preset: Preset,
) -> Result<Vec<Job>, String> {
    // Make sure FFmpeg is detected at least once before any job runs.
    if state.ffmpeg.read().unwrap().is_none() {
        let custom = state.settings.lock().unwrap().custom_ffmpeg_dir.clone();
        let status = detect::detect(&app, custom.as_deref()).await;
        *state.ffmpeg.write().unwrap() = Some(status);
    }

    // Phase 1: validate everything up front (all-or-nothing).
    let mut specs: Vec<JobSpec> = Vec::with_capacity(paths.len());
    for path in &paths {
        let Some(kind) = extension_kind(path) else {
            return Err(format!("unsupported_file: {path}"));
        };
        let Ok(metadata) = std::fs::metadata(Path::new(path)) else {
            return Err(format!("file_not_found: {path}"));
        };
        if !metadata.is_file() {
            return Err(format!("file_not_found: {path}"));
        }
        let file_name = Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        specs.push(JobSpec {
            id: Uuid::new_v4().to_string(),
            input_path: path.clone(),
            file_name,
            kind,
            preset,
            input_size: metadata.len(),
        });
    }

    // Phase 2: register the whole batch in one locked step.
    let created: Vec<Job> = {
        let mut jobs = state.jobs.lock().unwrap();
        specs
            .iter()
            .map(|spec| {
                jobs.insert(spec.id.clone(), JobControl::new(spec.clone()));
                job_from_spec(spec)
            })
            .collect()
    };

    // Phase 3: every job is now visible to the frontend → start the workers.
    {
        let state_ref = state.inner();
        for job in &created {
            runner::spawn_job(app.clone(), state_ref, &job.id);
        }
    }
    Ok(created)
}

#[tauri::command]
pub async fn cancel_job(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let kill = {
        let mut jobs = state.jobs.lock().unwrap();
        let Some(control) = jobs.get_mut(&id) else {
            // Unknown (already removed) job: nothing to cancel, stay idempotent.
            return Ok(());
        };
        if control.is_finished() {
            // done/error/canceled: nothing left to cancel.
            return Ok(());
        }
        control.cancel.store(true, Ordering::SeqCst);
        // The status flips now so the registry cannot hand a canceled job to
        // retry/remove in the window before the worker acknowledges it.
        control.status = JobStatus::Canceled;
        control.kill.clone()
    };

    match kill {
        Some(kill) => {
            // Running: signal the encode's kill switch — the waiter owns the
            // ffmpeg child and stops it immediately, then reports "canceled".
            kill.notify_one();
        }
        None => {
            // Still queued or probing: reflect the new state immediately for a
            // snappy UI. The worker re-checks the flag at every stage and will
            // never start an encode for a canceled job.
            runner::emit(
                &app,
                JobUpdate {
                    status: Some(JobStatus::Canceled),
                    error: Some(Some("error.canceled".into())),
                    ..JobUpdate::new(&id)
                },
            );
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn retry_job(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Job>, String> {
    let job = {
        let mut jobs = state.jobs.lock().unwrap();
        let Some(control) = jobs.get_mut(&id) else {
            return Ok(None);
        };
        if control.is_active() {
            // Retry is only meaningful for finished attempts. Refusing active
            // jobs also protects the cancel-flag reset below: no worker can be
            // alive that might observe the reset and run twice.
            return Err("error.job_active".into());
        }
        // The previous attempt is fully stopped → it is now safe to reset the
        // cancel flag and bump the generation, retiring any stale worker that
        // was still parked (e.g. waiting for a slot) from the canceled run.
        control.cancel.store(false, Ordering::SeqCst);
        control.generation += 1;
        control.status = JobStatus::Queued;
        Some(job_from_spec(&control.spec))
    };

    if job.is_some() {
        runner::emit(
            &app,
            JobUpdate {
                status: Some(JobStatus::Queued),
                progress: Some(None),
                eta_secs: Some(None),
                fps: Some(None),
                kbps: Some(None),
                output_size: Some(None),
                warning: Some(None),
                error: Some(None),
                ..JobUpdate::new(&id)
            },
        );
        runner::spawn_job(app.clone(), state.inner(), &id);
    }
    Ok(job)
}

/// Remove one finished (done/error/canceled) job from the backend registry so
/// its memory is actually freed — the frontend-only removal used to leave the
/// Rust-side entry behind forever. Active jobs are refused. Output files are
/// never touched.
#[tauri::command]
pub fn remove_job(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .remove_finished_job(&id)
        .map(|_| ())
        .map_err(|()| "error.job_active".to_string())
}

/// Remove every finished (done/error/canceled) job from the backend registry.
/// Returns the number of removed entries.
#[tauri::command]
pub fn clear_finished_jobs(state: State<'_, AppState>) -> Result<usize, String> {
    Ok(state.clear_finished_jobs())
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(state.settings.lock().unwrap().clone())
}

#[tauri::command]
pub async fn update_settings(state: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    let settings = settings.sanitized();
    {
        let mut current = state.settings.lock().unwrap();
        *current = settings.clone();
        let mut slot = state.slot.lock().unwrap();
        slot.max = settings.max_concurrent.clamp(1, MAX_CONCURRENT_SLOTS);
    }
    // Wake as many waiters as there is free capacity — notify_one() would only
    // wake a single waiter, leaving a raised limit unused.
    state.slots_capacity_changed();

    if let Some(path) = &state.settings_path {
        settings::save(path, &settings);
    }
    Ok(())
}

#[tauri::command]
pub async fn reveal_path(app: AppHandle, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;

    let target = Path::new(&path);
    if !target.exists() {
        return Err(format!("path_not_found: {path}"));
    }
    let result = if target.is_file() {
        app.opener().reveal_item_in_dir(target)
    } else {
        app.opener()
            .open_path(target.to_string_lossy().to_string(), None::<String>)
    };
    result.map_err(|e| e.to_string())
}

/// Returns (and clears) files that were handed to the app by the OS
/// ("Open with", drag onto the icon, or a file argument) before the UI was
/// ready to receive them.
#[tauri::command]
pub fn take_pending_open(state: State<'_, AppState>) -> Vec<String> {
    std::mem::take(&mut *state.pending_open.lock().unwrap())
}

/// Frames + metadata for the preview & diff modal (videos only).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoPreview {
    pub input_first: String,
    pub input_middle: String,
    pub output_first: Option<String>,
    pub output_middle: Option<String>,
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

fn fnv1a_hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

async fn extract_frame(ffmpeg: &str, input: &str, at_secs: f64, out: &Path) -> Result<(), String> {
    let output = tokio::process::Command::new(ffmpeg)
        .args(["-hide_banner", "-v", "error", "-nostdin", "-y"])
        .arg("-ss")
        .arg(format!("{at_secs:.3}"))
        .args(["-i", input, "-frames:v", "1", "-q:v", "3"])
        .arg(out)
        .output()
        .await
        .map_err(|e| format!("frame_spawn_failed: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr.lines().last().unwrap_or("unknown error").trim();
        return Err(format!("frame_failed: {last}"));
    }
    Ok(())
}

/// Extract the first and middle frames of a video (and of its compressed
/// output when available) so the UI can diff them side by side.
#[tauri::command]
pub async fn video_preview(
    app: AppHandle,
    state: State<'_, AppState>,
    input: String,
    output: Option<String>,
) -> Result<VideoPreview, String> {
    let status = state.ffmpeg.read().unwrap().clone();
    let Some(status) = status.filter(|s| s.ffmpeg_path.is_some() && s.ffprobe_path.is_some())
    else {
        return Err("error.ffmpeg_missing".into());
    };
    let ffmpeg = status.ffmpeg_path.clone().unwrap_or_default();
    let ffprobe = status.ffprobe_path.clone().unwrap_or_default();

    let media = probe::probe(&ffprobe, Path::new(&input))
        .await
        .map_err(|e| format!("probe_failed: {e}"))?;
    let duration = media.duration_secs.unwrap_or(0.0).max(0.0);

    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("cache_dir_failed: {e}"))?
        .join("previews");
    std::fs::create_dir_all(&cache_dir).map_err(|e| format!("cache_dir_failed: {e}"))?;

    // Deterministic names: re-opening the same file overwrites its previews.
    let key = fnv1a_hash(&input).to_string();
    let input_first = cache_dir.join(format!("{key}-in-first.jpg"));
    let input_middle = cache_dir.join(format!("{key}-in-mid.jpg"));

    extract_frame(&ffmpeg, &input, 0.0, &input_first).await?;
    let middle_at = if duration > 0.1 { duration / 2.0 } else { 0.0 };
    extract_frame(&ffmpeg, &input, middle_at, &input_middle).await?;

    // Same frames from the compressed output, when it exists on disk.
    let output_path = output.map(PathBuf::from).filter(|p| p.is_file());
    let (output_first, output_middle) = match &output_path {
        Some(out) => {
            let out_first = cache_dir.join(format!("{key}-out-first.jpg"));
            let out_middle = cache_dir.join(format!("{key}-out-mid.jpg"));
            let out_str = out.to_string_lossy().to_string();
            match extract_frame(&ffmpeg, &out_str, 0.0, &out_first).await {
                Ok(()) => {
                    let mid = extract_frame(&ffmpeg, &out_str, middle_at, &out_middle).await;
                    let first = Some(out_first.to_string_lossy().to_string());
                    let middle = mid.ok().map(|_| out_middle.to_string_lossy().to_string());
                    (first, middle)
                }
                Err(_) => (None, None),
            }
        }
        None => (None, None),
    };

    Ok(VideoPreview {
        input_first: input_first.to_string_lossy().to_string(),
        input_middle: input_middle.to_string_lossy().to_string(),
        output_first,
        output_middle,
        duration_secs: media.duration_secs,
        width: media.width,
        height: media.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_kind_maps_video_extensions() {
        assert!(matches!(extension_kind("/a/b.MP4"), Some(JobKind::Video)));
        assert!(matches!(extension_kind("/a/b.mkv"), Some(JobKind::Video)));
        assert!(matches!(extension_kind("/a/b.Mov"), Some(JobKind::Video)));
        assert!(matches!(extension_kind("/a/b.3gp"), Some(JobKind::Video)));
    }

    #[test]
    fn extension_kind_maps_image_extensions() {
        assert!(matches!(extension_kind("/a/b.jpg"), Some(JobKind::Image)));
        assert!(matches!(extension_kind("/a/b.JPEG"), Some(JobKind::Image)));
        assert!(matches!(extension_kind("/a/b.avif"), Some(JobKind::Image)));
        assert!(matches!(extension_kind("/a/b.gif"), Some(JobKind::Image)));
    }

    #[test]
    fn extension_kind_rejects_other_files() {
        assert!(extension_kind("/a/b.exe").is_none());
        assert!(extension_kind("/a/b.txt").is_none());
        assert!(extension_kind("/a/b").is_none());
        assert!(extension_kind("/a/b.").is_none());
    }
}
