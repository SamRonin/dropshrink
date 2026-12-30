use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{AppHandle, Manager, Runtime, State};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::detect::{self, FfmpegStatus};
use crate::jobs::{Job, JobKind, JobMode, JobStatus, JobUpdate, Preset};
use crate::presets::{AUDIO_FORMATS, IMAGE_FORMATS, VIDEO_FORMATS};
use crate::probe;
use crate::runner;
use crate::settings::{self, Settings};
use crate::state::{AppState, JobControl, JobSpec, MAX_CONCURRENT_SLOTS};

pub(crate) fn extension_kind(path: &str) -> Option<JobKind> {
    let ext = Path::new(path)
        .extension()?
        .to_string_lossy()
        .to_lowercase();
    if VIDEO_FORMATS.contains(&ext.as_str()) {
        Some(JobKind::Video)
    } else if IMAGE_FORMATS.contains(&ext.as_str()) || matches!(ext.as_str(), "heic" | "heif") {
        Some(JobKind::Image)
    } else if AUDIO_FORMATS.contains(&ext.as_str()) {
        Some(JobKind::Audio)
    } else {
        None
    }
}

fn job_from_spec(spec: &JobSpec, generation: u64, status: JobStatus) -> Job {
    Job {
        id: spec.id.clone(),
        input_path: spec.input_path.clone(),
        output_path: None,
        file_name: spec.file_name.clone(),
        kind: spec.kind,
        mode: spec.mode,
        preset: spec.preset,
        target_format: spec.target_format.clone(),
        input_size: spec.input_size,
        status,
        progress: if status == JobStatus::Importing {
            Some(0.0)
        } else {
            None
        },
        eta_secs: None,
        fps: None,
        kbps: None,
        output_size: None,
        error: None,
        warning: None,
        generation,
        save_status: None,
        metrics: None,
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
    if let Some(status) = state.ffmpeg.read().unwrap().as_ref() {
        return Ok(status.clone());
    }
    let _guard = state.detect_lock.lock().await;
    if let Some(status) = state.ffmpeg.read().unwrap().as_ref() {
        return Ok(status.clone());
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
    let _guard = state.detect_lock.lock().await;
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
    // RIFF containers: WEBP, AVI, or WAV
    if header.len() >= 12 && header.starts_with(b"RIFF") {
        if &header[8..12] == b"WEBP" {
            return Some("webp");
        }
        if &header[8..12] == b"AVI " {
            return Some("avi");
        }
        if &header[8..12] == b"WAVE" {
            return Some("wav");
        }
    }
    // AIFF: FORM....AIFF
    if header.len() >= 12 && header.starts_with(b"FORM") && &header[8..12] == b"AIFF" {
        return Some("aiff");
    }
    // FLAC: fLaC
    if header.len() >= 4 && header.starts_with(b"fLaC") {
        return Some("flac");
    }
    // Ogg container: OggS (Opus / Vorbis / Theora)
    if header.len() >= 4 && header.starts_with(b"OggS") {
        let window = &header[..header.len().min(64)];
        if window.windows(8).any(|w| w == b"OpusHead") {
            return Some("opus");
        }
        if window.windows(6).any(|w| w == b"theora") {
            return Some("ogv");
        }
        return Some("ogg");
    }
    // MP3: ID3 tag or MPEG audio frame sync
    if header.len() >= 3 && header.starts_with(b"ID3") {
        return Some("mp3");
    }
    if header.len() >= 2 && header[0] == 0xFF && (header[1] & 0xE0) == 0xE0 {
        // Distinguish ADTS AAC (layer bits == 00) from MP3 (layer bits != 00)
        if (header[1] & 0x06) == 0x00 {
            return Some("aac");
        }
        return Some("mp3");
    }
    // AC3 syncword: 0x0B 0x77
    if header.len() >= 2 && header[0] == 0x0B && header[1] == 0x77 {
        return Some("ac3");
    }
    // TIFF: II*\0 (little-endian) or MM\0* (big-endian)
    if header.len() >= 4 && (header.starts_with(b"II*\0") || header.starts_with(b"MM\0*")) {
        return Some("tiff");
    }
    // BMP: "BM" with plausible header (>= 26 bytes and reserved fields == 0)
    if header.len() >= 14 && header.starts_with(b"BM") && header[6..10] == [0, 0, 0, 0] {
        return Some("bmp");
    }
    // ISO Base Media File Format (`ftyp` box at offset 4): MP4, MOV, 3GP, AVIF, HEIC, M4A, M4V
    if header.len() >= 12 && &header[4..8] == b"ftyp" {
        let brand = &header[8..12];
        if brand == b"avif" || brand == b"avis" {
            return Some("avif");
        }
        if matches!(
            brand,
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
        ) {
            return Some("heic");
        }
        if brand == b"M4A " || brand == b"M4B " {
            return Some("m4a");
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
    let base = crate::proc::sanitize_filename(leaf, "media", 120);
    if extension_kind(&base).is_some() {
        return base;
    }
    match sniffed_ext {
        Some(ext) => {
            if base.chars().all(|c| c.is_ascii_digit()) {
                let prefix = if IMAGE_FORMATS.contains(&ext) {
                    "image"
                } else if AUDIO_FORMATS.contains(&ext) {
                    "audio"
                } else {
                    "video"
                };
                crate::proc::sanitize_filename(&format!("{prefix}-{base}.{ext}"), "media", 120)
            } else {
                crate::proc::sanitize_filename(&format!("{base}.{ext}"), "media", 120)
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
    mode: JobMode,
    target_format: Option<&str>,
) -> Result<Vec<Job>, String> {
    let normalized_target = target_format
        .map(crate::presets::normalize_format)
        .filter(|s| !s.is_empty());

    // Phase 1: validate everything up front (all-or-nothing).
    let mut specs: Vec<JobSpec> = Vec::with_capacity(entries.len());
    for (path, custom_name) in entries {
        let kind = validate_input(path)?;
        if mode == JobMode::Convert {
            if let Some(fmt) = normalized_target.as_deref() {
                if !crate::presets::is_valid_conversion(kind, fmt) {
                    return Err(format!("unsupported_conversion: {fmt}"));
                }
            }
        }
        let raw_name = custom_name.clone().unwrap_or_else(|| {
            Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.clone())
        });
        let file_name = crate::proc::sanitize_filename(&raw_name, "media", 160);
        specs.push(JobSpec {
            id: Uuid::new_v4().to_string(),
            input_path: path.clone(),
            file_name,
            kind,
            mode,
            preset,
            target_format: if mode == JobMode::Convert {
                normalized_target.clone()
            } else {
                None
            },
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
                job_from_spec(spec, 0, JobStatus::Ready)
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
    enqueue_named_core(state, &entries, preset, JobMode::Compress, None)
}

#[cfg(target_os = "android")]
use crate::state::AndroidImportSpec;

#[cfg(target_os = "android")]
fn prepare_android_import(
    app: &AppHandle,
    state: &AppState,
    raw: &str,
) -> Result<AndroidImportSpec, String> {
    use std::io::{Read, Seek, SeekFrom};
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    let (meta_name, meta_size, meta_direct) = state
        .pending_intent_meta
        .lock()
        .unwrap()
        .remove(raw)
        .map(|m| (m.display_name, m.size, m.direct_path))
        .unwrap_or((None, None, None));

    // Check if Android already resolved a directly readable filesystem path
    // outside app dataDir (zero-copy fast path — avoids opening content:// or
    // duplicating huge videos in cache).
    if let Some(ref direct) = meta_direct {
        let outside_cache = app
            .path()
            .app_cache_dir()
            .ok()
            .and_then(|c| std::fs::canonicalize(c).ok())
            .zip(std::fs::canonicalize(Path::new(direct)).ok())
            .map_or(true, |(cache, target)| !target.starts_with(&cache));
        if outside_cache && validate_input(direct).is_ok() {
            let kind = validate_input(direct)?;
            let direct_path = PathBuf::from(direct);
            let total_size = std::fs::metadata(&direct_path)
                .map(|m| m.len())
                .unwrap_or(meta_size.unwrap_or(0));
            let display_name = meta_name
                .as_deref()
                .map(|n| crate::proc::sanitize_filename(n, "media", 120))
                .unwrap_or_else(|| {
                    direct_path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "media".to_string())
                });
            return Ok(AndroidImportSpec {
                raw_uri: direct.clone(),
                dest_path: direct_path,
                display_name,
                kind,
                total_size,
            });
        }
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

    let mut header = [0u8; 256];
    let n = reader
        .read(&mut header)
        .map_err(|e| format!("file_not_readable: {raw} ({e})"))?;
    let sniffed_ext = sniff_media_extension(&header[..n]);

    let total_size = meta_size
        .or_else(|| reader.metadata().ok().map(|m| m.len()).filter(|&l| l > 0))
        .or_else(|| reader.seek(SeekFrom::End(0)).ok())
        .unwrap_or(0);

    // Pre-check free storage before copying large files into cache.
    if total_size > 0 {
        let free_mb = state.current_policy().free_storage_mb;
        let needed_mb = (total_size / (1024 * 1024)) + 64;
        if free_mb > 0 && needed_mb > free_mb {
            return Err(format!("insufficient_storage: need {needed_mb}MB free"));
        }
    }

    let display_name = match meta_name {
        Some(name) => {
            let safe = crate::proc::sanitize_filename(&name, "media", 120);
            if extension_kind(&safe).is_some() {
                safe
            } else {
                match sniffed_ext {
                    Some(ext) => {
                        crate::proc::sanitize_filename(&format!("{safe}.{ext}"), "media", 120)
                    }
                    None => safe,
                }
            }
        }
        None => derive_content_display_name(raw, sniffed_ext),
    };

    let kind =
        extension_kind(&display_name).ok_or_else(|| format!("unsupported_file: {display_name}"))?;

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
    let dest_name = crate::proc::sanitize_filename(
        &format!("{}-{ascii_safe}", Uuid::new_v4().simple()),
        "import",
        160,
    );
    let dest_path = cache_dir.join(dest_name);

    Ok(AndroidImportSpec {
        raw_uri: raw.to_string(),
        dest_path,
        display_name,
        kind,
        total_size,
    })
}

#[cfg(target_os = "android")]
fn spawn_android_import(app: AppHandle, spec: AndroidImportSpec, job_id: String, generation: u64) {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let cancel = {
            let jobs = state.jobs.lock().unwrap();
            match jobs.get(&job_id) {
                Some(c) if c.generation == generation => Arc::clone(&c.cancel),
                _ => return,
            }
        };

        let app_clone = app.clone();
        let raw_uri = spec.raw_uri.clone();
        let dest_path = spec.dest_path.clone();
        let total_size = spec.total_size;
        let job_id_clone = job_id.clone();
        let import_start = std::time::Instant::now();
        let buf_bytes = {
            let caps = state.device_caps.read().unwrap();
            crate::resources::import_buffer_bytes(caps.as_ref())
        };

        let copy_res = tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
            let fp: FilePath = raw_uri
                .parse()
                .map_err(|e| format!("file_not_readable: {raw_uri} ({e})"))?;
            let mut read_opts = OpenOptions::new();
            read_opts.read(true);
            let mut reader = app_clone
                .fs()
                .open(fp, read_opts)
                .map_err(|e| format!("file_not_readable: {raw_uri} ({e})"))?;

            let part_path = dest_path.with_extension(format!("part-{}", Uuid::new_v4().simple()));
            let out_file = std::fs::File::create(&part_path)
                .map_err(|e| format!("file_not_readable: {raw_uri} ({e})"))?;
            let mut writer = std::io::BufWriter::with_capacity(buf_bytes, out_file);

            let mut buf = vec![0u8; buf_bytes];
            let mut copied: u64 = 0;
            let mut last_emit = Instant::now();

            let write_res: Result<u64, String> = (|| {
                loop {
                    if cancel.load(Ordering::SeqCst) {
                        return Err("error.canceled".to_string());
                    }
                    let n = reader
                        .read(&mut buf)
                        .map_err(|e| format!("file_not_readable: {raw_uri} ({e})"))?;
                    if n == 0 {
                        break;
                    }
                    writer
                        .write_all(&buf[..n])
                        .map_err(|e| format!("file_not_readable: {raw_uri} ({e})"))?;
                    copied += n as u64;

                    if total_size > 0 && last_emit.elapsed() >= Duration::from_millis(150) {
                        last_emit = Instant::now();
                        let pct =
                            ((copied as f64 / total_size as f64) * 99.0).clamp(0.0, 99.0) as f32;
                        runner::apply_emit(
                            &app_clone,
                            &job_id_clone,
                            generation,
                            JobUpdate {
                                progress: Some(Some(pct)),
                                ..JobUpdate::new(&job_id_clone)
                            },
                        );
                    }
                }
                // Always flush the buffered writer explicitly so disk-full / IO
                // errors are never silently dropped on drop().
                writer
                    .flush()
                    .map_err(|e| format!("file_not_readable: {raw_uri} ({e})"))?;
                drop(writer);
                if copied == 0 {
                    return Err(format!("file_not_readable: {raw_uri} (empty file)"));
                }
                std::fs::rename(&part_path, &dest_path)
                    .map_err(|e| format!("file_not_readable: {raw_uri} ({e})"))?;
                Ok(copied)
            })();

            if write_res.is_err() {
                let _ = std::fs::remove_file(&part_path);
                let _ = std::fs::remove_file(&dest_path);
            }
            write_res
        })
        .await
        .map_err(|e| format!("import_join_failed: {e}"))
        .and_then(|r| r);

        match copy_res {
            Ok(final_size) => {
                let import_ms = import_start.elapsed().as_millis() as u64;
                let _ = allow_asset_file(&app, &spec.dest_path);
                let should_start = {
                    let mut jobs = state.jobs.lock().unwrap();
                    let Some(control) = jobs.get_mut(&job_id) else {
                        let _ = std::fs::remove_file(&spec.dest_path);
                        return;
                    };
                    if control.generation != generation || control.cancel.load(Ordering::SeqCst) {
                        let _ = std::fs::remove_file(&spec.dest_path);
                        return;
                    }
                    control.spec.input_size = final_size;
                    control.last_metrics = Some(crate::jobs::StageMetrics {
                        import_ms: Some(import_ms),
                        ..Default::default()
                    });
                    if control.auto_start_after_import {
                        control.status = JobStatus::Queued;
                        true
                    } else {
                        control.status = JobStatus::Ready;
                        false
                    }
                };
                runner::apply_emit(
                    &app,
                    &job_id,
                    generation,
                    JobUpdate {
                        status: Some(if should_start {
                            JobStatus::Queued
                        } else {
                            JobStatus::Ready
                        }),
                        progress: Some(None),
                        input_size: Some(final_size),
                        metrics: Some(Some(crate::jobs::StageMetrics {
                            import_ms: Some(import_ms),
                            ..Default::default()
                        })),
                        ..JobUpdate::new(&job_id)
                    },
                );
                if should_start {
                    runner::spawn_job(app.clone(), state.inner(), &job_id);
                }
            }
            Err(err) => {
                let _ = std::fs::remove_file(&spec.dest_path);
                let (status, msg) = if err == "error.canceled" {
                    (JobStatus::Canceled, "error.canceled".to_string())
                } else {
                    (JobStatus::Error, err)
                };
                {
                    let mut jobs = state.jobs.lock().unwrap();
                    if let Some(control) = jobs.get_mut(&job_id) {
                        if control.generation == generation {
                            control.status = status;
                            control.worker_done = true;
                        }
                    }
                }
                runner::apply_emit(
                    &app,
                    &job_id,
                    generation,
                    JobUpdate {
                        status: Some(status),
                        progress: Some(None),
                        error: Some(Some(msg)),
                        ..JobUpdate::new(&job_id)
                    },
                );
            }
        }
    });
}

#[tauri::command]
pub async fn enqueue_files(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    preset: Preset,
    mode: Option<JobMode>,
    target_format: Option<String>,
) -> Result<Vec<Job>, String> {
    let eff_mode = mode.unwrap_or(JobMode::Compress);
    let norm_target = target_format
        .as_deref()
        .map(crate::presets::normalize_format)
        .filter(|s| !s.is_empty());

    #[cfg(target_os = "android")]
    {
        let mut normal_entries: Vec<(String, Option<String>)> = Vec::new();
        let mut android_imports: Vec<AndroidImportSpec> = Vec::new();
        for p in &paths {
            if p.starts_with("content://") {
                let app_clone = app.clone();
                let raw_clone = p.clone();
                let spec = tauri::async_runtime::spawn_blocking(move || {
                    let st = app_clone.state::<AppState>();
                    prepare_android_import(&app_clone, st.inner(), &raw_clone)
                })
                .await
                .map_err(|e| format!("import_join_failed: {e}"))??;
                if eff_mode == JobMode::Convert {
                    if let Some(fmt) = norm_target.as_deref() {
                        if !crate::presets::is_valid_conversion(spec.kind, fmt) {
                            return Err(format!("unsupported_conversion: {fmt}"));
                        }
                    }
                }
                android_imports.push(spec);
            } else {
                normal_entries.push((p.clone(), None));
            }
        }

        let mut created = if normal_entries.is_empty() {
            Vec::new()
        } else {
            let jobs = enqueue_named_core(
                state.inner(),
                &normal_entries,
                preset,
                eff_mode,
                norm_target.as_deref(),
            )?;
            let normal_paths: Vec<String> = normal_entries.iter().map(|(p, _)| p.clone()).collect();
            if let Err(err) = allow_asset_batch(&app, &normal_paths) {
                let mut reg = state.jobs.lock().unwrap();
                for j in &jobs {
                    reg.remove(&j.id);
                }
                return Err(err);
            }
            jobs
        };

        for spec in android_imports {
            // If Kotlin/Rust resolved a directly readable filesystem path
            // (zero-copy fast path), register it as Ready immediately!
            if !spec.raw_uri.starts_with("content://") && spec.dest_path.is_file() {
                let id = Uuid::new_v4().to_string();
                let job_spec = JobSpec {
                    id: id.clone(),
                    input_path: spec.dest_path.to_string_lossy().to_string(),
                    file_name: spec.display_name.clone(),
                    kind: spec.kind,
                    mode: eff_mode,
                    preset,
                    target_format: if eff_mode == JobMode::Convert {
                        norm_target.clone()
                    } else {
                        None
                    },
                    input_size: spec.total_size,
                };
                let _ = allow_asset_file(&app, &spec.dest_path);
                let mut control = JobControl::new(job_spec.clone());
                control.last_metrics = Some(crate::jobs::StageMetrics {
                    import_ms: Some(0),
                    ..Default::default()
                });
                state.jobs.lock().unwrap().insert(id.clone(), control);
                created.push(job_from_spec(&job_spec, 0, JobStatus::Ready));
                continue;
            }
            let id = Uuid::new_v4().to_string();
            let job_spec = JobSpec {
                id: id.clone(),
                input_path: spec.dest_path.to_string_lossy().to_string(),
                file_name: spec.display_name.clone(),
                kind: spec.kind,
                mode: eff_mode,
                preset,
                target_format: if eff_mode == JobMode::Convert {
                    norm_target.clone()
                } else {
                    None
                },
                input_size: spec.total_size,
            };
            let mut control = JobControl::new(job_spec.clone());
            control.status = JobStatus::Importing;
            {
                let mut reg = state.jobs.lock().unwrap();
                reg.insert(id.clone(), control);
            }
            created.push(job_from_spec(&job_spec, 0, JobStatus::Importing));
            state.pending_imports.lock().unwrap().insert(id, spec);
        }
        return Ok(created);
    }

    #[cfg(not(target_os = "android"))]
    {
        let app_clone = app.clone();
        let created = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<Job>, String> {
            let st = app_clone.state::<AppState>();
            let entries: Vec<(String, Option<String>)> =
                paths.into_iter().map(|p| (p, None)).collect();
            let resolved_paths: Vec<String> = entries.iter().map(|(p, _)| p.clone()).collect();
            let created = enqueue_named_core(
                st.inner(),
                &entries,
                preset,
                eff_mode,
                norm_target.as_deref(),
            )?;

            if let Err(err) = allow_asset_batch(&app_clone, &resolved_paths) {
                let mut jobs = st.jobs.lock().unwrap();
                for job in &created {
                    jobs.remove(&job.id);
                }
                return Err(err);
            }
            Ok(created)
        })
        .await
        .map_err(|e| format!("enqueue_join_failed: {e}"))??;
        let _ = state;
        Ok(created)
    }
}

/// Snapshot all registered jobs so a recreated Android WebView reconnects to
/// the running/completed foreground queue immediately on launch.
#[tauri::command]
pub fn get_jobs(state: State<'_, AppState>) -> Vec<Job> {
    state.snapshot_jobs()
}

/// Expose current CPU/RAM/thermal resource policy and local HW fallback diagnostics.
#[tauri::command]
pub fn get_resource_status(state: State<'_, AppState>) -> crate::resources::ResourcePolicy {
    state.current_policy()
}

/// Pause or resume starting new queued jobs (never SIGSTOPs active hardware sessions).
#[tauri::command]
pub fn set_queue_paused(app: AppHandle, state: State<'_, AppState>, paused: bool) {
    state.queue_paused.store(paused, Ordering::SeqCst);
    if !paused {
        state.pause_notify.notify_waiters();
        state.slots_capacity_changed();
    }
    runner::sync_android_service(&app, true);
}

#[tauri::command]
pub fn get_queue_paused(state: State<'_, AppState>) -> bool {
    state.queue_paused.load(Ordering::SeqCst)
}

/// Return any unfinished jobs persisted before Android killed the process under
/// memory pressure so the UI can offer clean recovery.
#[tauri::command]
pub fn take_recovery_jobs(
    state: State<'_, AppState>,
) -> Vec<crate::android_sync::RecoveryJobEntry> {
    let Some(cache_dir) = state.app_cache_dir.lock().unwrap().clone() else {
        return Vec::new();
    };
    crate::android_sync::take_queue_recovery(&cache_dir)
}

/// Sync the active UI language (`"fa"`, `"en"`, or `"ar"`) to Rust + Android
/// `CompressionService` so foreground notifications match the in-app language.
#[tauri::command]
pub fn set_ui_lang(app: AppHandle, state: State<'_, AppState>, lang: String) {
    let normalized = crate::android_sync::normalize_lang(&lang);
    *state.ui_lang.lock().unwrap() = normalized.to_string();
    let settings = state.settings.lock().unwrap().clone();
    if let Some(cache_dir) = state.app_cache_dir.lock().unwrap().clone() {
        crate::android_sync::write_android_prefs(
            &cache_dir,
            normalized,
            settings.auto_save,
            settings.output_dir.as_deref(),
        );
    }
    runner::sync_android_service(&app, true);
}

/// Lightweight Android watcher that polls notification action flags
/// (`cancel_all.flag`, `pause_toggle.flag`) and refreshes live device
/// thermal/RAM capabilities every ~5 seconds.
#[cfg(target_os = "android")]
pub fn start_android_cancel_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut ticks: u64 = 0;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            ticks = ticks.wrapping_add(1);
            let state = app.state::<AppState>();
            let Some(cache_dir) = state.app_cache_dir.lock().unwrap().clone() else {
                continue;
            };
            if ticks % 12 == 0 {
                if let Some(caps) = crate::resources::load_device_caps(&cache_dir) {
                    *state.device_caps.write().unwrap() = Some(caps);
                    state.slots_capacity_changed();
                }
            }
            let pause_flag = cache_dir.join(crate::android_sync::PAUSE_TOGGLE_FLAG);
            if pause_flag.exists() {
                let _ = std::fs::remove_file(&pause_flag);
                let prev = state.queue_paused.load(Ordering::SeqCst);
                let next = !prev;
                state.queue_paused.store(next, Ordering::SeqCst);
                if !next {
                    state.pause_notify.notify_waiters();
                    state.slots_capacity_changed();
                }
                runner::sync_android_service(&app, true);
            }
            let flag = cache_dir.join(crate::android_sync::CANCEL_ALL_FLAG);
            if !flag.exists() {
                continue;
            }
            let _ = std::fs::remove_file(&flag);
            state.queue_paused.store(false, Ordering::SeqCst);
            state.pause_notify.notify_waiters();
            let active_ids: Vec<String> = {
                let jobs = state.jobs.lock().unwrap();
                jobs.iter()
                    .filter(|(_, c)| {
                        matches!(
                            c.status,
                            JobStatus::Importing
                                | JobStatus::Queued
                                | JobStatus::Probing
                                | JobStatus::Processing
                        )
                    })
                    .map(|(id, _)| id.clone())
                    .collect()
            };
            for id in active_ids {
                state.pending_imports.lock().unwrap().remove(&id);
                if let Some((kill, generation, next_status)) = cancel_core(state.inner(), &id) {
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
                        kill.notify_one();
                    }
                }
            }
            runner::sync_android_service(&app, true);
        }
    });
}

