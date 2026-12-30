use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use tauri::Manager;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebCodec {
    H264,
    H265,
    Vp9,
    Vp8,
    Av1,
    Mpeg4,
}

/// Preferred audio codec for audio compression / extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AudioCodec {
    #[default]
    Auto,
    Aac,
    Mp3,
    Opus,
    Vorbis,
    Flac,
}

/// Colour theme. `System` follows the operating system's light/dark setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

/// Output quality control strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum QualityMode {
    /// Use the selected preset's tuned defaults.
    #[default]
    Preset,
    /// User-chosen quality percentage (1..=100, mapped to CRF / q:v).
    Quality,
    /// Approximate target output size in MB (video bitrate calculation).
    TargetSize,
}

/// Persisted user preferences. Mirrors `AppSettings` in `src/types.ts`.
/// The container-level `default` keeps old settings files forward-compatible:
/// missing fields are filled in from `Settings::default()` on load.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub max_concurrent: u32,
    pub web_codec: WebCodec,
    pub audio_codec: AudioCodec,
    /// Automatically save compressed output into the DropShrink folder
    /// (or `output_dir` when set). When `false`, output stays in cache until
    /// the user manually clicks Save.
    pub auto_save: bool,
    pub output_dir: Option<String>,
    pub strip_metadata: bool,
    /// Encode with a hardware encoder when one is detected and working.
    pub hw_accel: bool,
    /// Optional user-provided directory that contains `ffmpeg`/`ffprobe`.
    /// Lowest lookup priority (sidecar → PATH → common → custom).
    #[serde(rename = "ffmpegDir", alias = "customFfmpegDir")]
    pub custom_ffmpeg_dir: Option<String>,
    /// Interface colour theme. Missing in older settings files → `Dark`.
    pub theme: ThemeMode,
    /// Quality control mode (`preset`, `quality`, or `targetsize`).
    pub quality_mode: QualityMode,
    /// Output quality percentage (1..=100) used when `quality_mode == Quality`.
    pub quality: u32,
    /// Approximate target file size in MB used when `quality_mode == TargetSize`.
    pub target_size_mb: Option<f32>,
    /// Optional custom output width (pixels, even). `None` keeps preset cap.
    pub resize_width: Option<u32>,
    /// Optional custom output height (pixels, even). `None` keeps preset cap.
    pub resize_height: Option<u32>,
    /// Preserve original aspect ratio when resizing.
    pub keep_aspect: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let default_concurrent = if cfg!(target_os = "android") {
            1
        } else {
            (cores / 2).clamp(1, 8) as u32
        };
        Self {
            max_concurrent: default_concurrent,
            web_codec: WebCodec::H264,
            audio_codec: AudioCodec::Auto,
            auto_save: true,
            output_dir: None,
            strip_metadata: true,
            hw_accel: true,
            custom_ffmpeg_dir: None,
            theme: ThemeMode::Dark,
            quality_mode: QualityMode::Preset,
            quality: 70,
            target_size_mb: None,
            resize_width: None,
            resize_height: None,
            keep_aspect: true,
        }
    }
}

impl Settings {
    /// Clamp user-editable fields into their allowed ranges. Keeps settings
    /// written by other versions readable: e.g. a stored `maxConcurrent: 16`
    /// (accepted by old backend paths) is clamped to the UI/backend-wide
    /// maximum instead of producing an out-of-range value.
    pub fn sanitized(mut self) -> Self {
        self.max_concurrent = self
            .max_concurrent
            .clamp(1, crate::state::MAX_CONCURRENT_SLOTS);
        self.quality = self.quality.clamp(1, 100);
        self.target_size_mb = self
            .target_size_mb
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.clamp(0.1, 10_000.0));
        self.resize_width = self.resize_width.filter(|&v| v > 0).map(|v| {
            let clamped = v.clamp(16, 8192);
            clamped - (clamped % 2)
        });
        self.resize_height = self.resize_height.filter(|&v| v > 0).map(|v| {
            let clamped = v.clamp(16, 8192);
            clamped - (clamped % 2)
        });
        self.output_dir = self
            .output_dir
            .filter(|d| !d.contains('\0') && !d.trim().is_empty());
        self.custom_ffmpeg_dir = self
            .custom_ffmpeg_dir
            .filter(|d| !d.contains('\0') && !d.trim().is_empty());
        self
    }
}

#[cfg(not(target_os = "android"))]
fn dir_is_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(
        ".dropshrink-write-test-{}",
        Uuid::new_v4().simple()
    ));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Resolve the default `DropShrink` output folder for the current OS:
