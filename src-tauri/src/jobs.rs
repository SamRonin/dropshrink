use serde::{Deserialize, Serialize};

/// Operation mode: compress (reduce size with size guard) or convert (change format/container).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum JobMode {
    #[default]
    Compress,
    Convert,
}

/// Compression preset chosen in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    Telegram,
    Web,
    Balanced,
    High,
    Extreme,
    Lossless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobKind {
    Video,
    Image,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    /// Android `content://` URI is currently streaming into app cache.
    Importing,
    /// Validated and waiting in the queue for the user to click Start.
    Ready,
    Queued,
    Probing,
    Processing,
    /// A cancel was requested but the attempt has not fully stopped yet: a
    /// probe/encode process may still be running and cleanup is pending.
    /// Display-only state — the attempt ends with `Canceled` once the worker
    /// really stopped and cleaned up.
    Canceling,
    Done,
    Error,
    Canceled,
}

impl JobStatus {
    /// Terminal states end a job's lifecycle; non-terminal updates arriving
    /// afterwards are ignored so late events cannot un-finish a job.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            JobStatus::Done | JobStatus::Error | JobStatus::Canceled
        )
    }
}

/// Measured per-stage timing and encoder diagnostics for performance budgets.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StageMetrics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub import_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probe_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encode_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoder_used: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hw_fallback_reason: Option<String>,
}

/// A queue item as seen by the frontend. Mirrors `Job` in `src/types.ts`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub input_path: String,
    pub output_path: Option<String>,
    pub file_name: String,
    pub kind: JobKind,
    pub mode: JobMode,
    pub preset: Preset,
    pub target_format: Option<String>,
    pub input_size: u64,
    pub status: JobStatus,
    pub progress: Option<f32>,
    pub eta_secs: Option<u64>,
    pub fps: Option<f32>,
    pub kbps: Option<u64>,
    pub output_size: Option<u64>,
    pub error: Option<String>,
    /// Non-fatal note for the UI (e.g. "fell back to CPU", "output removed").
    /// An i18n `warning.*` key.
    pub warning: Option<String>,
    /// Attempt counter of the job; bumped on every retry. The frontend drops
    /// events whose generation is older than the one it knows.
    pub generation: u64,
    /// Optional Android auto-save outcome: `"saving"` | `"saved"` | `"error"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_status: Option<String>,
    /// Optional stage timings & encoder info for benchmarking / transparency.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<StageMetrics>,
}

/// Live update emitted on the `job-update` channel. `None` fields are skipped
/// so the frontend can distinguish "no change" (absent) from "clear" (`null`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobUpdate {
    pub id: String,
    /// Generation this update belongs to. Always stamped by the backend's
    /// central update gate; the frontend rejects older generations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<JobStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Option<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta_secs: Option<Option<u64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<Option<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kbps: Option<Option<u64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_size: Option<Option<u64>>,
    /// `Some(None)` serializes to `null` → the frontend clears a previous warning.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<Option<String>>,
    /// `Some(None)` serializes to `null` → the frontend clears a previous error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_status: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<Option<StageMetrics>>,
}

impl JobUpdate {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            generation: None,
            status: None,
            progress: None,
            eta_secs: None,
            fps: None,
            kbps: None,
            input_size: None,
            output_path: None,
            output_size: None,
            warning: None,
            error: None,
            save_status: None,
            metrics: None,
        }
    }
}
