use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{AppHandle, Manager, Runtime, State};
use tokio::sync::Notify;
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

fn job_from_spec(spec: &JobSpec, generation: u64) -> Job {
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
        generation,
    }
}

/// Grant the WebView's asset protocol access to exactly this file. The static
/// scope is limited to the app cache (`$APPCACHE/**` — preview frames); every
/// user file (input/output) is allowed individually, so the rest of the file
/// system — including the whole home directory — stays out of reach.
pub(crate) fn allow_asset_file<R: Runtime>(app: &AppHandle<R>, path: &Path) -> Result<(), String> {
    app.asset_protocol_scope().allow_file(path).map_err(|err| {
        let msg = format!("asset_scope_failed: {} ({err})", path.display());
        eprintln!("dropshrink: {msg}");
        msg
    })
}

/// Grant asset-protocol access to a batch of files atomically:
/// 1. Pre-flight canonicalization on every path before mutating the scope, so
///    invalid/missing paths abort before any permission is granted.
/// 2. If `allow_file` still fails mid-batch, revoke every permission that was
///    newly added by this call while preserving permissions that were already
///    active for pre-existing jobs.
pub(crate) fn allow_asset_batch<R: Runtime>(
    app: &AppHandle<R>,
    paths: &[String],
) -> Result<(), String> {
    for raw in paths {
        std::fs::canonicalize(Path::new(raw)).map_err(|err| {
            let msg = format!("asset_scope_failed: {raw} ({err})");
            eprintln!("dropshrink: {msg}");
            msg
        })?;
    }
    let scope = app.asset_protocol_scope();
    let mut newly_allowed: Vec<PathBuf> = Vec::with_capacity(paths.len());
    for raw in paths {
        let path = Path::new(raw);
        let already_allowed = scope.is_allowed(path);
        if let Err(err) = allow_asset_file(app, path) {
            for granted in &newly_allowed {
                let _ = scope.forbid_file(granted);
            }
            return Err(err);
        }
        if !already_allowed && !newly_allowed.iter().any(|p| p == path) {
            newly_allowed.push(path.to_path_buf());
        }
    }
    Ok(())
}

/// Verify a file still exists and can be opened for reading before granting
/// asset-protocol access for Preview & Compare. This separates missing or
/// unreadable files (`file_not_found`, `file_permission_denied`,
/// `file_not_readable`) from genuine asset-protocol rejections
/// (`asset_scope_failed`).
pub(crate) fn check_and_allow_preview_file<R: Runtime>(
    app: &AppHandle<R>,
    path: &str,
) -> Result<(), String> {
    let target = Path::new(path);
    let metadata = std::fs::metadata(target).map_err(|_| format!("file_not_found: {path}"))?;
    if !metadata.is_file() {
        return Err(format!("file_not_found: {path}"));
    }
    std::fs::File::open(target).map_err(|err| match err.kind() {
        io::ErrorKind::PermissionDenied => format!("file_permission_denied: {path}"),
        _ => format!("file_not_readable: {path}"),
    })?;
    allow_asset_file(app, target)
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

/// Validate one input file completely before any shared state is touched:
/// supported extension → really a file → actually openable for reading. The
/// open check surfaces permission errors with a dedicated message without
/// reading (or even stat-walking) the file contents.
pub(crate) fn validate_input(path: &str) -> Result<JobKind, String> {
    let Some(kind) = extension_kind(path) else {
        return Err(format!("unsupported_file: {path}"));
    };
    let metadata =
        std::fs::metadata(Path::new(path)).map_err(|_| format!("file_not_found: {path}"))?;
    if !metadata.is_file() {
        return Err(format!("file_not_found: {path}"));
    }
    // Existence is not readability: a successful open proves the app can read
    // the file (permissions, locks, broken symlinks) — enough for validation
    // without reading large files.
    std::fs::File::open(path).map_err(|err| match err.kind() {
        io::ErrorKind::PermissionDenied => format!("file_permission_denied: {path}"),
        _ => format!("file_not_readable: {path}"),
    })?;
    Ok(kind)
}

/// Percent-decode a URL segment (e.g. `video%3A1000012345` → `video:1000012345`
/// or `primary%3ADCIM%2FCamera%2FVID_01.mp4` → `primary:DCIM/Camera/VID_01.mp4`)
/// so filenames and extensions embedded inside Android `content://` document IDs
/// can be extracted cleanly.
#[cfg(any(target_os = "android", test))]
pub(crate) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(any(target_os = "android", test))]
fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Sniff a supported media extension from the leading magic bytes of a file.
/// Android `content://` URIs from Gallery / MediaDocumentsProvider / Downloads
/// (e.g. `content://com.android.providers.media.documents/document/video%3A42`
/// or `content://media/external/images/media/9876`) carry no file extension in
/// the URI string itself, so inspecting the file header ensures valid photos
/// and videos are never rejected as `unsupported_file`.
#[cfg(any(target_os = "android", test))]
pub(crate) fn sniff_media_extension(header: &[u8]) -> Option<&'static str> {
    // JPEG: FF D8 FF
    if header.len() >= 3 && header.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("jpg");
    }
    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if header.len() >= 8 && header.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    // GIF: GIF87a / GIF89a
    if header.len() >= 6 && (header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a")) {
        return Some("gif");
    }
    // RIFF containers: WEBP or AVI
    if header.len() >= 12 && header.starts_with(b"RIFF") {
        if &header[8..12] == b"WEBP" {
            return Some("webp");
        }
        if &header[8..12] == b"AVI " {
            return Some("avi");
        }
    }
    // TIFF: II*\0 (little-endian) or MM\0* (big-endian)
    if header.len() >= 4 && (header.starts_with(b"II*\0") || header.starts_with(b"MM\0*")) {
        return Some("tiff");
    }
    // BMP: "BM" with plausible header (>= 26 bytes and reserved fields == 0)
    if header.len() >= 14 && header.starts_with(b"BM") && header[6..10] == [0, 0, 0, 0] {
        return Some("bmp");
    }
    // ISO Base Media File Format (`ftyp` box at offset 4): MP4, MOV, 3GP, AVIF, M4V
    if header.len() >= 12 && &header[4..8] == b"ftyp" {
        let brand = &header[8..12];
        if brand == b"avif" || brand == b"avis" {
            return Some("avif");
        }
        if brand == b"qt  " {
            return Some("mov");
        }
        if brand.starts_with(b"3gp") || brand.starts_with(b"3g2") {
            return Some("3gp");
        }
        if brand == b"M4V " || brand == b"M4VH" || brand == b"M4VP" {
            return Some("m4v");
        }
        return Some("mp4");
    }
    // Matroska / WebM EBML header: 1A 45 DF A3
    if header.len() >= 4 && header.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        let window = &header[..header.len().min(64)];
        if window.windows(4).any(|w| w == b"webm") {
            return Some("webm");
        }
        return Some("mkv");
    }
    // FLV: "FLV\x01"
    if header.len() >= 4 && header.starts_with(b"FLV\x01") {
        return Some("flv");
    }
    // ASF / WMV GUID: 30 26 B2 75 8E 66 CF 11 A6 D9 00 AA 00 62 CE 6C
    if header.len() >= 16
        && header.starts_with(&[
            0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62,
            0xCE, 0x6C,
        ])
    {
        return Some("wmv");
    }
    // MPEG Program Stream pack header: 00 00 01 BA
    if header.len() >= 4 && header.starts_with(&[0x00, 0x00, 0x01, 0xBA]) {
        return Some("mpg");
    }
    // MPEG-TS sync byte (0x47 repeated at 188-byte packet stride)
    if header.len() >= 189 && header[0] == 0x47 && header[188] == 0x47 {
        return Some("ts");
    }
    None
}

