//! Process spawning helpers, bounded timed execution, and filename sanitization.
//!
//! On Windows, every console subsystem executable (`ffmpeg.exe`, `ffprobe.exe`,
//! installers) flashes a brief black terminal window when spawned from a GUI
//! process unless `CREATE_NO_WINDOW` (`0x0800_0000`) is set. All subprocesses
//! in DropShrink go through this helper so no console window ever appears.

use std::ffi::OsStr;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::io::AsyncReadExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Maximum buffered output per stream when running bounded helper commands.
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;

/// Maximum time to wait for a killed child process to reap before returning.
pub const KILL_WAIT_TIMEOUT: Duration = Duration::from_secs(5);

/// Output captured by [`run_with_timeout`].
pub struct BoundedOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Failure reason returned by [`run_with_timeout`].
#[derive(Debug)]
pub enum RunError {
    Spawn(String),
    Timeout,
    Wait(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::Spawn(err) => write!(f, "spawn_failed: {err}"),
            RunError::Timeout => write!(f, "process_timeout"),
            RunError::Wait(err) => write!(f, "wait_failed: {err}"),
        }
    }
}

/// Build a `tokio::process::Command` that never flashes a console window on
/// Windows.
pub fn tokio_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    #[allow(unused_mut)]
    let mut cmd = tokio::process::Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Build a `std::process::Command` that never flashes a console window on
/// Windows.
#[allow(dead_code)]
pub fn std_command(program: impl AsRef<OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Read up to `limit` bytes from an async reader while continuing to drain any
/// excess bytes so the child process can never block on a full pipe buffer.
pub async fn read_bounded<R: tokio::io::AsyncRead + Unpin>(mut reader: R, limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if out.len() < limit {
                    let keep = (limit - out.len()).min(n);
                    out.extend_from_slice(&chunk[..keep]);
                }
            }
        }
    }
    out
}

/// Spawn `cmd` with `kill_on_drop(true)`, drain stdout and stderr concurrently
/// with a memory cap, and kill + reap the child if it exceeds `timeout`.
pub async fn run_with_timeout(
    cmd: &mut tokio::process::Command,
    timeout: Duration,
    max_bytes: usize,
) -> Result<BoundedOutput, RunError> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| RunError::Spawn(e.to_string()))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let stdout_task = tokio::spawn(async move {
        match stdout {
            Some(r) => read_bounded(r, max_bytes).await,
            None => Vec::new(),
        }
    });
    let stderr_task = tokio::spawn(async move {
        match stderr {
            Some(r) => read_bounded(r, max_bytes).await,
            None => Vec::new(),
        }
    });

    match tokio::time::timeout(timeout, child.wait()).await {
        Ok(Ok(status)) => {
            let stdout = tokio::time::timeout(Duration::from_secs(2), stdout_task)
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
            let stderr = tokio::time::timeout(Duration::from_secs(2), stderr_task)
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default();
            Ok(BoundedOutput {
                status,
                stdout,
                stderr,
            })
        }
        Ok(Err(err)) => {
            stdout_task.abort();
            stderr_task.abort();
            Err(RunError::Wait(err.to_string()))
        }
        Err(_) => {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(KILL_WAIT_TIMEOUT, child.wait()).await;
            stdout_task.abort();
            stderr_task.abort();
            Err(RunError::Timeout)
        }
    }
}

fn is_bidi_or_control(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{200E}'
                | '\u{200F}'
                | '\u{061C}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

fn is_windows_reserved_stem(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    let base = upper.split('.').next().unwrap_or("");
    matches!(
        base,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn truncate_utf8(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    &input[..end]
}

/// Sanitize an untrusted filename (e.g. from Android ContentProviders or
/// arbitrary paths) so it can never traverse directories, inject BiDi/control
/// characters, hit Windows reserved names, or exceed filesystem length caps.
pub fn sanitize_filename(raw: &str, fallback_stem: &str, max_bytes: usize) -> String {
    // Keep only the last path segment across both POSIX and Windows separators.
    let leaf = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let cleaned: String = leaf
        .chars()
        .filter(|c| !is_bidi_or_control(*c))
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            other => other,
        })
        .collect();
    let trimmed = cleaned.trim_matches(['.', ' ']).to_string();

    let (raw_stem, raw_ext) = match trimmed.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() && e.len() <= 16 => (s, Some(e)),
        _ => (trimmed.as_str(), None),
    };

    let mut stem = raw_stem.trim_matches(['.', ' ']).replace("..", "_");
    if stem.is_empty() || stem == "." || stem == ".." || is_windows_reserved_stem(&stem) {
        stem = if stem.is_empty() {
            fallback_stem.to_string()
        } else {
            format!("_{stem}")
        };
    }

    let safe_ext = raw_ext
        .map(|e| {
            e.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase()
        })
        .filter(|e| !e.is_empty());

    let cap = max_bytes.max(16);
    match safe_ext {
        Some(ext) => {
            let ext_part = format!(".{ext}");
            let stem_budget = cap.saturating_sub(ext_part.len()).max(1);
            let stem_cut = truncate_utf8(&stem, stem_budget).trim_end_matches(['.', ' ']);
            let final_stem = if stem_cut.is_empty() {
                fallback_stem
            } else {
                stem_cut
            };
            format!("{final_stem}{ext_part}")
        }
        None => {
            let stem_cut = truncate_utf8(&stem, cap).trim_end_matches(['.', ' ']);
            if stem_cut.is_empty() {
                fallback_stem.to_string()
            } else {
                stem_cut.to_string()
            }
        }
    }
}

/// Sanitize a bare output filename stem (no extension) so `ds-{stem}.{ext}`
/// is always safe to join onto an output directory on every OS.
pub fn sanitize_stem(raw: &str) -> String {
    let name = sanitize_filename(raw, "output", 120);
    let cleaned = name.trim_matches(['.', ' ']).replace("..", "_");
    if cleaned.is_empty() || is_windows_reserved_stem(&cleaned) {
        "output".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_filename_strips_traversal_bidi_and_reserved_names() {
        assert_eq!(
            sanitize_filename("../../evil.mp4", "media", 160),
            "evil.mp4"
        );
        assert_eq!(
            sanitize_filename("C:\\Users\\a\\clip\u{202E}4pm.exe", "media", 160),
            "clip4pm.exe"
        );
        assert_eq!(sanitize_filename("CON.mp4", "media", 160), "_CON.mp4");
        assert_eq!(sanitize_filename("..", "media", 160), "media");
        assert_eq!(sanitize_filename("   ...  ", "media", 160), "media");
        assert_eq!(
            sanitize_filename("a<b>c:d|e?f*.png", "media", 160),
            "a_b_c_d_e_f_.png"
        );
    }

    #[test]
    fn sanitize_filename_caps_utf8_safely() {
        let long_fa = "ویدیو".repeat(40) + ".mp4";
        let sanitized = sanitize_filename(&long_fa, "media", 80);
        assert!(sanitized.len() <= 80, "len={}", sanitized.len());
        assert!(sanitized.ends_with(".mp4"), "got={sanitized}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_with_timeout_kills_wedged_process() {
        let mut cmd = tokio_command("sleep");
        cmd.arg("30");
        let err = run_with_timeout(&mut cmd, Duration::from_millis(120), 1024)
            .await
            .err()
            .expect("sleeping process must time out");
        assert!(matches!(err, RunError::Timeout), "got: {err}");
    }
}
