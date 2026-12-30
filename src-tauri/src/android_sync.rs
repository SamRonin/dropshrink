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

use crate::jobs::{Job, JobStatus};

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub const SERVICE_STATE_FILE: &str = "service_state.json";
pub const ANDROID_PREFS_FILE: &str = "android_prefs.json";
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub const CANCEL_ALL_FLAG: &str = "cancel_all.flag";
pub const PENDING_SAVES_DIR: &str = "pending_saves";
#[allow(dead_code)]
pub const SAVE_RESULTS_DIR: &str = "save_results";

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStateSnapshot {
    pub lang: String,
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
pub fn build_snapshot(lang: &str, jobs: &[Job]) -> ServiceStateSnapshot {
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
        crate::jobs::JobMode::Compress => "compress".to_string(),
        crate::jobs::JobMode::Convert => "convert".to_string(),
    });

    ServiceStateSnapshot {
        lang: if lang == "en" {
            "en".to_string()
        } else {
            "fa".to_string()
        },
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
        updated_at_ms: now_ms(),
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn write_service_state(cache_dir: &Path, lang: &str, jobs: &[Job]) {
    let snap = build_snapshot(lang, jobs);
    if let Ok(json) = serde_json::to_string(&snap) {
        let _ = atomic_write_json(&cache_dir.join(SERVICE_STATE_FILE), &json);
    }
}

pub fn write_android_prefs(
    cache_dir: &Path,
    lang: &str,
    auto_save: bool,
    output_dir: Option<&str>,
) {
    let prefs = AndroidPrefs {
        lang: if lang == "en" {
            "en".to_string()
        } else {
            "fa".to_string()
        },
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
        "fa" | "en" => Some(prefs.lang),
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
/// start, and cap preview frame cache size so disk usage stays bounded.
pub fn cleanup_stale_cache(cache_dir: &Path) {
    for sub in ["imports", "outputs", "updates", "previews"] {
        let dir = cache_dir.join(sub);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut previews: Vec<(SystemTime, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.contains(".part") || name.contains(".tmp-") {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            if sub == "previews" && path.is_file() {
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
                    previews.push((mtime, path));
                }
            }
        }
        // Keep at most the 50 newest preview frames.
        if previews.len() > 50 {
            let remove_count = previews.len() - 50;
            previews.sort_by_key(|(m, _)| *m);
            for (_, path) in previews.into_iter().take(remove_count) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::{JobKind, JobMode, Preset};

    fn sample_job(id: &str, status: JobStatus, progress: Option<f32>) -> Job {
        Job {
            id: id.to_string(),
            input_path: format!("/tmp/{id}.mp4"),
            output_path: None,
            file_name: format!("{id}.mp4"),
            kind: JobKind::Video,
            mode: JobMode::Compress,
            preset: Preset::Telegram,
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
        let snap = build_snapshot("fa", &jobs);
        assert_eq!(snap.lang, "fa");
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
        write_service_state(
            &dir,
            "en",
            &[sample_job("a", JobStatus::Processing, Some(10.0))],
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
        std::fs::write(dir.join("imports/a.mp4.part"), b"partial").unwrap();
        std::fs::write(dir.join("imports/b.mp4"), b"keep").unwrap();
        cleanup_stale_cache(&dir);
        assert!(!dir.join("imports/a.mp4.part").exists());
        assert!(dir.join("imports/b.mp4").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