/// Derive a clean human-facing display filename (with a guaranteed supported
/// extension when `sniffed_ext` is known) from a raw `content://` URI.
#[cfg(any(target_os = "android", test))]
pub(crate) fn derive_content_display_name(raw_uri: &str, sniffed_ext: Option<&str>) -> String {
    let without_query = raw_uri.split(['?', '#']).next().unwrap_or(raw_uri);
    let decoded = percent_decode(without_query);
    let leaf = decoded
        .rsplit(['/', ':'])
        .find(|seg| !seg.is_empty())
        .unwrap_or("media");
    let sanitized: String = leaf
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches(['.', ' ', '_'])
        .to_string();
    let base = if sanitized.is_empty() {
        "media".to_string()
    } else {
        sanitized
    };
    if extension_kind(&base).is_some() {
        return base;
    }
    match sniffed_ext {
        Some(ext) => {
            // If the leaf is purely numeric (e.g. `content://.../images/media/9876`),
            // prefix with `image-` or `video-` so the queue card looks natural.
            if base.chars().all(|c| c.is_ascii_digit()) {
                let prefix = if IMAGE_EXTS.contains(&ext) {
                    "image"
                } else {
                    "video"
                };
                format!("{prefix}-{base}.{ext}")
            } else {
                format!("{base}.{ext}")
            }
        }
        None => base,
    }
}

/// Enqueue a batch of `(disk_path, optional_display_name)` pairs.
/// The batch is all-or-nothing:
///
/// 1. **Validation** — every path is checked (`validate_input`) *before* any
///    shared state is touched. The first invalid input aborts with an error
///    that names the file; no job is registered.
/// 2. **Registration** — only when all inputs are valid are the jobs inserted
///    into the registry, in a single locked step (no partially registered
///    batch can leak on error).
/// 3. **Start** — deliberately *not* here. Workers are started by the
///    separate `start_jobs` command after the frontend has added the returned
///    jobs to its store, so a fast-finished job can never emit its final
///    event before the UI knows the job (the old enqueue-to-spawn race).
///
/// Duplicate paths intentionally enqueue as separate jobs — each gets its own
/// id and its own uniquely reserved output path.
pub(crate) fn enqueue_named_core(
    state: &AppState,
    entries: &[(String, Option<String>)],
    preset: Preset,
) -> Result<Vec<Job>, String> {
    // Phase 1: validate everything up front (all-or-nothing).
    let mut specs: Vec<JobSpec> = Vec::with_capacity(entries.len());
    for (path, custom_name) in entries {
        let kind = validate_input(path)?;
        let file_name = custom_name.clone().unwrap_or_else(|| {
            Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.clone())
        });
        specs.push(JobSpec {
            id: Uuid::new_v4().to_string(),
            input_path: path.clone(),
            file_name,
            kind,
            preset,
            input_size: std::fs::metadata(Path::new(path))
                .map(|m| m.len())
                .unwrap_or(0),
        });
    }

    // Phase 2: register the whole batch in one locked step (no workers yet).
    let created: Vec<Job> = {
        let mut jobs = state.jobs.lock().unwrap();
        specs
            .iter()
            .map(|spec| {
                jobs.insert(spec.id.clone(), JobControl::new(spec.clone()));
                job_from_spec(spec, 0)
            })
            .collect()
    };
    Ok(created)
}

