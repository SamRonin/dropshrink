//! Atomic file-based state sync between the Rust runtime and Android's
//! `CompressionService` foreground service.
//!
//! Because Android destroys `MainActivity` and its WebView when the user swipes
//! the app away from Recents while `CompressionService` keeps the Rust process
//! alive, notifications and auto-save MUST NOT depend on WebView JavaScript.
//! Rust writes atomic JSON snapshots into `app_cache_dir`, and
//! `CompressionService` consumes them independently of the UI lifecycle.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::jobs::{Job, JobKind, JobMode, JobStatus, Preset};

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub const SERVICE_STATE_FILE: &str = "service_state.json";
pub const ANDROID_PREFS_FILE: &str = "android_prefs.json";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub const CANCEL_ALL_FLAG: &str = "cancel_all.flag";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub const PAUSE_TOGGLE_FLAG: &str = "pause_toggle.flag";
pub const QUEUE_RECOVERY_FILE: &str = "queue_recovery.json";
pub const PENDING_SAVES_DIR: &str = "pending_saves";
#[allow(dead_code)]
pub const SAVE_RESULTS_DIR: &str = "save_results";

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStateSnapshot {
    pub lang: String,
    pub paused: bool,
    pub throttle_level: String,
    pub active_count: usize,
    pub done_count: usize,
    pub error_count: usize,
    pub canceled_count: usize,
    pub total_count: usize,
    pub current_file: Option<String>,
    pub current_status: Option<JobStatus>,
    pub current_percent: Option<u32>,
    pub current_eta_secs: Option<u64>,
    pub current_mode: Option<String>,
    pub current_encoder: Option<String>,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidPrefs {
    pub lang: String,
    pub auto_save: bool,
    pub output_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingSaveRequest {
    pub job_id: String,
    pub generation: u64,
    pub cache_path: String,
    pub file_name: String,
    pub tree_uri: String,
}

/// Lightweight persisted entry used to restore interrupted/queued jobs if
/// Android kills the process under extreme memory pressure.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryJobEntry {
    pub input_path: String,
    pub file_name: String,
    pub kind: JobKind,
    pub mode: JobMode,
    pub preset: Preset,
    pub target_format: Option<String>,
}

/// Normalize UI language tags to supported app languages.
pub fn normalize_lang(lang: &str) -> &'static str {
    match lang {
        "en" => "en",
        "ar" => "ar",
        "es" => "es",
        "fr" => "fr",
        "de" => "de",
        "tr" => "tr",
        "ru" => "ru",
        "zh" => "zh",
        _ => "fa",
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn atomic_write_json(path: &Path, json: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", Uuid::new_v4().simple()));
    std::fs::write(&tmp, json.as_bytes())?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn build_snapshot(
    lang: &str,
    jobs: &[Job],
    paused: bool,
    throttle_level: &str,
) -> ServiceStateSnapshot {
    let mut active_count = 0usize;
    let mut done_count = 0usize;
    let mut error_count = 0usize;
    let mut canceled_count = 0usize;
    let mut relevant_total = 0usize;

    let mut current: Option<&Job> = None;
    let priority = |s: JobStatus| -> u8 {
        match s {
            JobStatus::Processing => 5,
            JobStatus::Probing => 4,
            JobStatus::Importing => 3,
            JobStatus::Canceling => 2,
            JobStatus::Queued => 1,
            _ => 0,
        }
    };

    for job in jobs {
        if job.status == JobStatus::Ready {
            continue;
        }
        relevant_total += 1;
        match job.status {
            JobStatus::Done => done_count += 1,
            JobStatus::Error => error_count += 1,
            JobStatus::Canceled => canceled_count += 1,
            JobStatus::Importing
            | JobStatus::Queued
            | JobStatus::Probing
            | JobStatus::Processing
            | JobStatus::Canceling => {
                active_count += 1;
                if current.map_or(true, |c| priority(job.status) > priority(c.status)) {
                    current = Some(job);
                }
            }
            JobStatus::Ready => {}
        }
    }

    let current_percent = current
        .and_then(|j| j.progress)
        .filter(|p| p.is_finite())
        .map(|p| p.clamp(0.0, 100.0).round() as u32);
    let current_mode = current.map(|j| match j.mode {
        JobMode::Compress => "compress".to_string(),
        JobMode::Convert => "convert".to_string(),
    });
    let current_encoder = current
        .and_then(|j| j.metrics.as_ref())
        .and_then(|m| m.encoder_used.clone());

    ServiceStateSnapshot {
        lang: normalize_lang(lang).to_string(),
        paused,
        throttle_level: throttle_level.to_string(),
        active_count,
        done_count,
        error_count,
        canceled_count,
        total_count: relevant_total,
        current_file: current.map(|j| j.file_name.clone()),
        current_status: current.map(|j| j.status),
        current_percent,
        current_eta_secs: current.and_then(|j| j.eta_secs),
        current_mode,
        current_encoder,
        updated_at_ms: now_ms(),
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn write_service_state(
    cache_dir: &Path,
    lang: &str,
    jobs: &[Job],
    paused: bool,
    throttle_level: &str,
) {
    let snap = build_snapshot(lang, jobs, paused, throttle_level);
    if let Ok(json) = serde_json::to_string(&snap) {
        let _ = atomic_write_json(&cache_dir.join(SERVICE_STATE_FILE), &json);
    }
    write_queue_recovery(cache_dir, jobs);
}

/// Persist any unfinished file-backed jobs so Android process death does not
/// silently discard queued work. Cleared automatically when all jobs finish.
pub fn write_queue_recovery(cache_dir: &Path, jobs: &[Job]) {
    let path = cache_dir.join(QUEUE_RECOVERY_FILE);
    let recoverable: Vec<RecoveryJobEntry> = jobs
        .iter()
        .filter(|j| {
            matches!(
                j.status,
                JobStatus::Queued | JobStatus::Probing | JobStatus::Processing | JobStatus::Ready
            ) && !j.input_path.is_empty()
                && Path::new(&j.input_path).is_file()
        })
        .take(200)
        .map(|j| RecoveryJobEntry {
            input_path: j.input_path.clone(),
            file_name: j.file_name.clone(),
            kind: j.kind,
            mode: j.mode,
            preset: j.preset,
            target_format: j.target_format.clone(),
        })
        .collect();
    if recoverable.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else if let Ok(json) = serde_json::to_string(&recoverable) {
        let _ = atomic_write_json(&path, &json);
    }
}

pub fn take_queue_recovery(cache_dir: &Path) -> Vec<RecoveryJobEntry> {
    let path = cache_dir.join(QUEUE_RECOVERY_FILE);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let _ = std::fs::remove_file(&path);
    serde_json::from_str::<Vec<RecoveryJobEntry>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| Path::new(&e.input_path).is_file())
        .collect()
}

pub fn write_android_prefs(
    cache_dir: &Path,
    lang: &str,
    auto_save: bool,
    output_dir: Option<&str>,
) {
    let prefs = AndroidPrefs {
        lang: normalize_lang(lang).to_string(),
        auto_save,
        output_dir: output_dir.map(String::from),
    };
    if let Ok(json) = serde_json::to_string(&prefs) {
        let _ = atomic_write_json(&cache_dir.join(ANDROID_PREFS_FILE), &json);
    }
}

pub fn load_saved_lang(cache_dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(cache_dir.join(ANDROID_PREFS_FILE)).ok()?;
    let prefs: AndroidPrefs = serde_json::from_str(&raw).ok()?;
    match prefs.lang.as_str() {
        "fa" | "en" | "ar" | "es" | "fr" | "de" | "tr" | "ru" | "zh" => Some(prefs.lang),
        _ => None,
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn enqueue_auto_save(
    cache_dir: &Path,
    job_id: &str,
    generation: u64,
    output_path: &Path,
    file_name: &str,
    output_dir: Option<&str>,
) {
    let req = PendingSaveRequest {
        job_id: job_id.to_string(),
        generation,
        cache_path: output_path.to_string_lossy().to_string(),
        file_name: file_name.to_string(),
        tree_uri: output_dir.unwrap_or("").to_string(),
    };
    let dir = cache_dir.join(PENDING_SAVES_DIR);
    let safe_id = crate::proc::sanitize_stem(&format!("{job_id}-{generation}"));
    if let Ok(json) = serde_json::to_string(&req) {
        let _ = atomic_write_json(&dir.join(format!("{safe_id}.json")), &json);
    }
}

/// Remove leftover `.part` / `.part-*` temp files across cache dirs on cold
/// start, and cap preview/thumbnail cache sizes so disk usage stays bounded.
pub fn cleanup_stale_cache(cache_dir: &Path) {
    for sub in ["imports", "outputs", "updates", "previews", "thumbnails"] {
        let dir = cache_dir.join(sub);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut cached: Vec<(SystemTime, PathBuf)> = Vec::new();
        let cap = if sub == "thumbnails" {
            100usize
        } else if sub == "previews" {
            50usize
        } else {
            0usize
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.contains(".part") || name.contains(".tmp-") {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            if cap > 0 && path.is_file() {
                let mtime = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                if mtime
                    .elapsed()
                    .is_ok_and(|age| age.as_secs() > 7 * 24 * 3600)
                {
                    let _ = std::fs::remove_file(&path);
                } else {
                    cached.push((mtime, path));
                }
            }
        }
        if cap > 0 && cached.len() > cap {
            let remove_count = cached.len() - cap;
            cached.sort_by_key(|(m, _)| *m);
            for (_, path) in cached.into_iter().take(remove_count) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_job(id: &str, status: JobStatus, progress: Option<f32>) -> Job {
        Job {
            id: id.to_string(),
            input_path: format!("/tmp/{id}.mp4"),
            output_path: None,
            file_name: format!("{id}.mp4"),
            kind: JobKind::Video,
            mode: JobMode::Compress,
            preset: Preset::Balanced,
            target_format: None,
            input_size: 1000,
            status,
            progress,
            eta_secs: Some(12),
            fps: None,
            kbps: None,
            output_size: None,
            error: None,
            warning: None,
            generation: 0,
            save_status: None,
            metrics: None,
        }
    }

    #[test]
    fn build_snapshot_picks_highest_priority_active_job_and_excludes_ready() {
        let jobs = vec![
            sample_job("ready", JobStatus::Ready, None),
            sample_job("done", JobStatus::Done, Some(100.0)),
            sample_job("queued", JobStatus::Queued, None),
            sample_job("active", JobStatus::Processing, Some(42.6)),
        ];
        let snap = build_snapshot("fa", &jobs, true, "moderate");
        assert_eq!(snap.lang, "fa");
        assert!(snap.paused);
        assert_eq!(snap.throttle_level, "moderate");
        assert_eq!(snap.active_count, 2);
        assert_eq!(snap.done_count, 1);
        assert_eq!(snap.total_count, 3);
        assert_eq!(snap.current_file.as_deref(), Some("active.mp4"));
        assert_eq!(snap.current_percent, Some(43));
    }

    #[test]
    fn prefs_and_service_state_round_trip_atomically() {
        let dir = std::env::temp_dir().join(format!("dropshrink-async-{}-rt", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_android_prefs(&dir, "en", true, Some("content://tree/abc"));
        assert_eq!(load_saved_lang(&dir).as_deref(), Some("en"));
        write_android_prefs(&dir, "ar", true, Some("content://tree/xyz"));
        assert_eq!(load_saved_lang(&dir).as_deref(), Some("ar"));
        let snap_ar = build_snapshot("ar", &[], false, "none");
        assert_eq!(snap_ar.lang, "ar");
        write_service_state(
            &dir,
            "en",
            &[sample_job("a", JobStatus::Processing, Some(10.0))],
            false,
            "none",
        );
        assert!(dir.join(SERVICE_STATE_FILE).is_file());
        enqueue_auto_save(
            &dir,
            "job1",
            2,
            &dir.join("outputs/ds-a.mp4"),
            "ds-a.mp4",
            None,
        );
        assert!(dir.join(PENDING_SAVES_DIR).join("job1-2.json").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_stale_cache_removes_part_and_tmp_files() {
        let dir =
            std::env::temp_dir().join(format!("dropshrink-async-{}-clean", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("imports")).unwrap();
        std::fs::create_dir_all(dir.join("thumbnails")).unwrap();
        std::fs::write(dir.join("imports/a.mp4.part"), b"partial").unwrap();
        std::fs::write(dir.join("imports/b.mp4"), b"keep").unwrap();
        std::fs::write(dir.join("thumbnails/t1.jpg.tmp-1"), b"partial").unwrap();
        std::fs::write(dir.join("thumbnails/t1.jpg"), b"ok").unwrap();
        cleanup_stale_cache(&dir);
        assert!(!dir.join("imports/a.mp4.part").exists());
        assert!(dir.join("imports/b.mp4").exists());
        assert!(!dir.join("thumbnails/t1.jpg.tmp-1").exists());
        assert!(dir.join("thumbnails/t1.jpg").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn queue_recovery_round_trips_existing_files_and_clears_on_read() {
        let dir =
            std::env::temp_dir().join(format!("dropshrink-async-{}-recover", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clip.mp4");
        std::fs::write(&file, b"v").unwrap();
        let mut job = sample_job("j1", JobStatus::Queued, None);
        job.input_path = file.to_string_lossy().to_string();
        write_queue_recovery(&dir, &[job]);
        let recovered = take_queue_recovery(&dir);
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].input_path, file.to_string_lossy());
        assert!(take_queue_recovery(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