/// - Desktop: `<install_dir>/DropShrink` when writable (e.g. portable or
///   per-user installs), falling back cleanly to `<Downloads>/DropShrink`
///   (or Documents/Home) when the install directory is read-only.
/// - Android: logical label `Download/DropShrink` (saved via MediaStore so
///   no legacy storage permission is needed on Android 10+).
pub fn resolve_default_output_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> PathBuf {
    #[cfg(target_os = "android")]
    {
        let _ = app;
        PathBuf::from("Download/DropShrink")
    }
    #[cfg(not(target_os = "android"))]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                // Skip AppImage read-only squashfs mount and macOS .app bundle internals.
                let parent_str = parent.to_string_lossy();
                let inside_bundle =
                    cfg!(target_os = "macos") && parent_str.contains(".app/Contents/MacOS");
                let inside_appimage = std::env::var_os("APPIMAGE").is_some();
                if !inside_bundle && !inside_appimage {
                    let candidate = parent.join("DropShrink");
                    if dir_is_writable(&candidate) {
                        return candidate;
                    }
                }
            }
        }
        if let Ok(downloads) = app.path().download_dir() {
            return downloads.join("DropShrink");
        }
        if let Ok(docs) = app.path().document_dir() {
            return docs.join("DropShrink");
        }
        if let Ok(home) = app.path().home_dir() {
            return home.join("DropShrink");
        }
        PathBuf::from("DropShrink")
    }
}

/// Directory used when `auto_save == false` (or as staging before Android
/// MediaStore export).
pub fn staging_output_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> PathBuf {
    app.path()
        .app_cache_dir()
        .map(|d| d.join("outputs"))
        .unwrap_or_else(|_| std::env::temp_dir().join("dropshrink-outputs"))
}

pub fn settings_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("settings.json"))
}

/// Deterministic backup file path (`<settings_path>.bak`) used by the Windows
/// backup-swap fallback and inspected on startup for crash recovery.
pub(crate) fn backup_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".bak");
    PathBuf::from(os)
}

fn clear_readonly(path: &Path) {
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
}