#[cfg(test)]
pub(crate) fn enqueue_core(
    state: &AppState,
    paths: &[String],
    preset: Preset,
) -> Result<Vec<Job>, String> {
    let entries: Vec<(String, Option<String>)> = paths.iter().map(|p| (p.clone(), None)).collect();
    enqueue_named_core(state, &entries, preset)
}

#[cfg(target_os = "android")]
fn resolve_android_input(app: &AppHandle, raw: &str) -> Result<(String, Option<String>), String> {
    use std::io::Read;
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    if !raw.starts_with("content://") {
        return Ok((raw.to_string(), None));
    }
    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("cache_dir_failed: {e}"))?
        .join("imports");
    std::fs::create_dir_all(&cache_dir).map_err(|e| format!("cache_dir_failed: {e}"))?;

    let fp: FilePath = raw
        .parse()
        .map_err(|e| format!("file_not_readable: {raw} ({e})"))?;
    let mut read_opts = OpenOptions::new();
    read_opts.read(true);
    let mut reader = app
        .fs()
        .open(fp, read_opts)
        .map_err(|e| format!("file_not_readable: {raw} ({e})"))?;

    let tmp_dest = cache_dir.join(format!("import-{}.tmp", Uuid::new_v4().simple()));
    {
        let mut writer = std::fs::File::create(&tmp_dest)
            .map_err(|e| format!("file_not_readable: {raw} ({e})"))?;
        std::io::copy(&mut reader, &mut writer).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_dest);
            format!("file_not_readable: {raw} ({e})")
        })?;
    }

    let mut header = [0u8; 256];
    let sniffed_ext = std::fs::File::open(&tmp_dest)
        .ok()
        .and_then(|mut f| f.read(&mut header).ok().map(|n| &header[..n]))
        .and_then(sniff_media_extension);

    let display_name = derive_content_display_name(raw, sniffed_ext);
    let ascii_safe: String = display_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let final_dest = cache_dir.join(format!("{}-{ascii_safe}", Uuid::new_v4().simple()));
    std::fs::rename(&tmp_dest, &final_dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_dest);
        format!("file_not_readable: {raw} ({e})")
    })?;

    Ok((final_dest.to_string_lossy().to_string(), Some(display_name)))
}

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

    #[cfg(target_os = "android")]
    let entries: Vec<(String, Option<String>)> = {
        let mut resolved = Vec::with_capacity(paths.len());
        for p in &paths {
            match resolve_android_input(&app, p) {
                Ok(pair) => resolved.push(pair),
                Err(err) => {
                    for (imported, _) in &resolved {
                        if imported != p {
                            let _ = std::fs::remove_file(imported);
                        }
                    }
                    return Err(err);
                }
            }
        }
        resolved
    };

    #[cfg(not(target_os = "android"))]
    let entries: Vec<(String, Option<String>)> = paths.into_iter().map(|p| (p, None)).collect();

    let resolved_paths: Vec<String> = entries.iter().map(|(p, _)| p.clone()).collect();
    let created = match enqueue_named_core(state.inner(), &entries, preset) {
        Ok(jobs) => jobs,
        Err(err) => {
            #[cfg(target_os = "android")]
            for (imported, custom) in &entries {
                if custom.is_some() {
                    let _ = std::fs::remove_file(imported);
                }
            }
            return Err(err);
        }
    };

    // The preview/diff UI reads these files through the asset protocol —
    // allow exactly these inputs atomically. If granting scope fails for any
    // file in the batch, both newly granted permissions and the registered
    // jobs are rolled back together.
    if let Err(err) = allow_asset_batch(&app, &resolved_paths) {
        let mut jobs = state.jobs.lock().unwrap();
        for job in &created {
            jobs.remove(&job.id);
        }
        #[cfg(target_os = "android")]
        for (imported, custom) in &entries {
            if custom.is_some() {
                let _ = std::fs::remove_file(imported);
            }
        }
        return Err(err);
    }
    Ok(created)
}

/// Start the workers of previously enqueued jobs. Called by the frontend right
/// after it registered the jobs returned by `enqueue_files`, so every job
/// update can only arrive after the UI knows the job.
///
/// All-or-nothing: if any id is unknown, nothing is started and the other
/// unstarted jobs of the batch are removed again — a failed start never leaves
/// dangling jobs that could never run.
pub(crate) fn start_jobs_core(state: &AppState, ids: &[String]) -> Result<Vec<String>, String> {
    let mut jobs = state.jobs.lock().unwrap();
    for id in ids {
        if !jobs.contains_key(id) {
            let unstarted: Vec<String> = ids
                .iter()
                .filter(|id| jobs.get(*id).is_some_and(|c| !c.started))
                .cloned()
                .collect();
            for id in &unstarted {
                jobs.remove(id);
            }
            return Err(format!("start_job_missing: {id}"));
        }
    }
    let mut to_start = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(control) = jobs.get(id) {
            // Already started for this generation (e.g. a duplicated request)
            // → skip instead of spawning a second worker.
            // Note: `spawn_job` claims `control.started = true` under the lock
            // when it actually spawns the worker.
            if control.started || to_start.contains(id) {
                continue;
            }
            to_start.push(id.clone());
        }
    }
    Ok(to_start)
}

