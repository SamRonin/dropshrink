use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tauri::Manager;
use tokio::sync::Semaphore;

use crate::proc::{run_with_timeout, tokio_command, DEFAULT_MAX_OUTPUT_BYTES};
use crate::resources::{self, HwEncoderCapability};

const VERSION_TIMEOUT: Duration = Duration::from_secs(5);
const LIST_TIMEOUT: Duration = Duration::from_secs(8);
const HW_PROBE_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_PARALLEL_HW_PROBES: usize = 4;

/// Hardware encoders that were detected **and** verified to actually work
/// (a driver can expose the encoder while the GPU is absent or blocked).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HwAccelStatus {
    pub available: bool,
    /// Verified encoder names, e.g. `["h264_nvenc", "hevc_nvenc"]`.
    pub encoders: Vec<String>,
    /// "nvidia" | "intel" | "vaapi" | "apple" | "android"
    pub vendor: Option<String>,
    /// Optional capability limits reported by the device (e.g. Android MediaCodec).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<HwEncoderCapability>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FfmpegStatus {
    pub ffmpeg_path: Option<String>,
    pub ffprobe_path: Option<String>,
    pub version: Option<String>,
    /// "sidecar" | "bundled" | "system" | "custom" | "none"
    pub source: String,
    pub has_x265: bool,
    pub has_vp9: bool,
    pub has_vp8: bool,
    pub has_av1: bool,
    pub has_mpeg4: bool,
    pub has_mp3: bool,
    pub has_opus: bool,
    pub has_vorbis: bool,
    pub has_flac: bool,
    pub has_wmav2: bool,
    pub has_ac3: bool,
    pub has_avif: bool,
    pub av1_encoder: Option<String>,
    pub hw_accel: HwAccelStatus,
}

/// Candidate hardware encoders per platform. Detection verifies each one with
/// a tiny real encode, so only working entries end up in `HwAccelStatus`.
const HW_CANDIDATES: &[&str] = &[
    // NVIDIA
    "h264_nvenc",
    "hevc_nvenc",
    "av1_nvenc",
    // Intel QuickSync
    "h264_qsv",
    "hevc_qsv",
    "av1_qsv",
    // Linux VAAPI
    "h264_vaapi",
    "hevc_vaapi",
    "av1_vaapi",
    // macOS VideoToolbox
    "h264_videotoolbox",
    "hevc_videotoolbox",
    // Android NDK MediaCodec
    "h264_mediacodec",
    "hevc_mediacodec",
];

fn vendor_of(encoder: &str) -> Option<&'static str> {
    if encoder.ends_with("nvenc") {
        Some("nvidia")
    } else if encoder.ends_with("qsv") {
        Some("intel")
    } else if encoder.ends_with("vaapi") {
        Some("vaapi")
    } else if encoder.ends_with("videotoolbox") {
        Some("apple")
    } else if encoder.ends_with("mediacodec") {
        Some("android")
    } else {
        None
    }
}

/// Hardware encoders make no sense on foreign platforms even if a build
/// somehow lists them.
fn encoder_supported_on_platform(encoder: &str) -> bool {
    if encoder.ends_with("mediacodec") {
        cfg!(target_os = "android")
    } else if encoder.ends_with("videotoolbox") {
        cfg!(target_os = "macos")
    } else if encoder.ends_with("vaapi") {
        cfg!(target_os = "linux")
    } else {
        !cfg!(target_os = "macos") && !cfg!(target_os = "android")
    }
}

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Tauri `externalBin` sidecars are bundled next to the main executable using
/// the Rust target triple, e.g. `ffmpeg-x86_64-pc-windows-msvc.exe`.
fn sidecar_name(name: &str) -> Option<String> {
    let triple = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        _ => return None,
    };
    let ext = if cfg!(windows) { ".exe" } else { "" };
    Some(format!("{name}-{triple}{ext}"))
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let target = exe_name(name);
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(&target);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn common_locations(name: &str) -> Vec<PathBuf> {
    let target = exe_name(name);
    let mut dirs: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        dirs.push(PathBuf::from(r"C:\ffmpeg\bin"));
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(
                PathBuf::from(local)
                    .join("Programs")
                    .join("ffmpeg")
                    .join("bin"),
            );
        }
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(pf).join("ffmpeg").join("bin"));
        }
    } else if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    } else {
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
        dirs.push(PathBuf::from("/snap/bin"));
    }
    dirs.into_iter().map(|d| d.join(&target)).collect()
}

/// Places a bundled/portable binary could live.
fn bundled_candidates<R: tauri::Runtime>(app: &tauri::AppHandle<R>, name: &str) -> Vec<PathBuf> {
    let target = exe_name(name);
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("binaries").join(&target));
        }
    }
    if let Ok(res) = app.path().resource_dir() {
        out.push(res.join("binaries").join(&target));
        out.push(res.join(&target));
    }
    out
}

/// Binaries from a user-chosen directory (settings → `ffmpegDir`).
fn custom_candidates(custom_dir: &str, name: &str) -> Vec<PathBuf> {
    let target = exe_name(name);
    let dir = PathBuf::from(custom_dir);
    vec![dir.join(&target), dir.join("bin").join(&target)]
}

