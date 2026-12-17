use serde_json::Value;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tokio::sync::Notify;

use crate::runner::PROBE_CANCELED;
use crate::state::AppState;

/// Metadata extracted with ffprobe; drives scaling caps and progress math.
#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f32>,
    pub has_audio: bool,
    pub video_codec: Option<String>,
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

pub async fn probe(ffprobe_path: &str, input: &Path) -> Result<MediaInfo, String> {
    let output = tokio::process::Command::new(ffprobe_path)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(input)
        .output()
        .await
        .map_err(|e| format!("probe_spawn_failed: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr.lines().last().unwrap_or("unknown error").trim();
        return Err(format!("probe_failed: {last}"));
    }

    let json: Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("probe_parse_failed: {e}"))?;

    parse_media_info(json)
}

/// Cancellable probe: registers the job's kill switch while ffprobe runs, so
/// `cancel_job` stops the process promptly — probing cancellation behaves
/// exactly like cancelling a running encode. On cancellation the child is
/// killed, waited for, and `Err(PROBE_CANCELED)` is returned.
pub async fn probe_cancellable(
    state: &AppState,
    id: &str,
    ffprobe_path: &str,
    input: &Path,
) -> Result<MediaInfo, String> {
    let mut child = match tokio::process::Command::new(ffprobe_path)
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

    // Register the kill switch so cancel_job can stop this probe promptly.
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

    // Collect stdout (the JSON report) while the probe runs; stderr is drained
    // (and ignored) so a chatty child can never deadlock on a full pipe.
    let stdout_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(stdout) = stdout {
            use tokio::io::AsyncReadExt;
            let mut reader = stdout;
            let _ = reader.read_to_end(&mut buf).await;
        }
        buf
    });
    tokio::spawn(async move {
        if let Some(mut stderr) = stderr {
            use tokio::io::AsyncReadExt;
            let mut sink = Vec::new();
            let _ = stderr.read_to_end(&mut sink).await;
        }
    });

    let result = tokio::select! {
        status = child.wait() => {
            match status {
                Ok(s) if s.success() => {
                    // Process exited cleanly → finish reading the pipes.
                    let out = stdout_task.await.unwrap_or_default();
                    let json: Value = serde_json::from_slice(&out)
                        .map_err(|e| format!("probe_parse_failed: {e}"))?;
                    parse_media_info(json)
                }
                Ok(s) => {
                    let _ = stdout_task.await;
                    let code = s
                        .code()
                        .map_or_else(|| "unknown".to_string(), |c| c.to_string());
                    Err(format!("probe_failed: exit code {code}"))
                }
                Err(e) => Err(format!("probe_wait_failed: {e}")),
            }
        }
        _ = kill_switch.notified() => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            Err(PROBE_CANCELED.to_string())
        }
    };

    // Release the kill switch in the registry.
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
    };

    if let Some(duration) = json
        .pointer("/format/duration")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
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
                Some("audio") => info.has_audio = true,
                _ => {}
            }
        }
    }

    Ok(info)
}