pub(crate) fn start_jobs_with_app<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    ids: &[String],
) -> Result<(), String> {
    let to_start = start_jobs_core(state, ids)?;
    for id in &to_start {
        // `spawn_job` claims `started` under the lock, so this stays
        // idempotent even if a duplicate request or retry raced in between.
        runner::spawn_job(app.clone(), state, id);
    }
    Ok(())
}

#[tauri::command]
pub fn start_jobs(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    start_jobs_with_app(&app, state.inner(), &ids)
}

/// Core of `cancel_job` — pure registry logic, shared with tests. Returns the
/// kill switch (when a probe/encode process is currently running), the
/// generation, and the status the job moved into (`Canceled` immediately when
/// no worker had started yet; `Canceling` when a worker owns final settlement),
/// or `None` for unknown / already finished jobs.
pub(crate) fn cancel_core(
    state: &AppState,
    id: &str,
) -> Option<(Option<Arc<Notify>>, u64, JobStatus)> {
    let mut jobs = state.jobs.lock().unwrap();
    let control = jobs.get_mut(id)?;
    if control.status.is_terminal() {
        // done/error/canceled: nothing left to cancel.
        return None;
    }
    control.cancel.store(true, Ordering::SeqCst);
    // If no worker was ever spawned for this attempt, claim `started` so any
    // late `start_jobs` / `spawn_job` for this generation is a no-op, and
    // settle immediately as `Canceled` so it can never get stuck in `Canceling`.
    if !control.started {
        control.started = true;
        control.status = JobStatus::Canceled;
        control.worker_done = true;
        return Some((None, control.generation, JobStatus::Canceled));
    }
    // Switch to the display-only `Canceling` state. The attempt is NOT
    // finished yet: a probe/encode may still be running and cleanup pending.
    // The worker writes the final `Canceled` — only after the process really
    // stopped and its output files were removed.
    control.status = JobStatus::Canceling;
    // Wake a worker parked while waiting for a free slot: it re-checks the
    // flag and exits promptly instead of waiting for a slot it will never use.
    control.cancel_notify.notify_one();
    Some((
        control.kill.clone(),
        control.generation,
        JobStatus::Canceling,
    ))
}

#[tauri::command]
pub async fn cancel_job(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let Some((kill, generation, next_status)) = cancel_core(state.inner(), &id) else {
        return Ok(());
    };

    let update = if next_status == JobStatus::Canceled {
        let mut u = runner::canceled_update(&id);
        u.generation = Some(generation);
        u
    } else {
        JobUpdate {
            status: Some(JobStatus::Canceling),
            generation: Some(generation),
            ..JobUpdate::new(&id)
        }
    };
    runner::emit(&app, update);
    if let Some(kill) = kill {
        // Running: signal the probe/encode kill switch — the waiter owns the
        // child process, stops it immediately, waits for its exit, cleans up
        // and then reports the final "canceled".
        kill.notify_one();
    }
    // No kill switch → the attempt has no process yet (queued, or parked for
    // a slot). The worker aborts at its next checkpoint (it is woken on the
    // cancel notification too, so a parked waiter exits promptly) and reports
    // the final "canceled" itself.
    Ok(())
}

/// Core of `retry_job` — pure registry logic, shared with tests.
pub(crate) fn retry_core(state: &AppState, id: &str) -> Result<Option<Job>, String> {
    let mut jobs = state.jobs.lock().unwrap();
    let Some(control) = jobs.get_mut(id) else {
        return Ok(None);
    };
    if control.status == JobStatus::Canceling
        || (control.status.is_terminal() && !control.worker_done)
    {
        // The previous attempt is still stopping: the process is being killed,
        // cleanup is pending or the worker has not exited yet. Retrying now
        // could run two attempts of one job in parallel — refuse with a
        // controlled, retryable error until the worker has really settled.
        return Err("error.job_stopping".into());
    }
    if !control.status.is_terminal() {
        // Retry is only meaningful for finished attempts.
        return Err("error.job_active".into());
    }
    // The previous attempt is fully stopped → it is now safe to reset the
    // cancel flag and bump the generation, retiring any stale worker from the
    // canceled run.
    control.cancel.store(false, Ordering::SeqCst);
    control.generation += 1;
    control.status = JobStatus::Queued;
    control.worker_done = false;
    control.started = false;
    let generation = control.generation;
    Ok(Some(job_from_spec(&control.spec, generation)))
}

