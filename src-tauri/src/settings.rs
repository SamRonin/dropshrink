use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use tauri::Manager;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebCodec {
    H264,
    Vp9,
}

/// Colour theme. `System` follows the operating system's light/dark setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

/// Persisted user preferences. Mirrors `AppSettings` in `src/types.ts`.
/// The container-level `default` keeps old settings files forward-compatible:
/// missing fields are filled in from `Settings::default()` on load.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub max_concurrent: u32,
    pub web_codec: WebCodec,
    pub output_dir: Option<String>,
    pub strip_metadata: bool,
    /// Encode with a hardware encoder when one is detected and working.
    pub hw_accel: bool,
    /// Optional user-provided directory that contains `ffmpeg`/`ffprobe`.
    /// Lowest lookup priority (sidecar → PATH → common → custom).
    pub custom_ffmpeg_dir: Option<String>,
    /// Interface colour theme. Missing in older settings files → `Dark`.
    pub theme: ThemeMode,
}

impl Default for Settings {
    fn default() -> Self {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        Self {
            max_concurrent: (cores / 2).clamp(1, 8) as u32,
            web_codec: WebCodec::H264,
            output_dir: None,
            strip_metadata: true,
            hw_accel: true,
            custom_ffmpeg_dir: None,
            theme: ThemeMode::Dark,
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
        self
    }
}

pub fn settings_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("settings.json"))
}

pub fn load(app: &tauri::AppHandle) -> Settings {
    let Some(path) = settings_path(app) else {
        return Settings::default();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .map(Settings::sanitized)
        .unwrap_or_default()
}

pub fn save(path: &PathBuf, settings: &Settings) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, json);
    }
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
            "outputDir",
            "stripMetadata",
            "hwAccel",
            "customFfmpegDir",
            "theme",
        ] {
            assert!(obj.contains_key(key), "missing camelCase key: {key}");
        }
        let roundtrip: Settings = serde_json::from_value(json).unwrap();
        assert_eq!(roundtrip.max_concurrent, settings.max_concurrent);
        assert!(matches!(roundtrip.web_codec, WebCodec::H264));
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
        assert!(serde_json::from_str::<Settings>(r#"{"webCodec": "av1"}"#).is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"theme": "blue"}"#).is_err());
        assert!(serde_json::from_str::<WebCodec>(r#""vp9""#).is_ok());
        assert!(serde_json::from_str::<ThemeMode>(r#""system""#).is_ok());
    }
}
