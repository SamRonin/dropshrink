use serde_json::Value;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Notify;

use crate::proc::{read_bounded, run_with_timeout, tokio_command, KILL_WAIT_TIMEOUT};
use crate::runner::PROBE_CANCELED;
use crate::state::AppState;

/// Hard upper bound for a single `ffprobe` call so corrupt or stalled files
/// can never hang job preparation or Preview & Compare.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_PROBE_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

/// Metadata extracted with ffprobe; drives scaling caps, audio settings, and progress math.
#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f32>,
    pub has_audio: bool,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
}

fn parse_rational(raw: &str) -> Option<f32> {
    let mut parts = raw.split('/');
    let num: f32 = parts.next()?.trim().parse().ok()?;
    let den: f32 = match parts.next() {
        Some(d) => d.trim().parse().ok()?,
        None => 1.0,
    };
    if den == 0.0 || !num.is_finite() || num <= 0.0 {
        return None;
    }
    Some(num / den)
}

#[cfg(test)]
pub async fn probe(ffprobe_path: &str, input: &Path) -> Result<MediaInfo, String> {
    probe_with_timeout(ffprobe_path, input, PROBE_TIMEOUT).await
}

pub async fn probe_with_timeout(
    ffprobe_path: &str,
    input: &Path,
    timeout: Duration,
) -> Result<MediaInfo, String> {
    let mut cmd = tokio_command(ffprobe_path);
    cmd.args([
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
    ])
    .arg(input);

    let output = run_with_timeout(&mut cmd, timeout, MAX_PROBE_OUTPUT_BYTES)
        .await
        .map_err(|e| match e {
            crate::proc::RunError::Timeout => "probe_timeout".to_string(),
            other => format!("probe_spawn_failed: {other}"),
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr.lines().last().unwrap_or("unknown error").trim();
        return Err(format!("probe_failed: {last}"));
    }

    let json: Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("probe_parse_failed: {e}"))?;

    parse_media_info(json)
}

/// Cancellable, timeout-bounded probe: registers the job's kill switch while
/// ffprobe runs, so `cancel_job` stops the process promptly and a wedged file
/// cannot hang probing indefinitely.
pub async fn probe_cancellable(
    state: &AppState,
    id: &str,
    ffprobe_path: &str,
    input: &Path,
) -> Result<MediaInfo, String> {
    probe_cancellable_with_timeout(state, id, ffprobe_path, input, PROBE_TIMEOUT).await
}

pub async fn probe_cancellable_with_timeout(
    state: &AppState,
    id: &str,
    ffprobe_path: &str,
    input: &Path,
    timeout: Duration,
) -> Result<MediaInfo, String> {
    let mut child = match tokio_command(ffprobe_path)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(input)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(err) => return Err(format!("probe_spawn_failed: {err}")),
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let kill_switch = Arc::new(Notify::new());
    {
        let mut jobs = state.jobs.lock().unwrap();
        if let Some(control) = jobs.get_mut(id) {
            let canceled = control.cancel.load(Ordering::SeqCst);
            control.kill = Some(Arc::clone(&kill_switch));
            if canceled {
                kill_switch.notify_one();
            }
        }
    }

    let stdout_task = tokio::spawn(async move {
        match stdout {
            Some(r) => read_bounded(r, MAX_PROBE_OUTPUT_BYTES).await,
            None => Vec::new(),
        }
    });
    let stderr_task = tokio::spawn(async move {
        match stderr {
            Some(r) => read_bounded(r, 256 * 1024).await,
            None => Vec::new(),
        }
    });

    let result = tokio::select! {
        status = child.wait() => {
            match status {
                Ok(s) if s.success() => {
                    let out = tokio::time::timeout(Duration::from_secs(2), stdout_task)
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .unwrap_or_default();
                    stderr_task.abort();
                    let json: Value = serde_json::from_slice(&out)
                        .map_err(|e| format!("probe_parse_failed: {e}"))?;
                    parse_media_info(json)
                }
                Ok(s) => {
                    stdout_task.abort();
                    let err_bytes = tokio::time::timeout(Duration::from_secs(2), stderr_task)
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .unwrap_or_default();
                    let stderr_text = String::from_utf8_lossy(&err_bytes);
                    let detail = stderr_text.lines().last().unwrap_or("").trim();
                    let code = s
                        .code()
                        .map_or_else(|| "unknown".to_string(), |c| c.to_string());
                    if detail.is_empty() {
                        Err(format!("probe_failed: exit code {code}"))
                    } else {
                        Err(format!("probe_failed (exit {code}): {detail}"))
                    }
                }
                Err(e) => {
                    stdout_task.abort();
                    stderr_task.abort();
                    Err(format!("probe_wait_failed: {e}"))
                }
            }
        }
        _ = tokio::time::sleep(timeout) => {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(KILL_WAIT_TIMEOUT, child.wait()).await;
            stdout_task.abort();
            stderr_task.abort();
            Err("probe_timeout".to_string())
        }
        _ = kill_switch.notified() => {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(KILL_WAIT_TIMEOUT, child.wait()).await;
            stdout_task.abort();
            stderr_task.abort();
            Err(PROBE_CANCELED.to_string())
        }
    };

    {
        let mut jobs = state.jobs.lock().unwrap();
        if let Some(control) = jobs.get_mut(id) {
            control.kill = None;
        }
    }

    result
}