#[tauri::command]
pub async fn retry_job(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Job>, String> {
    let Some(job) = retry_core(state.inner(), &id)? else {
        return Ok(None);
    };

    runner::emit(
        &app,
        JobUpdate {
            status: Some(JobStatus::Queued),
            generation: Some(job.generation),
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
    Ok(Some(job))
}

/// Remove one fully finished (terminal status + worker exited) job from the
/// backend registry so its memory is actually freed — the frontend-only
/// removal used to leave the Rust-side entry behind forever. Anything whose
/// attempt is still running, stopping or cleaning up is refused. Output files
/// are never touched.
#[tauri::command]
pub fn remove_job(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .remove_finished_job(&id)
        .map(|_| ())
        .map_err(|()| "error.job_stopping".to_string())
}

/// Remove every fully finished job from the backend registry. Returns the
/// number of removed entries.
#[tauri::command]
pub fn clear_finished_jobs(state: State<'_, AppState>) -> Result<usize, String> {
    Ok(state.clear_finished_jobs())
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(state.settings.lock().unwrap().clone())
}

pub(crate) fn update_settings_core(state: &AppState, settings: Settings) -> Result<(), String> {
    // Hold `settings_update_lock` across BOTH disk persistence and in-memory
    // mutation so concurrent calls are strictly serialized and cannot leave
    // `settings.json` and `state.settings` with different values.
    let _update_guard = state
        .settings_update_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let settings = settings.sanitized();
    if let Some(path) = &state.settings_path {
        settings::save(path, &settings)?;
    }
    {
        let mut current = state.settings.lock().unwrap();
        *current = settings.clone();
        let mut slot = state.slot.lock().unwrap();
        slot.max = settings.max_concurrent.clamp(1, MAX_CONCURRENT_SLOTS);
    }
    // Wake as many waiters as there is free capacity — notify_one() would only
    // wake a single waiter, leaving a raised limit unused.
    state.slots_capacity_changed();
    Ok(())
}

#[tauri::command]
pub async fn update_settings(state: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    update_settings_core(state.inner(), settings)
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

/// Copy a compressed output file to a user-chosen `content://` URI (or path)
/// returned by the native save dialog on Android.
#[tauri::command]
pub async fn save_output_to_uri(
    app: AppHandle,
    source_path: String,
    dest_uri: String,
) -> Result<(), String> {
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    let mut src = std::fs::File::open(&source_path)
        .map_err(|e| format!("file_not_readable: {source_path} ({e})"))?;
    let mut opts = OpenOptions::new();
    opts.write(true).truncate(true);
    let fp: FilePath = dest_uri
        .parse()
        .map_err(|e| format!("save_failed: {dest_uri} ({e})"))?;
    let mut dst = app
        .fs()
        .open(fp, opts)
        .map_err(|e| format!("save_failed: {dest_uri} ({e})"))?;
    std::io::copy(&mut src, &mut dst).map_err(|e| format!("save_failed: {dest_uri} ({e})"))?;
    Ok(())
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

/// Pre-flight check for image (and general) Preview & Compare so missing or
/// unreadable files are reported accurately instead of being misclassified as
/// asset-protocol errors in the WebView.
#[tauri::command]
pub async fn prepare_preview(
    app: AppHandle,
    input: String,
    output: Option<String>,
) -> Result<(), String> {
    check_and_allow_preview_file(&app, &input)?;
    if let Some(out) = output {
        check_and_allow_preview_file(&app, &out)?;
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
    check_and_allow_preview_file(&app, &input)?;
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
    allow_asset_file(&app, &input_first)?;
    allow_asset_file(&app, &input_middle)?;

    // Same frames from the compressed output, when it exists on disk.
    let output_path = output.map(PathBuf::from).filter(|p| p.is_file());
    let (output_first, output_middle) = match &output_path {
        Some(out) => {
            allow_asset_file(&app, out)?;
            let out_first = cache_dir.join(format!("{key}-out-first.jpg"));
            let out_middle = cache_dir.join(format!("{key}-out-mid.jpg"));
            let out_str = out.to_string_lossy().to_string();
            match extract_frame(&ffmpeg, &out_str, 0.0, &out_first).await {
                Ok(()) => {
                    allow_asset_file(&app, &out_first)?;
                    let mid = extract_frame(&ffmpeg, &out_str, middle_at, &out_middle).await;
                    let first = Some(out_first.to_string_lossy().to_string());
                    let middle = match mid {
                        Ok(()) => {
                            allow_asset_file(&app, &out_middle)?;
                            Some(out_middle.to_string_lossy().to_string())
                        }
                        Err(_) => None,
                    };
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

    // --- Input validation -----------------------------------------------------

    #[test]
    fn validate_input_rejects_unsupported_extension() {
        let dir = tempfile_dir("validate-ext");
        let path = dir.join("movie.txt");
        std::fs::write(&path, b"nope").unwrap();
        let err = validate_input(path.to_str().unwrap()).unwrap_err();
        assert!(err.starts_with("unsupported_file: "), "got: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_input_rejects_missing_and_directory() {
        let dir = tempfile_dir("validate-missing");
        let missing = dir.join("gone.mp4");
        assert!(validate_input(missing.to_str().unwrap()).is_err());
        // A directory passes metadata() but must not pass is_file().
        assert!(validate_input(dir.to_str().unwrap()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_input_accepts_a_readable_media_file() {
        let dir = tempfile_dir("validate-ok");
        let path = dir.join("clip.mp4");
        std::fs::write(&path, b"fake video bytes").unwrap();
        assert!(matches!(
            validate_input(path.to_str().unwrap()),
            Ok(JobKind::Video)
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn validate_input_reports_permission_errors() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile_dir("validate-perm");
        let path = dir.join("locked.mp4");
        std::fs::write(&path, b"unreadable").unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o000);
        std::fs::set_permissions(&path, permissions).unwrap();
        let err = validate_input(path.to_str().unwrap()).unwrap_err();
        // Running as root would still open the file — accept both outcomes so
        // the test is correct in every environment.
        if err.starts_with("file_not_readable") || err.starts_with("file_permission_denied") {
            // one of the two readability errors — but never "not found"
        } else {
            panic!("expected a readability error, got: {err}");
        }
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o644);
        std::fs::set_permissions(&path, permissions).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Enqueue core: all-or-nothing -----------------------------------------

    use std::sync::Arc as StdArc;

    fn tempfile_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dropshrink-cmd-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn test_state() -> StdArc<AppState> {
        StdArc::new(AppState::new(Settings::default()))
    }

    #[test]
    fn enqueue_core_is_all_or_nothing() {
        let dir = tempfile_dir("enqueue-atomic");
        let good = dir.join("good.mp4");
        std::fs::write(&good, b"v").unwrap();
        let bad = dir.join("bad.exe");
        std::fs::write(&bad, b"x").unwrap();

        let state = test_state();
        let err = enqueue_core(
            &state,
            &[
                good.to_string_lossy().to_string(),
                bad.to_string_lossy().to_string(),
            ],
            Preset::Telegram,
        )
        .unwrap_err();
        assert!(err.starts_with("unsupported_file:"), "got: {err}");
        // Nothing was registered — the whole batch was rejected.
        assert_eq!(state.jobs.lock().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enqueue_core_registers_without_starting_workers() {
        let dir = tempfile_dir("enqueue-nospawn");
        let good = dir.join("a.mp4");
        std::fs::write(&good, b"v").unwrap();

        let state = test_state();
        let jobs = enqueue_core(&state, &[good.to_string_lossy().to_string()], Preset::Web)
            .expect("valid batch must enqueue");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].generation, 0);
        assert!(matches!(jobs[0].status, JobStatus::Queued));
        {
            let registry = state.jobs.lock().unwrap();
            let control = registry.get(&jobs[0].id).unwrap();
            assert!(!control.started, "enqueue must not start any worker");
            assert!(!control.worker_done);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- start_jobs: all-or-nothing start --------------------------------------

    #[test]
    fn start_jobs_refuses_unknown_ids_and_cleans_the_batch() {
        let dir = tempfile_dir("start-missing");
        let good = dir.join("a.mp4");
        std::fs::write(&good, b"v").unwrap();

        let state = test_state();
        let jobs =
            enqueue_core(&state, &[good.to_string_lossy().to_string()], Preset::Web).unwrap();
        let id = jobs[0].id.clone();

        let err = start_jobs_core(&state, &[id.clone(), "no-such-id".to_string()]).unwrap_err();
        assert!(err.contains("start_job_missing"), "got: {err}");
        // The unstarted job of the failed batch was removed again — no dangling
        // entry that could never run.
        assert_eq!(state.jobs.lock().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn start_jobs_marks_batch_started_exactly_once() {
        let dir = tempfile_dir("start-once");
        let good = dir.join("a.mp4");
        std::fs::write(&good, b"v").unwrap();

        let state = test_state();
        let jobs =
            enqueue_core(&state, &[good.to_string_lossy().to_string()], Preset::Web).unwrap();
        let id = jobs[0].id.clone();

        let to_start = start_jobs_core(&state, std::slice::from_ref(&id)).unwrap();
        assert_eq!(to_start, vec![id.clone()]);
        // `start_jobs_core` must leave `started == false` so `spawn_job` can claim it.
        assert!(!state.jobs.lock().unwrap().get(&id).unwrap().started);
        // Simulate `spawn_job` claiming `started = true`.
        state.jobs.lock().unwrap().get_mut(&id).unwrap().started = true;
        // A duplicated start request must not spawn a second worker.
        let again = start_jobs_core(&state, std::slice::from_ref(&id)).unwrap();
        assert!(again.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Cancel / retry core ----------------------------------------------------

    #[test]
    fn cancel_core_settles_unstarted_job_immediately_for_retry_and_remove() {
        let state = test_state();
        let dir = tempfile_dir("cancel-unstarted");
        let good = dir.join("a.mp4");
        std::fs::write(&good, b"v").unwrap();
        let jobs =
            enqueue_core(&state, &[good.to_string_lossy().to_string()], Preset::Web).unwrap();
        let id = jobs[0].id.clone();

        let (kill, generation, status) =
            cancel_core(&state, &id).expect("unstarted job must be cancelable");
        assert!(kill.is_none());
        assert_eq!(generation, 0);
        assert!(matches!(status, JobStatus::Canceled));
        {
            let registry = state.jobs.lock().unwrap();
            let control = registry.get(&id).unwrap();
            assert!(matches!(control.status, JobStatus::Canceled));
            assert!(control.started);
            assert!(control.worker_done);
            assert!(control.is_fully_finished());
        }
        // A late `start_jobs_core` for the same generation must not start it.
        let late = start_jobs_core(&state, std::slice::from_ref(&id)).unwrap();
        assert!(late.is_empty());
        // Retry and removal are both available immediately (never stuck in `Canceling`).
        let retried = retry_core(&state, &id)
            .expect("settled unstarted job must be retryable")
            .expect("job exists");
        assert_eq!(retried.generation, 1);
        cancel_core(&state, &id).expect("new unstarted generation must cancel cleanly");
        assert!(state.remove_finished_job(&id).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_core_requests_cancel_and_marks_canceling_when_started() {
        let state = test_state();
        let dir = tempfile_dir("cancel-core");
        let good = dir.join("a.mp4");
        std::fs::write(&good, b"v").unwrap();
        let jobs =
            enqueue_core(&state, &[good.to_string_lossy().to_string()], Preset::Web).unwrap();
        let id = jobs[0].id.clone();
        // Simulate a worker having been spawned (`started = true`).
        state.jobs.lock().unwrap().get_mut(&id).unwrap().started = true;

        let (kill, generation, status) =
            cancel_core(&state, &id).expect("started job must be cancelable");
        assert!(kill.is_none(), "no process is running while queued");
        assert_eq!(generation, 0);
        assert!(matches!(status, JobStatus::Canceling));
        {
            let registry = state.jobs.lock().unwrap();
            let control = registry.get(&id).unwrap();
            assert!(matches!(control.status, JobStatus::Canceling));
            assert!(control.cancel.load(Ordering::SeqCst));
            assert!(!control.is_fully_finished(), "canceling is not finished");
        }
        // Cancelling an already-canceling job stays idempotent.
        assert!(cancel_core(&state, &id).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_core_is_idempotent_for_finished_jobs() {
        let state = test_state();
        state.set_job_status("gone", JobStatus::Done);
        assert!(cancel_core(&state, "gone").is_none());
        assert!(cancel_core(&state, "never-registered").is_none());
    }

    #[test]
    fn retry_core_refuses_until_the_attempt_really_settled() {
        let state = test_state();
        let dir = tempfile_dir("retry-core");
        let good = dir.join("a.mp4");
        std::fs::write(&good, b"v").unwrap();
        let jobs =
            enqueue_core(&state, &[good.to_string_lossy().to_string()], Preset::Web).unwrap();
        let id = jobs[0].id.clone();
        // Simulate a started attempt whose worker has not settled yet.
        state.jobs.lock().unwrap().get_mut(&id).unwrap().started = true;

        // Still queued → not retryable.
        assert_eq!(retry_core(&state, &id).unwrap_err(), "error.job_active");

        // Cancel requested, worker not yet exited → controlled refusal.
        cancel_core(&state, &id).unwrap();
        assert_eq!(retry_core(&state, &id).unwrap_err(), "error.job_stopping");

        // Terminal status but the worker has not settled yet → still refused.
        state.set_job_status(&id, JobStatus::Canceled);
        assert_eq!(retry_core(&state, &id).unwrap_err(), "error.job_stopping");

        // Worker settled → retry opens a new generation and resets everything.
        state.jobs.lock().unwrap().get_mut(&id).unwrap().worker_done = true;
        let job = retry_core(&state, &id).expect("settled attempt must be retryable");
        let job = job.expect("job exists");
        assert_eq!(job.generation, 1);
        {
            let registry = state.jobs.lock().unwrap();
            let control = registry.get(&id).unwrap();
            assert!(matches!(control.status, JobStatus::Queued));
            assert!(!control.cancel.load(Ordering::SeqCst));
            assert!(!control.worker_done);
            assert!(!control.started);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_and_clear_require_the_worker_to_settle() {
        let state = test_state();
        // Register both jobs first — status changes on unknown ids do nothing.
        for id in ["finished", "stopping"] {
            let job_spec = JobSpec {
                id: id.to_string(),
                input_path: format!("/tmp/{id}.mp4"),
                file_name: format!("{id}.mp4"),
                kind: JobKind::Video,
                preset: Preset::Telegram,
                input_size: 100,
            };
            state
                .jobs
                .lock()
                .unwrap()
                .insert(id.to_string(), JobControl::new(job_spec));
        }
        state.set_job_status("finished", JobStatus::Done);
        state.set_job_status("stopping", JobStatus::Canceled);

        // Terminal status without worker_done → removal refused.
        assert!(state.remove_finished_job("finished").is_err());
        assert_eq!(state.clear_finished_jobs(), 0);

        state
            .jobs
            .lock()
            .unwrap()
            .get_mut("finished")
            .unwrap()
            .worker_done = true;
        state
            .jobs
            .lock()
            .unwrap()
            .get_mut("stopping")
            .unwrap()
            .worker_done = true;
        assert!(state.remove_finished_job("finished").is_ok());
        assert_eq!(state.clear_finished_jobs(), 1);
    }

    #[test]
    fn update_settings_core_leaves_memory_untouched_when_save_fails() {
        let dir = tempfile_dir("settings-atomic");
        let blocker = dir.join("not-a-dir");
        std::fs::write(&blocker, b"file").unwrap();

        let initial = Settings {
            max_concurrent: 2,
            ..Default::default()
        };
        let mut state = AppState::new(initial);
        state.settings_path = Some(blocker.join("settings.json"));

        let attempted = Settings {
            max_concurrent: 6,
            strip_metadata: false,
            ..Default::default()
        };
        let err = update_settings_core(&state, attempted)
            .expect_err("failing disk persistence must abort update_settings_core");
        assert!(
            err.starts_with("settings_dir_failed") || err.starts_with("settings_write_failed"),
            "got: {err}"
        );
        // Backend memory and slot capacity must still match the original settings.
        let current = state.settings.lock().unwrap().clone();
        assert_eq!(current.max_concurrent, 2);
        assert!(current.strip_metadata);
        assert_eq!(state.slot.lock().unwrap().max, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_settings_core_serializes_concurrent_updates_keeping_disk_and_memory_identical() {
        let dir = tempfile_dir("settings-race");
        let path = dir.join("settings.json");

        let mut state = AppState::new(Settings::default());
        state.settings_path = Some(path.clone());
        let state = StdArc::new(state);

        std::thread::scope(|scope| {
            for idx in 0..16u32 {
                let state = StdArc::clone(&state);
                scope.spawn(move || {
                    let s = Settings {
                        max_concurrent: (idx % 8) + 1,
                        strip_metadata: idx % 2 == 0,
                        ..Default::default()
                    };
                    update_settings_core(&state, s).expect("concurrent update must succeed");
                });
            }
        });

        let on_disk = settings::load_from_path(&path);
        let in_memory = state.settings.lock().unwrap().clone();
        let slot_max = state.slot.lock().unwrap().max;
        assert_eq!(on_disk.max_concurrent, in_memory.max_concurrent);
        assert_eq!(on_disk.strip_metadata, in_memory.strip_metadata);
        assert_eq!(slot_max, in_memory.max_concurrent);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn allow_asset_batch_grants_nothing_on_failure_and_preserves_existing_grants() {
        let app = tauri::test::mock_app();
        let dir = tempfile_dir("asset-batch");
        let existing = dir.join("existing.mp4");
        let fresh = dir.join("fresh.mp4");
        let missing = dir.join("missing.mp4");
        std::fs::write(&existing, b"a").unwrap();
        std::fs::write(&fresh, b"b").unwrap();

        allow_asset_file(app.handle(), &existing).expect("initial grant must succeed");
        assert!(app.asset_protocol_scope().is_allowed(&existing));
        assert!(!app.asset_protocol_scope().is_allowed(&fresh));

        let err = allow_asset_batch(
            app.handle(),
            &[
                existing.to_string_lossy().to_string(),
                fresh.to_string_lossy().to_string(),
                missing.to_string_lossy().to_string(),
            ],
        )
        .expect_err("failing batch must return asset_scope_failed");
        assert!(err.starts_with("asset_scope_failed:"), "got: {err}");
        // Pre-existing job's file remains allowed, while `fresh` was NOT leaked!
        assert!(app.asset_protocol_scope().is_allowed(&existing));
        assert!(!app.asset_protocol_scope().is_allowed(&fresh));

        // A subsequent valid batch with `fresh` succeeds cleanly.
        allow_asset_batch(app.handle(), &[fresh.to_string_lossy().to_string()])
            .expect("valid batch must grant access");
        assert!(app.asset_protocol_scope().is_allowed(&fresh));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_and_allow_preview_file_reports_missing_file_accurately() {
        let app = tauri::test::mock_app();
        let dir = tempfile_dir("preview-check");
        let missing = dir.join("deleted.jpg");
        let err =
            check_and_allow_preview_file(app.handle(), missing.to_str().unwrap()).unwrap_err();
        assert!(err.starts_with("file_not_found:"), "got: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sniff_media_extension_detects_gallery_photos_and_videos() {
        assert_eq!(
            sniff_media_extension(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]),
            Some("jpg")
        );
        assert_eq!(
            sniff_media_extension(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"),
            Some("png")
        );
        assert_eq!(sniff_media_extension(b"GIF89a\x10\x00"), Some("gif"));
        assert_eq!(
            sniff_media_extension(b"RIFF\x24\x00\x00\x00WEBPVP8 "),
            Some("webp")
        );
        assert_eq!(
            sniff_media_extension(b"RIFF\x00\x10\x00\x00AVI LIST"),
            Some("avi")
        );
        assert_eq!(
            sniff_media_extension(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00"),
            Some("mp4")
        );
        assert_eq!(
            sniff_media_extension(b"\x00\x00\x00\x14ftypqt  \x20\x05\x03\x00"),
            Some("mov")
        );
        assert_eq!(
            sniff_media_extension(b"\x00\x00\x00\x1cftypavif\x00\x00\x00\x00"),
            Some("avif")
        );
        assert_eq!(
            sniff_media_extension(b"\x1A\x45\xDF\xA3\x9F\x42\x82\x84webm"),
            Some("webm")
        );
        assert_eq!(
            sniff_media_extension(b"\x1A\x45\xDF\xA3\x9F\x42\x82\x88matroska"),
            Some("mkv")
        );
        assert_eq!(sniff_media_extension(b"not a media header"), None);
    }

    #[test]
    fn derive_content_display_name_handles_android_content_uris() {
        // Android MediaDocumentsProvider URI without extension:
        assert_eq!(
            derive_content_display_name(
                "content://com.android.providers.media.documents/document/video%3A1000012345",
                Some("mp4")
            ),
            "video-1000012345.mp4"
        );
        // Android MediaStore numeric image URI:
        assert_eq!(
            derive_content_display_name(
                "content://media/external/images/media/9876",
                Some("jpg")
            ),
            "image-9876.jpg"
        );
        // ExternalStorageProvider URI with percent-encoded real filename:
        assert_eq!(
            derive_content_display_name(
                "content://com.android.externalstorage.documents/document/primary%3ADCIM%2FCamera%2FVID_20261218.mp4",
                Some("mp4")
            ),
            "VID_20261218.mp4"
        );
    }

    #[test]
    fn enqueue_named_core_preserves_custom_display_filename() {
        let dir = tempfile_dir("enqueue-named");
        let imported = dir.join("0123456789abcdef-video-42.mp4");
        std::fs::write(&imported, b"video").unwrap();

        let state = test_state();
        let jobs = enqueue_named_core(
            &state,
            &[(
                imported.to_string_lossy().to_string(),
                Some("VID_20261218.mp4".to_string()),
            )],
            Preset::Telegram,
        )
        .expect("named import must enqueue");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].file_name, "VID_20261218.mp4");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