/// Second phase of an Android `content://` import: the frontend calls this
/// right after it registered the returned `importing` cards, and only then
/// does the byte copy (and its progress events) begin. No-op on desktop.
#[tauri::command]
pub fn begin_imports(app: AppHandle, state: State<'_, AppState>, ids: Vec<String>) {
    #[cfg(target_os = "android")]
    for id in ids {
        let Some(spec) = state.pending_imports.lock().unwrap().remove(&id) else {
            continue;
        };
        let generation = {
            let jobs = state.jobs.lock().unwrap();
            match jobs.get(&id) {
                Some(c) if c.status == JobStatus::Importing => Some(c.generation),
                _ => None,
            }
        };
        // Removed or canceled before the copy began: nothing to clean up.
        if let Some(generation) = generation {
            spawn_android_import(app.clone(), spec, id, generation);
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = (app, state, ids);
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
        if let Some(control) = jobs.get_mut(id) {
            if control.status == JobStatus::Importing {
                control.auto_start_after_import = true;
                continue;
            }
            // Already started for this generation (e.g. a duplicated request)
            // → skip instead of spawning a second worker.
            // Note: `spawn_job` claims `control.started = true` under the lock
            // when it actually spawns the worker.
            if control.started || to_start.contains(id) {
                continue;
            }
            if control.status == JobStatus::Ready {
                control.status = JobStatus::Queued;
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
        runner::emit(
            app,
            JobUpdate {
                status: Some(JobStatus::Queued),
                ..JobUpdate::new(id)
            },
        );
        runner::spawn_job(app.clone(), state, id);
    }
    runner::sync_android_service(app, true);
    Ok(())
}

#[tauri::command]
pub async fn start_jobs(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    if state.ffmpeg.read().unwrap().is_none() {
        let _guard = state.detect_lock.lock().await;
        if state.ffmpeg.read().unwrap().is_none() {
            let custom = state.settings.lock().unwrap().custom_ffmpeg_dir.clone();
            let status = detect::detect(&app, custom.as_deref()).await;
            *state.ffmpeg.write().unwrap() = Some(status);
        }
    }
    start_jobs_with_app(&app, state.inner(), &ids)
}

/// Update the preset on all unstarted (`Ready` or `Importing`) jobs.
#[tauri::command]
pub fn set_ready_preset(state: State<'_, AppState>, preset: Preset) {
    let mut jobs = state.jobs.lock().unwrap();
    for control in jobs.values_mut() {
        if !control.started && matches!(control.status, JobStatus::Ready | JobStatus::Importing) {
            control.spec.preset = preset;
        }
    }
}

/// Update mode / target format on unstarted (`Ready` or `Importing`) jobs.
#[tauri::command]
pub fn set_ready_config(
    state: State<'_, AppState>,
    preset: Preset,
    mode: JobMode,
    target_format: Option<String>,
) {
    let norm = target_format
        .as_deref()
        .map(crate::presets::normalize_format)
        .filter(|s| !s.is_empty());
    let mut jobs = state.jobs.lock().unwrap();
    for control in jobs.values_mut() {
        if !control.started && matches!(control.status, JobStatus::Ready | JobStatus::Importing) {
            control.spec.preset = preset;
            control.spec.mode = mode;
            control.spec.target_format = match (&mode, &norm) {
                (JobMode::Convert, Some(fmt))
                    if crate::presets::is_valid_conversion(control.spec.kind, fmt) =>
                {
                    Some(fmt.clone())
                }
                _ => None,
            };
        }
    }
}

/// Returns `true` only when launched by automated packaged smoke tests
/// (`DROPSHRINK_SMOKE_AUTOSTART=1`) so headless tests auto-start without
/// affecting real users.
#[tauri::command]
pub fn should_autostart() -> bool {
    std::env::var("DROPSHRINK_SMOKE_AUTOSTART").as_deref() == Ok("1")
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
    #[cfg(target_os = "android")]
    state.pending_imports.lock().unwrap().remove(&id);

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
    runner::sync_android_service(&app, true);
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
    Ok(Some(job_from_spec(
        &control.spec,
        generation,
        JobStatus::Queued,
    )))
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
    runner::sync_android_service(&app, true);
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
    if let Some(cache_dir) = state.app_cache_dir.lock().unwrap().clone() {
        let lang = state.ui_lang.lock().unwrap().clone();
        crate::android_sync::write_android_prefs(
            &cache_dir,
            &lang,
            settings.auto_save,
            settings.output_dir.as_deref(),
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn update_settings(state: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    update_settings_core(state.inner(), settings)
}

#[tauri::command]
pub fn get_default_output_dir(app: AppHandle) -> String {
    settings::resolve_default_output_dir(&app)
        .to_string_lossy()
        .to_string()
}

#[tauri::command]
pub fn get_app_version() -> String {
    crate::updater::current_version()
}

#[tauri::command]
pub async fn check_for_update(
    state: State<'_, AppState>,
) -> Result<Option<crate::updater::UpdateInfo>, String> {
    crate::updater::check_for_update(state.inner()).await
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_url: String,
    asset_name: String,
) -> Result<crate::updater::InstallResult, String> {
    crate::updater::download_and_install(&app, state.inner(), asset_url, asset_name).await
}

/// Ensure `source_path` belongs to a known registered job output (or lives
/// inside app cache outputs) before copying it out to a user-selected path.
fn verify_save_source(state: &AppState, source_path: &str) -> Result<PathBuf, String> {
    let canonical = std::fs::canonicalize(Path::new(source_path))
        .map_err(|e| format!("file_not_readable: {e}"))?;
    if !canonical.is_file() {
        return Err("file_not_found: source is not a regular file".into());
    }
    let known = {
        let jobs = state.jobs.lock().unwrap();
        jobs.values().any(|c| {
            c.output_path
                .as_deref()
                .and_then(|p| std::fs::canonicalize(p).ok())
                .is_some_and(|p| p == canonical)
        })
    };
    if known {
        return Ok(canonical);
    }
    if let Some(cache_dir) = state.app_cache_dir.lock().unwrap().clone() {
        if let Ok(outputs_dir) = std::fs::canonicalize(cache_dir.join("outputs")) {
            if canonical.starts_with(&outputs_dir) {
                return Ok(canonical);
            }
        }
    }
    Err("file_permission_denied: source path is not a managed output".into())
}

#[tauri::command]
pub async fn save_output_to_path(
    state: State<'_, AppState>,
    source_path: String,
    dest_path: String,
) -> Result<(), String> {
    let src = verify_save_source(state.inner(), &source_path)?;
    tauri::async_runtime::spawn_blocking(move || {
        let dest = Path::new(&dest_path);
        let parent = dest
            .parent()
            .ok_or_else(|| format!("save_failed: invalid destination {dest_path}"))?;
        std::fs::create_dir_all(parent).map_err(|e| format!("save_failed: {dest_path} ({e})"))?;
        let tmp = parent.join(format!(".dropshrink-save-{}.part", Uuid::new_v4().simple()));
        if let Err(err) = std::fs::copy(&src, &tmp) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("save_failed: {dest_path} ({err})"));
        }
        if let Err(err) = std::fs::rename(&tmp, dest) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("save_failed: {dest_path} ({err})"));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("save_failed: {e}"))?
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
    state: State<'_, AppState>,
    source_path: String,
    dest_uri: String,
) -> Result<(), String> {
    use std::io::Write;
    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    let src_path = verify_save_source(state.inner(), &source_path)?;
    let mut src = std::fs::File::open(&src_path)
        .map_err(|e| format!("file_not_readable: {source_path} ({e})"))?;
    let mut opts = OpenOptions::new();
    opts.write(true).truncate(true);
    let fp: FilePath = dest_uri
        .parse()
        .map_err(|e| format!("save_failed: {dest_uri} ({e})"))?;
    let dst = app
        .fs()
        .open(fp, opts)
        .map_err(|e| format!("save_failed: {dest_uri} ({e})"))?;
    let mut writer = std::io::BufWriter::with_capacity(256 * 1024, dst);
    let copied = std::io::copy(&mut src, &mut writer)
        .map_err(|e| format!("save_failed: {dest_uri} ({e})"))?;
    writer
        .flush()
        .map_err(|e| format!("save_failed: {dest_uri} ({e})"))?;
    if copied == 0 {
        return Err(format!("save_failed: empty output written to {dest_uri}"));
    }
    Ok(())
}

/// Returns (and clears) files that were handed to the app by the OS
/// ("Open with", drag onto the icon, Android `ACTION_VIEW`/`ACTION_SEND`,
/// or a file argument) before the UI was ready to receive them.
#[tauri::command]
pub fn take_pending_open(app: AppHandle, state: State<'_, AppState>) -> Vec<String> {
    #[allow(unused_mut)]
    let mut out = std::mem::take(&mut *state.pending_open.lock().unwrap());
    #[cfg(target_os = "android")]
    {
        if let Ok(cache_dir) = app.path().app_cache_dir() {
            let pending_file = cache_dir.join("pending_intents.json");
            if let Ok(raw) = std::fs::read_to_string(&pending_file) {
                let _ = std::fs::remove_file(&pending_file);
                if let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
                    let mut meta_map = state.pending_intent_meta.lock().unwrap();
                    for item in items.into_iter().take(200) {
                        if let Some(uri) = item.get("uri").and_then(|v| v.as_str()) {
                            if !uri.starts_with("content://") && !uri.starts_with("file://") {
                                continue;
                            }
                            let name = item
                                .get("displayName")
                                .and_then(|v| v.as_str())
                                .map(|n| crate::proc::sanitize_filename(n, "media", 120));
                            let size = item.get("size").and_then(|v| v.as_u64());
                            let direct_path = item
                                .get("directPath")
                                .and_then(|v| v.as_str())
                                .map(String::from);
                            meta_map.insert(
                                uri.to_string(),
                                crate::state::IntentMeta {
                                    display_name: name,
                                    size,
                                    direct_path,
                                },
                            );
                            out.push(uri.to_string());
                        }
                    }
                }
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
    out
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

fn file_cache_signature(path: &str) -> String {
    let meta = std::fs::metadata(Path::new(path)).ok();
    let size = meta.as_ref().map_or(0, |m| m.len());
    let mtime = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis());
    format!("{path}|{size}|{mtime}")
}

fn non_empty_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

async fn extract_frame(
    ffmpeg: &str,
    input: &str,
    at_secs: f64,
    out: &Path,
    cancel: &Arc<Notify>,
    max_dim: Option<u32>,
    jpeg_q: u32,
) -> Result<(), String> {
    let tmp = out.with_extension(format!("part-{}.jpg", Uuid::new_v4().simple()));
    let mut cmd = crate::proc::tokio_command(ffmpeg);
    cmd.args(["-hide_banner", "-v", "error", "-nostdin", "-y"]);
    if at_secs > 0.0 {
        cmd.arg("-ss").arg(format!("{at_secs:.3}"));
    }
    cmd.args(["-i", input, "-frames:v", "1"]);
    if let Some(dim) = max_dim {
        cmd.args([
            "-vf",
            &format!(
                "scale=w='min({dim},iw)':h='min({dim},ih)':force_original_aspect_ratio=decrease"
            ),
        ]);
    }
    cmd.args(["-q:v", &jpeg_q.to_string()])
        .arg(&tmp)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("frame_spawn_failed: {e}"))?;

    let stderr = child.stderr.take();
    let stderr_task = tokio::spawn(async move {
        match stderr {
            Some(r) => crate::proc::read_bounded(r, 64 * 1024).await,
            None => Vec::new(),
        }
    });

    let outcome = tokio::select! {
        status = child.wait() => match status {
            Ok(s) if s.success() => {
                stderr_task.abort();
                std::fs::rename(&tmp, out).map_err(|e| format!("frame_failed: {e}"))
            }
            Ok(_) => {
                let err_bytes = tokio::time::timeout(std::time::Duration::from_secs(2), stderr_task)
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .unwrap_or_default();
                let text = String::from_utf8_lossy(&err_bytes);
                let last = text.lines().last().unwrap_or("unknown error").trim();
                Err(format!("frame_failed: {last}"))
            }
            Err(e) => {
                stderr_task.abort();
                Err(format!("frame_failed: {e}"))
            }
        },
        _ = tokio::time::sleep(std::time::Duration::from_secs(20)) => {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(crate::proc::KILL_WAIT_TIMEOUT, child.wait()).await;
            stderr_task.abort();
            Err("frame_timeout".to_string())
        }
        _ = cancel.notified() => {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(crate::proc::KILL_WAIT_TIMEOUT, child.wait()).await;
            stderr_task.abort();
            Err("preview_canceled".to_string())
        }
    };

    if outcome.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    outcome
}

/// Cancel any currently running `video_preview` extraction promptly.
#[tauri::command]
pub fn cancel_preview(state: State<'_, AppState>) {
    if let Some((_, notify)) = state.preview_cancel.lock().unwrap().take() {
        notify.notify_waiters();
    }
}

/// Pre-flight check for image/audio Preview & Compare.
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

/// Generate (or return from disk cache) a tiny 240px JPEG thumbnail for a
/// queue card. Bounded by `state.preview_sem` and skipped under thermal/RAM
/// pressure so cards stay silky smooth on low-end phones.
#[tauri::command]
pub async fn get_thumbnail(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    kind: JobKind,
) -> Result<String, String> {
    if kind == JobKind::Audio {
        return Err("thumbnail_not_applicable".into());
    }
    if !state.current_policy().allow_thumbnails {
        return Err("thumbnail_skipped_pressure".into());
    }
    check_and_allow_preview_file(&app, &path)?;
    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("cache_dir_failed: {e}"))?
        .join("thumbnails");
    std::fs::create_dir_all(&cache_dir).map_err(|e| format!("cache_dir_failed: {e}"))?;
    let key = fnv1a_hash(&file_cache_signature(&path));
    let out = cache_dir.join(format!("{key}.jpg"));
    if non_empty_file(&out) {
        allow_asset_file(&app, &out)?;
        return Ok(out.to_string_lossy().to_string());
    }
    let ffmpeg = state
        .ffmpeg
        .read()
        .unwrap()
        .as_ref()
        .and_then(|s| s.ffmpeg_path.clone())
        .ok_or_else(|| "error.ffmpeg_missing".to_string())?;
    let _permit = Arc::clone(&state.preview_sem)
        .acquire_owned()
        .await
        .map_err(|_| "preview_canceled".to_string())?;
    if non_empty_file(&out) {
        allow_asset_file(&app, &out)?;
        return Ok(out.to_string_lossy().to_string());
    }
    let cancel = Arc::new(Notify::new());
    extract_frame(&ffmpeg, &path, 0.0, &out, &cancel, Some(240), 6).await?;
    allow_asset_file(&app, &out)?;
    Ok(out.to_string_lossy().to_string())
}

/// Extract the first and middle frames of a video (and of its compressed
/// output when available) so the UI can diff them side by side. Uses a
/// content-aware disk cache (`path|size|mtime`), downscales frames to 1280px
/// max to cap RAM usage, bounds concurrency, and cancels cleanly on close.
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

    // Cancel any previous preview extraction so rapid switching never piles up FFmpeg runs.
    let seq = state.preview_seq.fetch_add(1, Ordering::Relaxed) + 1;
    let cancel = Arc::new(Notify::new());
    {
        let mut slot = state.preview_cancel.lock().unwrap();
        if let Some((_, prev)) = slot.replace((seq, Arc::clone(&cancel))) {
            prev.notify_waiters();
        }
    }

    let result: Result<VideoPreview, String> = async {
        let _permit = Arc::clone(&state.preview_sem)
            .acquire_owned()
            .await
            .map_err(|_| "preview_canceled".to_string())?;

        let cache_dir = app
            .path()
            .app_cache_dir()
            .map_err(|e| format!("cache_dir_failed: {e}"))?
            .join("previews");
        std::fs::create_dir_all(&cache_dir).map_err(|e| format!("cache_dir_failed: {e}"))?;

        let in_key = fnv1a_hash(&file_cache_signature(&input)).to_string();
        let input_first = cache_dir.join(format!("{in_key}-in-first.jpg"));
        let input_middle = cache_dir.join(format!("{in_key}-in-mid.jpg"));
        let meta_cache = cache_dir.join(format!("{in_key}-meta.json"));
        let output_path = output.map(PathBuf::from).filter(|p| p.is_file());
        let out_key = output_path
            .as_ref()
            .map(|p| fnv1a_hash(&file_cache_signature(&p.to_string_lossy())).to_string());

        let (duration_secs, width, height) = if let Ok(raw) = std::fs::read_to_string(&meta_cache) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                (
                    val.get("durationSecs").and_then(|v| v.as_f64()),
                    val.get("width").and_then(|v| v.as_u64()).map(|v| v as u32),
                    val.get("height").and_then(|v| v.as_u64()).map(|v| v as u32),
                )
            } else {
                let media = probe::probe_with_timeout(
                    &ffprobe,
                    Path::new(&input),
                    std::time::Duration::from_secs(20),
                )
                .await
                .map_err(|e| format!("probe_failed: {e}"))?;
                (media.duration_secs, media.width, media.height)
            }
        } else {
            let media = probe::probe_with_timeout(
                &ffprobe,
                Path::new(&input),
                std::time::Duration::from_secs(20),
            )
            .await
            .map_err(|e| format!("probe_failed: {e}"))?;
            let meta_json = serde_json::json!({
                "durationSecs": media.duration_secs,
                "width": media.width,
                "height": media.height,
            });
            let _ = std::fs::write(&meta_cache, meta_json.to_string());
            (media.duration_secs, media.width, media.height)
        };
        let duration = duration_secs.unwrap_or(0.0).max(0.0);
        let middle_at = if duration > 0.1 { duration / 2.0 } else { 0.0 };

        if !non_empty_file(&input_first) {
            extract_frame(&ffmpeg, &input, 0.0, &input_first, &cancel, Some(1280), 4).await?;
        }
        if !non_empty_file(&input_middle) {
            extract_frame(
                &ffmpeg,
                &input,
                middle_at,
                &input_middle,
                &cancel,
                Some(1280),
                4,
            )
            .await?;
        }
        allow_asset_file(&app, &input_first)?;
        allow_asset_file(&app, &input_middle)?;

        let (output_first, output_middle) = match (&output_path, &out_key) {
            (Some(out), Some(ok)) => {
                allow_asset_file(&app, out)?;
                let out_first = cache_dir.join(format!("{ok}-out-first.jpg"));
                let out_middle = cache_dir.join(format!("{ok}-out-mid.jpg"));
                let out_str = out.to_string_lossy().to_string();
                let first_res = if non_empty_file(&out_first) {
                    Ok(())
                } else {
                    extract_frame(&ffmpeg, &out_str, 0.0, &out_first, &cancel, Some(1280), 4).await
                };
                match first_res {
                    Ok(()) => {
                        allow_asset_file(&app, &out_first)?;
                        let mid = if non_empty_file(&out_middle) {
                            Ok(())
                        } else {
                            extract_frame(
                                &ffmpeg,
                                &out_str,
                                middle_at,
                                &out_middle,
                                &cancel,
                                Some(1280),
                                4,
                            )
                            .await
                        };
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
            _ => (None, None),
        };

        Ok(VideoPreview {
            input_first: input_first.to_string_lossy().to_string(),
            input_middle: input_middle.to_string_lossy().to_string(),
            output_first,
            output_middle,
            duration_secs,
            width,
            height,
        })
    }
    .await;

    let mut slot = state.preview_cancel.lock().unwrap();
    if slot.as_ref().is_some_and(|(id, _)| *id == seq) {
        *slot = None;
    }

    result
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
        assert!(matches!(jobs[0].status, JobStatus::Ready));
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
    fn start_jobs_core_marks_importing_job_for_auto_start_without_spawning() {
        let dir = tempfile_dir("start-importing");
        let file = dir.join("clip.mp4");
        std::fs::write(&file, b"v").unwrap();

        let state = test_state();
        let jobs =
            enqueue_core(&state, &[file.to_string_lossy().to_string()], Preset::Web).unwrap();
        let id = jobs[0].id.clone();
        state.jobs.lock().unwrap().get_mut(&id).unwrap().status = JobStatus::Importing;

        let to_start = start_jobs_core(&state, std::slice::from_ref(&id)).unwrap();
        assert!(
            to_start.is_empty(),
            "importing job must not spawn a worker before copy finishes"
        );
        let control = &state.jobs.lock().unwrap()[&id];
        assert!(control.auto_start_after_import);
        assert!(matches!(control.status, JobStatus::Importing));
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
                mode: JobMode::Compress,
                preset: Preset::Telegram,
                target_format: None,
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
            derive_content_display_name("content://media/external/images/media/9876", Some("jpg")),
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
            JobMode::Compress,
            None,
        )
        .expect("named import must enqueue");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].file_name, "VID_20261218.mp4");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extension_kind_and_sniff_support_audio_formats() {
        for ext in [
            "mp3", "m4a", "aac", "ogg", "opus", "flac", "wav", "wma", "ac3", "aiff",
        ] {
            assert!(
                matches!(extension_kind(&format!("/a/b.{ext}")), Some(JobKind::Audio)),
                "ext={ext}"
            );
        }
        assert_eq!(sniff_media_extension(b"fLaC\x00\x00\x00\x22"), Some("flac"));
        assert_eq!(sniff_media_extension(b"ID3\x04\x00\x00"), Some("mp3"));
        assert_eq!(
            sniff_media_extension(b"RIFF\x24\x00\x00\x00WAVEfmt "),
            Some("wav")
        );
        assert_eq!(
            sniff_media_extension(b"OggS\x00\x02\x00\x00\x00\x00OpusHead"),
            Some("opus")
        );
        assert_eq!(
            sniff_media_extension(b"FORM\x00\x00\x00\x00AIFF"),
            Some("aiff")
        );
    }
}