fn parse_media_info(json: Value) -> Result<MediaInfo, String> {
    let mut info = MediaInfo {
        duration_secs: None,
        width: None,
        height: None,
        fps: None,
        has_audio: false,
        video_codec: None,
        audio_codec: None,
        sample_rate: None,
        channels: None,
    };

    if let Some(duration) = json
        .pointer("/format/duration")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d >= 0.0)
    {
        info.duration_secs = Some(duration);
    }

    if let Some(streams) = json.get("streams").and_then(|v| v.as_array()) {
        for stream in streams {
            match stream.get("codec_type").and_then(|v| v.as_str()) {
                Some("video") => {
                    if info.video_codec.is_none() {
                        info.video_codec = stream
                            .get("codec_name")
                            .and_then(|v| v.as_str())
                            .map(String::from);
                        info.width = stream
                            .get("width")
                            .and_then(|v| v.as_u64())
                            .map(|v| v as u32);
                        info.height = stream
                            .get("height")
                            .and_then(|v| v.as_u64())
                            .map(|v| v as u32);
                        info.fps = stream
                            .get("avg_frame_rate")
                            .and_then(|v| v.as_str())
                            .and_then(parse_rational)
                            .or_else(|| {
                                stream
                                    .get("r_frame_rate")
                                    .and_then(|v| v.as_str())
                                    .and_then(parse_rational)
                            });
                    }
                }
                Some("audio") => {
                    info.has_audio = true;
                    if info.audio_codec.is_none() {
                        info.audio_codec = stream
                            .get("codec_name")
                            .and_then(|v| v.as_str())
                            .map(String::from);
                        info.sample_rate = stream
                            .get("sample_rate")
                            .and_then(|v| v.as_str())
                            .and_then(|s| s.parse::<u32>().ok());
                        info.channels = stream
                            .get("channels")
                            .and_then(|v| v.as_u64())
                            .map(|v| v as u32);
                    }
                }
                _ => {}
            }
        }
    }

    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rational_handles_valid_and_invalid_inputs() {
        assert_eq!(parse_rational("30/1"), Some(30.0));
        assert_eq!(parse_rational("25"), Some(25.0));
        assert!(parse_rational("0/0").is_none());
        assert!(parse_rational("30/0").is_none());
        assert!(parse_rational("-10/1").is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn probe_cancellable_rejects_nonzero_exit_even_with_valid_json() {
        use std::os::unix::fs::PermissionsExt;

        use crate::jobs::{JobKind, JobMode, Preset};
        use crate::settings::Settings;
        use crate::state::{JobControl, JobSpec};

        let dir =
            std::env::temp_dir().join(format!("dropshrink-probe-{}-nonzero", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let fake = dir.join("fake-ffprobe-fail.sh");
        std::fs::write(
            &fake,
            "#!/bin/bash\nprintf '%s' '{\"format\":{\"duration\":\"5.0\"},\"streams\":[]}'\nprintf 'corrupt container\\n' >&2\nexit 1\n",
        )
        .unwrap();
        let mut perms = std::fs::metadata(&fake).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&fake, perms).unwrap();

        let input = dir.join("bad.mp4");
        std::fs::write(&input, b"bad").unwrap();

        let state = AppState::new(Settings::default());
        state.jobs.lock().unwrap().insert(
            "job-probe-fail".to_string(),
            JobControl::new(JobSpec {
                id: "job-probe-fail".to_string(),
                input_path: input.to_string_lossy().to_string(),
                file_name: "bad.mp4".to_string(),
                kind: JobKind::Video,
                mode: JobMode::Compress,
                preset: Preset::Telegram,
                target_format: None,
                input_size: 3,
            }),
        );

        let err = probe_cancellable(&state, "job-probe-fail", fake.to_str().unwrap(), &input)
            .await
            .expect_err("non-zero ffprobe exit must fail even when stdout is JSON");
        assert!(
            err.contains("probe_failed") && err.contains("corrupt container"),
            "got: {err}"
        );
        assert!(state.jobs.lock().unwrap()["job-probe-fail"].kill.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn probe_cancellable_times_out_and_releases_kill_switch() {
        use std::os::unix::fs::PermissionsExt;

        use crate::jobs::{JobKind, JobMode, Preset};
        use crate::settings::Settings;
        use crate::state::{JobControl, JobSpec};

        let dir =
            std::env::temp_dir().join(format!("dropshrink-probe-{}-timeout", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let fake = dir.join("fake-ffprobe-hang.sh");
        std::fs::write(&fake, "#!/bin/bash\nsleep 30\n").unwrap();
        let mut perms = std::fs::metadata(&fake).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&fake, perms).unwrap();

        let input = dir.join("hang.mp4");
        std::fs::write(&input, b"hang").unwrap();

        let state = AppState::new(Settings::default());
        state.jobs.lock().unwrap().insert(
            "job-probe-timeout".to_string(),
            JobControl::new(JobSpec {
                id: "job-probe-timeout".to_string(),
                input_path: input.to_string_lossy().to_string(),
                file_name: "hang.mp4".to_string(),
                kind: JobKind::Video,
                mode: JobMode::Compress,
                preset: Preset::Telegram,
                target_format: None,
                input_size: 4,
            }),
        );

        let err = probe_cancellable_with_timeout(
            &state,
            "job-probe-timeout",
            fake.to_str().unwrap(),
            &input,
            Duration::from_millis(120),
        )
        .await
        .expect_err("wedged ffprobe must time out");
        assert_eq!(err, "probe_timeout");
        assert!(state.jobs.lock().unwrap()["job-probe-timeout"]
            .kill
            .is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