fn cleanup_stale_temps(parent: &Path, file_name: &str) {
    let prefix = format!("{file_name}.tmp-");
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        if let Some(name) = entry.file_name().to_str() {
            if name.starts_with(&prefix) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Load settings from `path`, recovering from `settings.json.bak` if a previous
/// Windows backup-swap replacement was interrupted mid-flight by a crash or
/// power loss, and cleaning up any leftover temporary files.
pub fn load_from_path(path: &Path) -> Settings {
    let bak = backup_path(path);
    if let Some(parent) = path.parent() {
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            cleanup_stale_temps(parent, name);
        }
    }
    if !path.exists() && bak.exists() {
        let _ = std::fs::rename(&bak, path);
    }
    if let Ok(text) = std::fs::read_to_string(path) {
        if let Ok(parsed) = serde_json::from_str::<Settings>(&text) {
            if bak.exists() {
                clear_readonly(&bak);
                let _ = std::fs::remove_file(&bak);
            }
            return parsed.sanitized();
        }
    }
    if let Ok(text) = std::fs::read_to_string(&bak) {
        if let Ok(parsed) = serde_json::from_str::<Settings>(&text) {
            let _ = std::fs::rename(&bak, path);
            return parsed.sanitized();
        }
    }
    Settings::default()
}

pub fn load(app: &tauri::AppHandle) -> Settings {
    let Some(path) = settings_path(app) else {
        return Settings::default();
    };
    load_from_path(&path)
}

/// Replace `dest` with `tmp` using a deterministic `.bak` file so that:
/// - if moving `tmp` into place fails, `dest` is immediately restored, and
/// - if the process crashes between moving `dest` to `.bak` and moving `tmp` to
///   `dest`, `load_from_path` recovers `.bak` on the next launch.
#[cfg(any(windows, test))]
pub(crate) fn replace_with_backup(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    let bak = backup_path(dest);
    if bak.exists() {
        clear_readonly(&bak);
        let _ = std::fs::remove_file(&bak);
    }
    if dest.exists() {
        std::fs::rename(dest, &bak)?;
        match std::fs::rename(tmp, dest) {
            Ok(()) => {
                clear_readonly(&bak);
                let _ = std::fs::remove_file(&bak);
                Ok(())
            }
            Err(err) => {
                let _ = std::fs::rename(&bak, dest);
                Err(err)
            }
        }
    } else {
        std::fs::rename(tmp, dest)
    }
}

/// Replace `dest` with `tmp` atomically where supported, falling back to
/// `replace_with_backup` on Windows when `std::fs::rename` refuses to overwrite
/// an existing destination file (e.g. read-only destination attribute).
fn replace_settings_file(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    match std::fs::rename(tmp, dest) {
        Ok(()) => Ok(()),
        #[cfg(windows)]
        Err(_first_err) if dest.exists() => replace_with_backup(tmp, dest),
        Err(err) => Err(err),
    }
}

/// Persist settings atomically (write to a unique temp file next to the target,
/// then replace it under a process-wide lock) and report every filesystem error
/// to the caller — a failed save must reach the UI as an error, never be
/// swallowed.
pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    static SAVE_SEQ: AtomicU64 = AtomicU64::new(0);
    static REPLACE_LOCK: Mutex<()> = Mutex::new(());

    let parent = path
        .parent()
        .ok_or_else(|| "settings_dir_failed: settings path has no parent".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("settings_dir_failed: {e}"))?;
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("settings_serialize_failed: {e}"))?;
    let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("settings.json");
    let tmp = parent.join(format!(
        "{file_name}.tmp-{}-{seq}-{}",
        std::process::id(),
        Uuid::new_v4().simple()
    ));
    std::fs::write(&tmp, json).map_err(|e| format!("settings_write_failed: {e}"))?;

    let _guard = REPLACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    replace_settings_file(&tmp, path).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        format!("settings_write_failed: {err}")
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_uses_camel_case_keys() {
        let settings = Settings::default();
        let json = serde_json::to_value(&settings).unwrap();
        let obj = json.as_object().unwrap();
        for key in [
            "maxConcurrent",
            "webCodec",
            "audioCodec",
            "autoSave",
            "outputDir",
            "stripMetadata",
            "hwAccel",
            "ffmpegDir",
            "theme",
            "qualityMode",
            "quality",
            "targetSizeMb",
            "resizeWidth",
            "resizeHeight",
            "keepAspect",
        ] {
            assert!(obj.contains_key(key), "missing camelCase key: {key}");
        }
        let roundtrip: Settings = serde_json::from_value(json).unwrap();
        assert_eq!(roundtrip.max_concurrent, settings.max_concurrent);
        assert!(matches!(roundtrip.web_codec, WebCodec::H264));

        // Legacy `customFfmpegDir` key remains readable via serde alias.
        let legacy: Settings =
            serde_json::from_str(r#"{"customFfmpegDir": "/opt/ffmpeg"}"#).unwrap();
        assert_eq!(legacy.custom_ffmpeg_dir.as_deref(), Some("/opt/ffmpeg"));
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        // Settings files written by older versions may miss newer fields.
        let legacy = r#"{"maxConcurrent": 3}"#;
        let settings: Settings = serde_json::from_str(legacy).unwrap();
        assert_eq!(settings.max_concurrent, 3);
        assert!(settings.strip_metadata);
        assert!(settings.hw_accel);
        assert!(settings.output_dir.is_none());
        assert!(matches!(settings.theme, ThemeMode::Dark));
    }

    #[test]
    fn sanitized_clamps_out_of_range_concurrency() {
        fn with_concurrent(n: u32) -> Settings {
            Settings {
                max_concurrent: n,
                ..Default::default()
            }
        }
        assert_eq!(with_concurrent(16).sanitized().max_concurrent, 8);
        assert_eq!(with_concurrent(0).sanitized().max_concurrent, 1);
        assert_eq!(with_concurrent(5).sanitized().max_concurrent, 5);
    }

    #[test]
    fn serde_rejects_unknown_enum_values() {
        assert!(serde_json::from_str::<Settings>(r#"{"webCodec": "unknown_codec"}"#).is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"audioCodec": "unknown_audio"}"#).is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"theme": "blue"}"#).is_err());
        assert!(serde_json::from_str::<WebCodec>(r#""vp9""#).is_ok());
        assert!(serde_json::from_str::<WebCodec>(r#""av1""#).is_ok());
        assert!(serde_json::from_str::<WebCodec>(r#""h265""#).is_ok());
        assert!(serde_json::from_str::<AudioCodec>(r#""opus""#).is_ok());
        assert!(serde_json::from_str::<ThemeMode>(r#""system""#).is_ok());
    }

    #[test]
    fn save_persists_and_round_trips() {
        let dir =
            std::env::temp_dir().join(format!("dropshrink-settings-{}-ok", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("nested").join("settings.json");

        let settings = Settings {
            max_concurrent: 4,
            ..Default::default()
        };
        save(&path, &settings).expect("save into a creatable directory must succeed");
        let loaded: Settings =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(loaded.max_concurrent, 4);
        // Overwriting an existing file and saving concurrently from multiple
        // threads must never collide on temp files or corrupt the target.
        std::thread::scope(|scope| {
            for idx in 1..=8u32 {
                let p = path.clone();
                scope.spawn(move || {
                    let s = Settings {
                        max_concurrent: idx,
                        ..Default::default()
                    };
                    save(&p, &s).expect("concurrent save must succeed");
                });
            }
        });
        let final_loaded: Settings =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!((1..=8).contains(&final_loaded.max_concurrent));
        let parent = path.parent().unwrap();
        assert_eq!(std::fs::read_dir(parent).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_with_backup_overwrites_existing_and_restores_on_failure() {
        let dir =
            std::env::temp_dir().join(format!("dropshrink-settings-{}-bak", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let dest = dir.join("settings.json");
        let bak = backup_path(&dest);
        std::fs::write(&dest, r#"{"maxConcurrent": 2}"#).unwrap();

        let tmp = dir.join("settings.json.tmp-ok");
        std::fs::write(&tmp, r#"{"maxConcurrent": 6}"#).unwrap();
        replace_with_backup(&tmp, &dest).expect("backup replacement must succeed");
        assert_eq!(load_from_path(&dest).max_concurrent, 6);
        assert!(!bak.exists(), "backup file must be cleaned up on success");
        assert!(!tmp.exists(), "temp file must be moved into place");

        // When moving `tmp` fails (e.g. missing temp file), `dest` must be
        // restored immediately from `.bak`.
        let missing_tmp = dir.join("settings.json.tmp-missing");
        assert!(replace_with_backup(&missing_tmp, &dest).is_err());
        assert!(dest.is_file(), "original settings file must be restored");
        assert_eq!(load_from_path(&dest).max_concurrent, 6);
        assert!(!bak.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_from_path_recovers_backup_and_cleans_temps_after_interrupted_save() {
        let dir =
            std::env::temp_dir().join(format!("dropshrink-settings-{}-crash", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let dest = dir.join("settings.json");
        let bak = backup_path(&dest);
        let orphan_tmp = dir.join("settings.json.tmp-9999-0-deadbeef");

        // Simulate a crash right after `rename(dest, bak)` and before `rename(tmp, dest)`.
        std::fs::write(&bak, r#"{"maxConcurrent": 7, "stripMetadata": false}"#).unwrap();
        std::fs::write(&orphan_tmp, r#"{"maxConcurrent": 3"#).unwrap();

        let recovered = load_from_path(&dest);
        assert_eq!(recovered.max_concurrent, 7);
        assert!(!recovered.strip_metadata);
        assert!(
            dest.is_file(),
            "backup must be promoted back to settings.json"
        );
        assert!(!bak.exists(), "backup file must not remain behind");
        assert!(!orphan_tmp.exists(), "stale temp files must be cleaned up");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn save_replaces_readonly_existing_destination_on_windows() {
        let dir =
            std::env::temp_dir().join(format!("dropshrink-settings-{}-winro", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let path = dir.join("settings.json");
        save(
            &path,
            &Settings {
                max_concurrent: 2,
                ..Default::default()
            },
        )
        .unwrap();

        // Mark `settings.json` read-only so `std::fs::rename(tmp, &path)` fails
        // on Windows with `PermissionDenied`, forcing the `replace_with_backup`
        // fallback path to run on real Windows NTFS.
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms).unwrap();

        save(
            &path,
            &Settings {
                max_concurrent: 5,
                ..Default::default()
            },
        )
        .expect("Windows backup-swap fallback must replace a read-only target");

        assert_eq!(load_from_path(&path).max_concurrent, 5);
        assert!(!backup_path(&path).exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_reports_directory_creation_failures() {
        // A *file* sits where the settings directory should be created, so
        // create_dir_all cannot succeed — the error must surface, not vanish.
        let dir =
            std::env::temp_dir().join(format!("dropshrink-settings-{}-fail", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let blocker = dir.join("nested");
        std::fs::write(&blocker, b"not a directory").unwrap();
        let path = blocker.join("settings.json");

        let err =
            save(&path, &Settings::default()).expect_err("saving through a file path must fail");
        assert!(
            err.starts_with("settings_dir_failed") || err.starts_with("settings_write_failed"),
            "got: {err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn save_reports_write_failures() {
        use std::os::unix::fs::PermissionsExt;
        let dir =
            std::env::temp_dir().join(format!("dropshrink-settings-{}-ro", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        // Read-only parent → the temp-file write fails.
        let mut permissions = std::fs::metadata(&dir).unwrap().permissions();
        permissions.set_mode(0o555);
        std::fs::set_permissions(&dir, permissions).unwrap();

        let result = save(&path, &Settings::default());
        // Restore permissions first so the temp dir can be removed.
        let mut permissions = std::fs::metadata(&dir).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&dir, permissions).unwrap();

        let err = result.expect_err("saving into a read-only directory must fail");
        assert!(
            err.starts_with("settings_dir_failed") || err.starts_with("settings_write_failed"),
            "got: {err}"
        );
        assert!(
            !path.exists(),
            "nothing may be written without verification"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