async fn binary_version(ffprobe_path: &Path) -> Option<String> {
    let mut cmd = tokio_command(ffprobe_path);
    cmd.arg("-version");
    let output = run_with_timeout(&mut cmd, VERSION_TIMEOUT, 256 * 1024)
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let first = text.lines().next()?;
    let idx = first.find("version")?;
    let rest = first[idx + "version".len()..].trim();
    let version: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

/// Parse the encoder names out of `ffmpeg -hide_banner -encoders` output.
/// Guarded with a hard timeout and kills the child on hang.
async fn list_encoders(ffmpeg_path: &Path) -> Vec<String> {
    let mut cmd = tokio_command(ffmpeg_path);
    cmd.args(["-hide_banner", "-encoders"]);
    let Ok(output) = run_with_timeout(&mut cmd, LIST_TIMEOUT, DEFAULT_MAX_OUTPUT_BYTES).await
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let mut names = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        // Format: " V..... h264_nvenc    NVIDIA NVENC H.264 encoder ..."
        let mut parts = line.split_whitespace();
        let _flags = parts.next();
        if let Some(name) = parts.next() {
            names.push(name.to_string());
        }
    }
    names
}

/// Verify an encoder with a one-frame test encode — guarded with a hard timeout
/// and explicit child termination (`kill_on_drop` + `start_kill` + bounded reap).
async fn encoder_works(ffmpeg_path: &Path, encoder: &str) -> bool {
    let mut cmd = tokio_command(ffmpeg_path);
    cmd.args(["-hide_banner", "-v", "error", "-nostdin"]);
    if encoder.ends_with("vaapi") {
        cmd.args([
            "-init_hw_device",
            "vaapi=va:/dev/dri/renderD128",
            "-filter_hw_device",
            "va",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:d=0.04",
            "-vf",
            "format=nv12,hwupload=extra_hw_frames=8",
            "-c:v",
            encoder,
            "-frames:v",
            "1",
            "-f",
            "null",
            "-",
        ]);
    } else if encoder.ends_with("mediacodec") {
        // Many Android hardware encoders reject 64×64 frames or missing
        // explicit NDK/pixel-format flags. Probe a tiny 160×128 NV12 encode
        // using the standalone NDK backend (`-ndk_codec 1`, no JVM needed).
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=160x128:d=0.08",
            "-c:v",
            encoder,
            "-ndk_codec",
            "1",
            "-bitrate_mode",
            "vbr",
            "-b:v",
            "800k",
            "-pix_fmt",
            "nv12",
            "-frames:v",
            "2",
            "-f",
            "null",
            "-",
        ]);
    } else {
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:d=0.04",
            "-c:v",
            encoder,
            "-frames:v",
            "1",
            "-f",
            "null",
            "-",
        ]);
    }

    match run_with_timeout(&mut cmd, HW_PROBE_TIMEOUT, 64 * 1024).await {
        Ok(output) => output.status.success(),
        Err(_) => false,
    }
}

async fn detect_hw_accel(
    ffmpeg_path: &Path,
    listed: &[String],
    device_caps: &[HwEncoderCapability],
) -> HwAccelStatus {
    let candidates: Vec<&'static str> = HW_CANDIDATES
        .iter()
        .copied()
        .filter(|c| encoder_supported_on_platform(c) && listed.iter().any(|e| e == c))
        .filter(|c| {
            // On Android, skip encoders explicitly reported as software-only
            // when MediaCodecList metadata is available so CPU isn't tricked
            // into using a slower software MediaCodec wrapper.
            if c.ends_with("mediacodec") && !device_caps.is_empty() {
                device_caps
                    .iter()
                    .any(|cap| cap.encoder == *c && cap.hardware_accelerated)
            } else {
                true
            }
        })
        .collect();

    if candidates.is_empty() {
        return HwAccelStatus::default();
    }

    // Verify candidates concurrently with a bounded semaphore so weak systems
    // aren't overwhelmed while startup still finishes in ~1 probe window.
    let sem = Arc::new(Semaphore::new(MAX_PARALLEL_HW_PROBES));
    let mut handles = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let ff = ffmpeg_path.to_path_buf();
        let permit_sem = Arc::clone(&sem);
        handles.push(tokio::spawn(async move {
            let _permit = permit_sem.acquire_owned().await;
            (candidate, encoder_works(&ff, candidate).await)
        }));
    }

    let mut encoders: Vec<String> = Vec::new();
    let mut vendor = None;
    for handle in handles {
        if let Ok((candidate, true)) = handle.await {
            if vendor.is_none() {
                vendor = vendor_of(candidate).map(String::from);
            }
            encoders.push(candidate.to_string());
        }
    }

    if encoders.is_empty() {
        HwAccelStatus::default()
    } else {
        let capabilities: Vec<HwEncoderCapability> = device_caps
            .iter()
            .filter(|cap| encoders.iter().any(|e| e == &cap.encoder))
            .cloned()
            .collect();
        HwAccelStatus {
            available: true,
            encoders,
            vendor,
            capabilities,
        }
    }
}

/// Locate FFmpeg/FFprobe:
/// sidecar → bundled/portable → system (PATH + common locations) → custom dir.
pub async fn detect<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    custom_dir: Option<&str>,
) -> FfmpegStatus {
    let sidecar: Vec<PathBuf> = if cfg!(target_os = "android") {
        let mut list = Vec::new();
        if let Some(dir) = std::env::var_os("DROPSHRINK_NATIVE_LIB_DIR") {
            list.push(PathBuf::from(dir).join("libffmpeg.so"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                list.push(dir.join("libffmpeg.so"));
            }
        }
        list
    } else {
        std::env::current_exe()
            .ok()
            .and_then(|exe| {
                let dir = exe.parent()?.to_path_buf();
                let mut list = Vec::new();
                if let Some(triple_bin) = sidecar_name("ffmpeg") {
                    list.push(dir.join(triple_bin));
                }
                list.push(dir.join(exe_name("ffmpeg")));
                Some(list)
            })
            .unwrap_or_default()
    };

    let mut system: Vec<PathBuf> = Vec::new();
    if let Some(p) = find_in_path("ffmpeg") {
        system.push(p);
    }
    system.extend(common_locations("ffmpeg"));

    let custom: Vec<PathBuf> = custom_dir
        .map(|dir| custom_candidates(dir, "ffmpeg"))
        .unwrap_or_default();

    let mut ffmpeg: Option<PathBuf> = None;
    let mut source = "none";
    for (kind, candidates) in [
        ("sidecar", &sidecar),
        ("bundled", &bundled_candidates(app, "ffmpeg")),
        ("system", &system),
        ("custom", &custom),
    ] {
        for candidate in candidates {
            if candidate.is_file() {
                ffmpeg = Some(candidate.clone());
                source = kind;
                break;
            }
        }
        if ffmpeg.is_some() {
            break;
        }
    }

    let mut ffprobe: Option<PathBuf> = None;
    if let Some(ff) = &ffmpeg {
        let mut same_dir: Vec<PathBuf> = Vec::new();
        if let Some(parent) = ff.parent() {
            if cfg!(target_os = "android") {
                same_dir.push(parent.join("libffprobe.so"));
            }
            if let Some(triple_name) = sidecar_name("ffprobe") {
                same_dir.push(parent.join(triple_name));
            }
            same_dir.push(parent.join(exe_name("ffprobe")));
        }
        if let Some(found) = same_dir.into_iter().find(|p| p.is_file()) {
            ffprobe = Some(found);
        }
    }
    if ffprobe.is_none() && ffmpeg.is_some() {
        let mut candidates = find_in_path("ffprobe").into_iter().collect::<Vec<_>>();
        candidates.extend(common_locations("ffprobe"));
        if let Some(dir) = custom_dir {
            candidates.extend(custom_candidates(dir, "ffprobe"));
        }
        ffprobe = candidates.into_iter().find(|p| p.is_file());
    }

    let version = if let Some(probe_bin) = &ffprobe {
        binary_version(probe_bin).await
    } else {
        None
    };

    let device_hw_caps: Vec<HwEncoderCapability> = app
        .path()
        .app_cache_dir()
        .ok()
        .and_then(|dir| resources::load_device_caps(&dir))
        .map(|c| c.hw_encoders)
        .unwrap_or_default();

    let (listed, hw_accel) = if let Some(ff) = &ffmpeg {
        let listed = list_encoders(ff).await;
        let hw = detect_hw_accel(ff, &listed, &device_hw_caps).await;
        (listed, hw)
    } else {
        (Vec::new(), HwAccelStatus::default())
    };

    let has = |name: &str| listed.iter().any(|e| e == name);
    let av1_sw = if has("libsvtav1") {
        Some("libsvtav1".to_string())
    } else if has("libaom-av1") {
        Some("libaom-av1".to_string())
    } else if has("librav1e") {
        Some("librav1e".to_string())
    } else {
        None
    };
    let av1_hw = hw_accel
        .encoders
        .iter()
        .find(|e| e.starts_with("av1_"))
        .cloned();
    let av1_encoder = av1_hw.or(av1_sw);

    FfmpegStatus {
        ffmpeg_path: ffmpeg.map(|p| p.to_string_lossy().to_string()),
        ffprobe_path: ffprobe.map(|p| p.to_string_lossy().to_string()),
        version,
        source: source.to_string(),
        has_x265: has("libx265"),
        has_vp9: has("libvpx-vp9"),
        has_vp8: has("libvpx"),
        has_av1: av1_encoder.is_some(),
        has_mpeg4: has("mpeg4"),
        has_mp3: has("libmp3lame"),
        has_opus: has("libopus"),
        has_vorbis: has("libvorbis"),
        has_flac: has("flac"),
        has_wmav2: has("wmav2"),
        has_ac3: has("ac3"),
        has_avif: has("libaom-av1") || has("libsvtav1") || has("librav1e"),
        av1_encoder,
        hw_accel,
    }
}
