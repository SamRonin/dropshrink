use std::path::Path;

use crate::detect::{FfmpegStatus, HwAccelStatus};
use crate::jobs::{JobKind, JobMode, Preset};
use crate::probe::MediaInfo;
use crate::settings::{AudioCodec, QualityMode, Settings, WebCodec};

pub const VIDEO_FORMATS: &[&str] = &[
    "mp4", "mkv", "mov", "webm", "m4v", "avi", "wmv", "flv", "ts", "mpg", "mpeg", "3gp", "ogv",
];
pub const IMAGE_FORMATS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "avif", "ico", "tga", "ppm",
];
pub const AUDIO_FORMATS: &[&str] = &[
    "mp3", "m4a", "aac", "ogg", "opus", "flac", "wav", "wma", "ac3", "aiff",
];

/// Normalize a requested target format string (lowercase, no leading dot).
pub fn normalize_format(raw: &str) -> String {
    raw.trim().trim_start_matches('.').to_ascii_lowercase()
}

/// Map a normalized format to its media category.
#[cfg(test)]
pub fn format_kind(ext: &str) -> Option<JobKind> {
    let e = normalize_format(ext);
    if VIDEO_FORMATS.contains(&e.as_str()) {
        Some(JobKind::Video)
    } else if IMAGE_FORMATS.contains(&e.as_str()) {
        Some(JobKind::Image)
    } else if AUDIO_FORMATS.contains(&e.as_str()) {
        Some(JobKind::Audio)
    } else {
        None
    }
}

/// Validate whether `input_kind` can be converted to `target_ext`.
pub fn is_valid_conversion(input_kind: JobKind, target_ext: &str) -> bool {
    let ext = normalize_format(target_ext);
    match input_kind {
        JobKind::Video => {
            VIDEO_FORMATS.contains(&ext.as_str())
                || AUDIO_FORMATS.contains(&ext.as_str())
                || ext == "gif"
        }
        JobKind::Image => IMAGE_FORMATS.contains(&ext.as_str()),
        JobKind::Audio => AUDIO_FORMATS.contains(&ext.as_str()),
    }
}

/// File extension of the encoder output for a given mode/preset/media combination.
pub fn resolve_output_ext(
    mode: JobMode,
    preset: Preset,
    kind: JobKind,
    input_path: &str,
    target_format: Option<&str>,
    settings: &Settings,
    status: &FfmpegStatus,
) -> String {
    if mode == JobMode::Convert {
        if let Some(fmt) = target_format {
            let norm = normalize_format(fmt);
            if is_valid_conversion(kind, &norm) {
                return norm;
            }
        }
    }

    if kind == JobKind::Image && is_gif(input_path) {
        return "gif".to_string();
    }

    output_ext(preset, kind, settings.web_codec, status.has_vp9).to_string()
}

/// Backward-compatible compression output extension selection.
pub fn output_ext(
    preset: Preset,
    kind: JobKind,
    web_codec: WebCodec,
    has_vp9: bool,
) -> &'static str {
    match (preset, kind) {
        (Preset::Telegram, JobKind::Video) => "mp4",
        (Preset::Telegram, JobKind::Image) => "jpg",
        (Preset::Telegram, JobKind::Audio) => "m4a",
        (Preset::Web, JobKind::Video) => match web_codec {
            WebCodec::Vp9 if has_vp9 => "webm",
            WebCodec::Vp8 => "webm",
            _ => "mp4",
        },
        (Preset::Web, JobKind::Image) => "webp",
        (Preset::Web, JobKind::Audio) => "m4a",
        (Preset::Balanced, JobKind::Video) => match web_codec {
            WebCodec::Vp9 if has_vp9 => "webm",
            _ => "mp4",
        },
        (Preset::Balanced, JobKind::Image) => "webp",
        (Preset::Balanced, JobKind::Audio) => "m4a",
        (Preset::High, JobKind::Video) => "mp4",
        (Preset::High, JobKind::Image) => "webp",
        (Preset::High, JobKind::Audio) => "m4a",
        (Preset::Extreme, JobKind::Video) => "mp4",
        (Preset::Extreme, JobKind::Image) => "webp",
        (Preset::Extreme, JobKind::Audio) => "opus",
        (Preset::Lossless, JobKind::Video) => "mkv",
        (Preset::Lossless, JobKind::Image) => "png",
        (Preset::Lossless, JobKind::Audio) => "flac",
    }
}

/// Refine compression output extension when optional encoders are unavailable
/// (e.g. `opus` without `libopus` falls back cleanly to `m4a`).
pub fn refine_output_ext(
    ext: String,
    kind: JobKind,
    mode: JobMode,
    status: &FfmpegStatus,
) -> String {
    if mode == JobMode::Convert {
        return ext;
    }
    if kind == JobKind::Audio && ext == "opus" && !status.has_opus {
        return "m4a".to_string();
    }
    if kind == JobKind::Video
        && ext == "webm"
        && !status.has_vp9
        && !status.has_vp8
        && !status.has_av1
    {
        return "mp4".to_string();
    }
    ext
}

/// The full ffmpeg invocation for a job, plus whether a hardware encoder is
/// used (so the runner can fall back to CPU when the encoder fails) and the
/// human-readable encoder identifier for metrics.
pub struct EncodePlan {
    pub args: Vec<String>,
    pub hw_encoder: Option<&'static str>,
    pub encoder_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HwCodec {
    H264,
    Hevc,
    Av1,
}

fn hw_candidates(codec: HwCodec) -> &'static [&'static str] {
    match codec {
        HwCodec::H264 => &[
            "h264_mediacodec",
            "h264_nvenc",
            "h264_qsv",
            "h264_vaapi",
            "h264_videotoolbox",
        ],
        HwCodec::Hevc => &[
            "hevc_mediacodec",
            "hevc_nvenc",
            "hevc_qsv",
            "hevc_vaapi",
            "hevc_videotoolbox",
        ],
        HwCodec::Av1 => &["av1_nvenc", "av1_qsv", "av1_vaapi"],
    }
}

/// Pick the first *verified* hardware encoder for a codec class.
#[cfg(test)]
pub fn pick_hw_encoder(codec: HwCodec, hw: &HwAccelStatus) -> Option<&'static str> {
    pick_hw_encoder_for_media(codec, hw, None, None)
}

/// Pick the first verified hardware encoder whose real device capability limits
/// (e.g. Android `MediaCodecList` max width/height) can accept this media.
pub fn pick_hw_encoder_for_media(
    codec: HwCodec,
    hw: &HwAccelStatus,
    width: Option<u32>,
    height: Option<u32>,
) -> Option<&'static str> {
    if !hw.available {
        return None;
    }
    hw_candidates(codec)
        .iter()
        .find(|e| {
            if !hw.encoders.iter().any(|have| have == *e) {
                return false;
            }
            if let Some(cap) = hw.capabilities.iter().find(|cap| cap.encoder == **e) {
                crate::resources::capability_allows_dimensions(cap, width, height)
            } else {
                true
            }
        })
        .copied()
}

fn base_args(input: &str, pre_input: &[&str]) -> Vec<String> {
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    for flag in pre_input {
        args.push((*flag).to_string());
    }
    args.push("-i".into());
    args.push(input.into());
    args
}

fn apply_metadata(args: &mut Vec<String>, strip: bool) {
    args.push("-map_metadata".into());
    args.push(if strip { "-1" } else { "0" }.into());
}

fn scale_filter(cap_w: u32, cap_h: u32) -> String {
    format!(
        "scale=w='min({cap_w},iw)':h='min({cap_h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
    )
}

/// Build the FFmpeg scale filter respecting custom user resize dimensions
/// (`resize_width`, `resize_height`, `keep_aspect`) or falling back to the
/// preset's default cap (never upscaling).
fn resolve_scale_filter(default_w: u32, default_h: u32, settings: &Settings) -> String {
    let rw = settings.resize_width.filter(|&w| w >= 16);
    let rh = settings.resize_height.filter(|&h| h >= 16);
    match (rw, rh, settings.keep_aspect) {
        (None, None, _) => scale_filter(default_w, default_h),
        (Some(w), Some(h), true) => format!(
            "scale=w='min({w},iw)':h='min({h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"
        ),
        (Some(w), Some(h), false) => format!("scale=w={w}:h={h}:force_divisible_by=2"),
        (Some(w), None, _) => format!("scale=w='min({w},iw)':h=-2"),
        (None, Some(h), _) => format!("scale=w=-2:h='min({h},ih)'"),
    }
}

fn quality_to_h264_crf(quality: u32) -> u32 {
    let q = quality.clamp(1, 100);
    (51 - (q * 35 / 100)).clamp(16, 51)
}

fn quality_to_hevc_crf(quality: u32) -> u32 {
    let q = quality.clamp(1, 100);
    (51 - (q * 33 / 100)).clamp(18, 51)
}

fn quality_to_vp9_crf(quality: u32) -> u32 {
    let q = quality.clamp(1, 100);
    (63 - (q * 43 / 100)).clamp(20, 63)
}

fn quality_to_av1_crf(quality: u32) -> u32 {
    let q = quality.clamp(1, 100);
    (63 - (q * 41 / 100)).clamp(22, 63)
}

fn quality_to_jpeg_q(quality: u32) -> u32 {
    let q = quality.clamp(1, 100);
    (31 - (q * 29 / 100)).clamp(2, 31)
}

fn quality_to_audio_kbps(quality: u32) -> u32 {
    let q = quality.clamp(1, 100);
    (32 + (q * 288 / 100)).clamp(32, 320)
}

fn target_video_kbps(target_mb: f32, duration_secs: Option<f64>, audio_kbps: u32) -> Option<u32> {
    let secs = duration_secs.filter(|&d| d.is_finite() && d > 0.1)?;
    let total_bits = (target_mb as f64) * 1024.0 * 1024.0 * 8.0 * 0.96;
    let total_kbps = (total_bits / secs) / 1000.0;
    let video_kbps = (total_kbps - audio_kbps as f64).max(100.0);
    Some(video_kbps.round() as u32)
}

fn target_audio_kbps(target_mb: f32, duration_secs: Option<f64>) -> Option<u32> {
    let secs = duration_secs.filter(|&d| d.is_finite() && d > 0.1)?;
    let total_bits = (target_mb as f64) * 1024.0 * 1024.0 * 8.0 * 0.96;
    let kbps = ((total_bits / secs) / 1000.0).clamp(24.0, 320.0);
    Some(kbps.round() as u32)
}

fn video_filter(
    cap_w: u32,
    cap_h: u32,
    cap_fps: Option<f32>,
    settings: &Settings,
    info: &MediaInfo,
    vaapi: bool,
) -> String {
    let mut filters: Vec<String> = Vec::new();
    if let (Some(fps), Some(limit)) = (info.fps, cap_fps) {
        if fps > limit + 1.0 {
            filters.push(format!("fps={limit:.0}"));
        }
    }
    filters.push(resolve_scale_filter(cap_w, cap_h, settings));
    if vaapi {
        filters.push("format=nv12".into());
        filters.push("hwupload=extra_hw_frames=8".into());
    }
    filters.join(",")
}

fn audio_aac(args: &mut Vec<String>, kbps: u32, mono: bool) {
    args.extend([
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        format!("{kbps}k"),
    ]);
    if mono {
        args.extend(["-ac".into(), "1".into()]);
    }
}

fn audio_mp3(args: &mut Vec<String>, kbps: u32, mono: bool, status: &FfmpegStatus) {
    if status.has_mp3 {
        args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-b:a".into(),
            format!("{kbps}k"),
        ]);
        if mono {
            args.extend(["-ac".into(), "1".into()]);
        }
    } else {
        audio_aac(args, kbps, mono);
    }
}

fn audio_opus(args: &mut Vec<String>, kbps: u32, mono: bool, status: &FfmpegStatus) {
    if status.has_opus {
        args.extend([
            "-c:a".into(),
            "libopus".into(),
            "-b:a".into(),
            format!("{kbps}k"),
        ]);
        if mono {
            args.extend(["-ac".into(), "1".into()]);
        }
    } else {
        audio_aac(args, kbps, mono);
    }
}

fn audio_vorbis(args: &mut Vec<String>, kbps: u32, mono: bool, status: &FfmpegStatus) {
    if status.has_vorbis {
        args.extend([
            "-c:a".into(),
            "libvorbis".into(),
            "-b:a".into(),
            format!("{kbps}k"),
        ]);
        if mono {
            args.extend(["-ac".into(), "1".into()]);
        }
    } else {
        audio_opus(args, kbps, mono, status);
    }
}

/// Estimate a sensible VBR bitrate (kbps) for Android MediaCodec hardware
/// encoders, which do not reliably honor `-crf` across OEMs.
fn estimate_mediacodec_kbps(
    preset: Preset,
    settings: &Settings,
    info: &MediaInfo,
    is_hevc: bool,
) -> u32 {
    let w = settings.resize_width.or(info.width).unwrap_or(1280) as f64;
    let h = settings.resize_height.or(info.height).unwrap_or(720) as f64;
    let (cap_w, cap_h) = match preset {
        Preset::Telegram => (1280.0, 1280.0),
        Preset::Web => (1920.0, 1080.0),
        Preset::Balanced => (1920.0, 1080.0),
        Preset::High | Preset::Extreme | Preset::Lossless => (8192.0, 8192.0),
    };
    let ratio = (cap_w / w.max(1.0)).min(cap_h / h.max(1.0)).min(1.0);
    let eff_w = w * ratio;
    let eff_h = h * ratio;
    let fps = info.fps.unwrap_or(30.0).clamp(15.0, 60.0) as f64;
    let base_bpp = match settings.quality_mode {
        QualityMode::Quality => 0.03 + (settings.quality.clamp(1, 100) as f64 / 100.0) * 0.14,
        _ => match preset {
            Preset::Extreme => 0.045,
            Preset::Telegram => 0.065,
            Preset::Web => 0.06,
            Preset::Balanced => 0.085,
            Preset::High => 0.135,
            Preset::Lossless => 0.18,
        },
    };
    let codec_factor = if is_hevc { 0.72 } else { 1.0 };
    let kbps = (eff_w * eff_h * fps * base_bpp * codec_factor) / 1000.0;
    (kbps.round() as u32).clamp(300, 12_000)
}

fn hw_encoder_flags(
    args: &mut Vec<String>,
    encoder: &'static str,
    cq_override: Option<u32>,
    bitrate_kbps: Option<u32>,
    mediacodec_fallback_kbps: u32,
    container_ext: &str,
) {
    let is_hevc = encoder.starts_with("hevc_");
    let is_av1 = encoder.starts_with("av1_");
    let default_q = if is_av1 {
        32
    } else if is_hevc {
        30
    } else {
        26
    };
    let q = cq_override.unwrap_or(default_q);
    match encoder {
        "h264_mediacodec" | "hevc_mediacodec" => {
            let kbps = bitrate_kbps.unwrap_or(mediacodec_fallback_kbps);
            args.extend([
                "-c:v".into(),
                encoder.into(),
                "-ndk_codec".into(),
                "1".into(),
                "-bitrate_mode".into(),
                "vbr".into(),
                "-b:v".into(),
                format!("{kbps}k"),
                "-pix_fmt".into(),
                "nv12".into(),
            ]);
            if matches!(container_ext, "mp4" | "m4v" | "mov" | "mkv") {
                args.extend(["-bsf:v".into(), "extract_extradata".into()]);
            }
            if is_hevc {
                args.extend(["-tag:v".into(), "hvc1".into()]);
            }
        }
        "h264_nvenc" | "hevc_nvenc" | "av1_nvenc" => {
            let preset = if is_hevc || is_av1 { "p4" } else { "p3" };
            args.extend([
                "-c:v".into(),
                encoder.into(),
                "-preset".into(),
                preset.into(),
            ]);
            if let Some(kbps) = bitrate_kbps {
                let max = (kbps as f64 * 1.2) as u32;
                args.extend([
                    "-b:v".into(),
                    format!("{kbps}k"),
                    "-maxrate".into(),
                    format!("{max}k"),
                    "-bufsize".into(),
                    format!("{}k", kbps * 2),
                ]);
            } else {
                args.extend([
                    "-rc".into(),
                    "vbr".into(),
                    "-cq".into(),
                    q.to_string(),
                    "-b:v".into(),
                    "0".into(),
                ]);
            }
            if is_hevc {
                args.extend(["-tag:v".into(), "hvc1".into()]);
            }
        }
        "h264_qsv" | "hevc_qsv" | "av1_qsv" => {
            args.extend([
                "-c:v".into(),
                encoder.into(),
                "-preset".into(),
                "veryfast".into(),
            ]);
            if let Some(kbps) = bitrate_kbps {
                args.extend(["-b:v".into(), format!("{kbps}k")]);
            } else {
                args.extend(["-global_quality".into(), q.to_string()]);
            }
            if is_hevc {
                args.extend(["-tag:v".into(), "hvc1".into()]);
            }
        }
        "h264_vaapi" | "hevc_vaapi" | "av1_vaapi" => {
            args.extend(["-c:v".into(), encoder.into()]);
            if let Some(kbps) = bitrate_kbps {
                args.extend(["-b:v".into(), format!("{kbps}k")]);
            } else {
                args.extend(["-qp".into(), q.to_string()]);
            }
            if is_hevc {
                args.extend(["-tag:v".into(), "hvc1".into()]);
            }
        }
        "h264_videotoolbox" | "hevc_videotoolbox" => {
            args.extend(["-c:v".into(), encoder.into()]);
            if let Some(kbps) = bitrate_kbps {
                args.extend(["-b:v".into(), format!("{kbps}k")]);
            } else {
                let vt_q = (100 - q.saturating_sub(15) * 2).clamp(20, 90);
                args.extend(["-q:v".into(), vt_q.to_string()]);
            }
            if is_hevc {
                args.extend(["-tag:v".into(), "hvc1".into()]);
            }
        }
        _ => {}
    }
    if !encoder.ends_with("vaapi") && !encoder.ends_with("mediacodec") {
        args.extend(["-pix_fmt".into(), "yuv420p".into()]);
    }
}

/// Choose the container-safe audio encoder and args for a video output container.
fn push_container_audio(
    args: &mut Vec<String>,
    ext: &str,
    kbps: u32,
    mono: bool,
    preferred: AudioCodec,
    status: &FfmpegStatus,
    lossless: bool,
) {
    if lossless && matches!(ext, "mkv" | "mov") && status.has_flac {
        args.extend(["-c:a".into(), "flac".into()]);
        return;
    }
    match ext {
        "webm" => {
            if matches!(preferred, AudioCodec::Vorbis) && status.has_vorbis {
                audio_vorbis(args, kbps, mono, status);
            } else if status.has_opus {
                audio_opus(args, kbps, mono, status);
            } else {
                audio_vorbis(args, kbps, mono, status);
            }
        }
        "ogv" => audio_vorbis(args, kbps, mono, status),
        "wmv" => {
            if status.has_wmav2 {
                args.extend([
                    "-c:a".into(),
                    "wmav2".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]);
            } else {
                audio_aac(args, kbps, mono);
            }
        }
        "mpg" | "mpeg" => {
            args.extend([
                "-c:a".into(),
                "mp2".into(),
                "-b:a".into(),
                format!("{kbps}k"),
            ]);
        }
        "avi" | "flv" => {
            if matches!(preferred, AudioCodec::Mp3) || ext == "avi" {
                audio_mp3(args, kbps, mono, status);
            } else {
                audio_aac(args, kbps, mono);
            }
        }
        _ => match preferred {
            AudioCodec::Mp3 if status.has_mp3 && matches!(ext, "mp4" | "mkv" | "mov") => {
                audio_mp3(args, kbps, mono, status)
            }
            AudioCodec::Opus if status.has_opus && ext == "mkv" => {
                audio_opus(args, kbps, mono, status)
            }
            AudioCodec::Flac if status.has_flac && matches!(ext, "mkv" | "mov") => {
                args.extend(["-c:a".into(), "flac".into()])
            }
            _ => audio_aac(args, kbps, mono),
        },
    }
}

/// Build the full ffmpeg plan for a video job (supports both `Compress` and
/// `Convert`, including video→audio and video→gif conversions).
#[cfg(test)]
pub fn plan_video(
    preset: Preset,
    settings: &Settings,
    status: &FfmpegStatus,
    input: &str,
    output: &str,
    info: &MediaInfo,
) -> EncodePlan {
    plan_video_for_ext(
        JobMode::Compress,
        preset,
        "mp4",
        settings,
        status,
        input,
        output,
        info,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn plan_video_for_ext(
    mode: JobMode,
    preset: Preset,
    target_ext: &str,
    settings: &Settings,
    status: &FfmpegStatus,
    input: &str,
    output: &str,
    info: &MediaInfo,
) -> EncodePlan {
    plan_video_for_ext_with_threads(
        mode, preset, target_ext, settings, status, input, output, info, 0,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn plan_video_for_ext_with_threads(
    mode: JobMode,
    preset: Preset,
    target_ext: &str,
    settings: &Settings,
    status: &FfmpegStatus,
    input: &str,
    output: &str,
    info: &MediaInfo,
    ffmpeg_threads: u32,
) -> EncodePlan {
    let ext = normalize_format(target_ext);

    // Video → Audio extraction!
    if AUDIO_FORMATS.contains(&ext.as_str()) {
        let mut args = build_audio_args_with_threads(
            mode,
            preset,
            &ext,
            input,
            output,
            settings,
            status,
            info,
            true,
            ffmpeg_threads,
        );
        args.extend(["-progress".into(), "pipe:1".into(), "-nostats".into()]);
        return EncodePlan {
            args,
            hw_encoder: None,
            encoder_label: format!("audio-{ext}"),
        };
    }

    // Video → animated GIF conversion!
    if ext == "gif" {
        let mut args = build_gif_args(preset, input, output, settings, info.fps);
        // Put progress flags before output path.
        if let Some(out) = args.pop() {
            args.extend(["-progress".into(), "pipe:1".into(), "-nostats".into(), out]);
        }
        return EncodePlan {
            args,
            hw_encoder: None,
            encoder_label: "gif-palette".to_string(),
        };
    }

    let is_webm = ext == "webm";
    let is_ogv = ext == "ogv";
    let is_wmv = ext == "wmv";
    let is_mpg = ext == "mpg" || ext == "mpeg";
    let is_flv = ext == "flv";
    let is_3gp = ext == "3gp";
    let is_avi = ext == "avi";
    let is_faststart_mp4 = matches!(ext.as_str(), "mp4" | "m4v" | "mov");

    // Pick desired codec family for this preset/container combination.
    let desired_codec = if is_wmv || is_mpg || is_ogv || is_flv {
        WebCodec::H264 // handled by container-specific branch below
    } else if is_webm {
        match settings.web_codec {
            WebCodec::Av1 if status.has_av1 => WebCodec::Av1,
            WebCodec::Vp8 if status.has_vp8 => WebCodec::Vp8,
            _ if status.has_vp9 => WebCodec::Vp9,
            _ if status.has_vp8 => WebCodec::Vp8,
            _ => WebCodec::H264,
        }
    } else if preset == Preset::Extreme
        && matches!(settings.web_codec, WebCodec::Av1)
        && status.has_av1
    {
        WebCodec::Av1
    } else if preset == Preset::Extreme && status.has_x265 && !is_3gp && !is_avi {
        WebCodec::H265
    } else if preset == Preset::Web
        || (matches!(
            settings.web_codec,
            WebCodec::H265 | WebCodec::Av1 | WebCodec::Mpeg4
        ) && !is_3gp
            && !is_avi)
    {
        settings.web_codec
    } else {
        WebCodec::H264
    };

    let hw_encoder = if settings.hw_accel
        && preset != Preset::Lossless
        && !is_wmv
        && !is_mpg
        && !is_ogv
        && !is_flv
    {
        match desired_codec {
            WebCodec::Vp9 | WebCodec::Vp8 | WebCodec::Mpeg4 => None,
            WebCodec::Av1 if !is_3gp && !is_avi => {
                pick_hw_encoder_for_media(HwCodec::Av1, &status.hw_accel, info.width, info.height)
            }
            WebCodec::H265 if !is_3gp && !is_avi => {
                pick_hw_encoder_for_media(HwCodec::Hevc, &status.hw_accel, info.width, info.height)
            }
            WebCodec::H264 if !is_webm => {
                pick_hw_encoder_for_media(HwCodec::H264, &status.hw_accel, info.width, info.height)
            }
            _ => None,
        }
    } else {
        None
    };

    let mut pre_input: Vec<&str> = Vec::new();
    let is_vaapi = hw_encoder.is_some_and(|e| e.ends_with("vaapi"));
    let is_mediacodec = hw_encoder.is_some_and(|e| e.ends_with("mediacodec"));
    // Skip `-hwaccel auto` for standalone Android MediaCodec because there is
    // no ANativeWindow/Surface target for zero-copy hardware decoding.
    if hw_encoder.is_some() && !is_vaapi && !is_mediacodec {
        pre_input.extend(["-hwaccel", "auto"]);
    }
    if is_vaapi {
        pre_input.extend(["-vaapi_device", "/dev/dri/renderD128"]);
    }

    let vaapi = is_vaapi;
    let mut args = base_args(input, &pre_input);
    args.extend(["-threads".into(), ffmpeg_threads.to_string()]);
    apply_metadata(&mut args, settings.strip_metadata);

    let (
        cap_w,
        cap_h,
        cap_fps,
        default_h264_crf,
        default_hevc_crf,
        default_vp9_crf,
        default_av1_crf,
        audio_kbps,
        mono,
    ) = match preset {
        Preset::Telegram => (1280, 1280, Some(30.0), 24, 28, 32, 34, 128, false),
        Preset::Web => (1920, 1080, Some(30.0), 25, 29, 32, 34, 96, false),
        Preset::Balanced => (1920, 1080, None, 22, 26, 30, 32, 160, false),
        Preset::High => (8192, 8192, None, 18, 22, 26, 26, 256, false),
        Preset::Extreme => (8192, 8192, Some(30.0), 28, 32, 36, 38, 64, true),
        Preset::Lossless => (8192, 8192, None, 0, 0, 0, 0, 256, false),
    };

    // Scale filter (in Convert mode without custom resize, keep original resolution unless Telegram/Web/Extreme preset caps apply).
    let (eff_w, eff_h, eff_fps) = if (mode == JobMode::Convert && preset == Preset::High)
        || (preset == Preset::Extreme
            && settings.resize_width.is_none()
            && settings.resize_height.is_none()
            && !vaapi)
    {
        (8192, 8192, None)
    } else {
        (cap_w, cap_h, cap_fps)
    };
    if preset != Preset::Extreme
        || settings.resize_width.is_some()
        || settings.resize_height.is_some()
        || vaapi
    {
        args.extend([
            "-vf".into(),
            video_filter(eff_w, eff_h, eff_fps, settings, info, vaapi),
        ]);
    }

    let custom_h264_crf = (settings.quality_mode == QualityMode::Quality)
        .then(|| quality_to_h264_crf(settings.quality));
    let custom_hevc_crf = (settings.quality_mode == QualityMode::Quality)
        .then(|| quality_to_hevc_crf(settings.quality));
    let custom_vp9_crf = (settings.quality_mode == QualityMode::Quality)
        .then(|| quality_to_vp9_crf(settings.quality));
    let custom_av1_crf = (settings.quality_mode == QualityMode::Quality)
        .then(|| quality_to_av1_crf(settings.quality));
    let target_kbps = if settings.quality_mode == QualityMode::TargetSize {
        settings
            .target_size_mb
            .and_then(|mb| target_video_kbps(mb, info.duration_secs, audio_kbps))
    } else {
        None
    };

    let push_rc = |args: &mut Vec<String>, default_crf: u32, custom_crf: Option<u32>| {
        if let Some(kbps) = target_kbps {
            let max = (kbps as f64 * 1.2) as u32;
            args.extend([
                "-b:v".into(),
                format!("{kbps}k"),
                "-maxrate".into(),
                format!("{max}k"),
                "-bufsize".into(),
                format!("{}k", kbps * 2),
            ]);
        } else {
            args.extend(["-crf".into(), custom_crf.unwrap_or(default_crf).to_string()]);
        }
    };

    let encoder_label: String;
    if is_wmv {
        encoder_label = "wmv2".to_string();
        args.extend(["-c:v".into(), "wmv2".into()]);
        if let Some(kbps) = target_kbps {
            args.extend(["-b:v".into(), format!("{kbps}k")]);
        } else {
            args.extend(["-q:v".into(), "4".into()]);
        }
    } else if is_mpg {
        encoder_label = "mpeg2video".to_string();
        args.extend(["-c:v".into(), "mpeg2video".into()]);
        if let Some(kbps) = target_kbps {
            args.extend(["-b:v".into(), format!("{kbps}k")]);
        } else {
            args.extend(["-q:v".into(), "4".into()]);
        }
    } else if is_ogv {
        if status.has_vp8 {
            encoder_label = "libvpx".to_string();
            args.extend([
                "-c:v".into(),
                "libvpx".into(),
                "-b:v".into(),
                format!("{}k", target_kbps.unwrap_or(1400)),
            ]);
        } else {
            encoder_label = "libtheora".to_string();
            args.extend(["-c:v".into(), "libtheora".into(), "-q:v".into(), "7".into()]);
        }
    } else if is_flv {
        encoder_label = "flv".to_string();
        args.extend(["-c:v".into(), "flv".into()]);
        if let Some(kbps) = target_kbps {
            args.extend(["-b:v".into(), format!("{kbps}k")]);
        } else {
            args.extend(["-q:v".into(), "4".into()]);
        }
    } else if preset == Preset::Lossless && !is_3gp && !is_avi && !is_webm {
        if status.has_x265 {
            encoder_label = "libx265-lossless".to_string();
            args.extend([
                "-c:v".into(),
                "libx265".into(),
                "-x265-params".into(),
                "lossless=1".into(),
                "-preset".into(),
                "faster".into(),
                "-tag:v".into(),
                "hvc1".into(),
            ]);
        } else {
            encoder_label = "libx264-lossless".to_string();
            args.extend([
                "-c:v".into(),
                "libx264".into(),
                "-qp".into(),
                "0".into(),
                "-preset".into(),
                "veryfast".into(),
            ]);
        }
    } else if let Some(encoder) = hw_encoder {
        encoder_label = encoder.to_string();
        let mc_kbps = estimate_mediacodec_kbps(preset, settings, info, encoder.starts_with("hevc_"));
        hw_encoder_flags(
            &mut args,
            encoder,
            if encoder.starts_with("av1_") {
                custom_av1_crf
            } else if encoder.starts_with("hevc_") {
                custom_hevc_crf
            } else {
                custom_h264_crf
            },
            target_kbps,
            mc_kbps,
            &ext,
        );
        if preset == Preset::Telegram
            && !encoder.ends_with("mediacodec")
            && target_kbps.is_none()
            && custom_h264_crf.is_none()
        {
            args.extend([
                "-maxrate".into(),
                "2400k".into(),
                "-bufsize".into(),
                "4800k".into(),
            ]);
        }
    } else {
        match desired_codec {
            WebCodec::Vp9 if status.has_vp9 => {
                encoder_label = "libvpx-vp9".to_string();
                args.extend(["-c:v".into(), "libvpx-vp9".into()]);
                if let Some(kbps) = target_kbps {
                    args.extend(["-b:v".into(), format!("{kbps}k")]);
                } else {
                    args.extend([
                        "-crf".into(),
                        custom_vp9_crf.unwrap_or(default_vp9_crf).to_string(),
                        "-b:v".into(),
                        "0".into(),
                    ]);
                }
                args.extend([
                    "-deadline".into(),
                    "good".into(),
                    "-cpu-used".into(),
                    "6".into(),
                    "-row-mt".into(),
                    "1".into(),
                ]);
            }
            WebCodec::Vp8 if status.has_vp8 => {
                encoder_label = "libvpx".to_string();
                args.extend(["-c:v".into(), "libvpx".into()]);
                let kbps = target_kbps.unwrap_or(1500);
                args.extend([
                    "-b:v".into(),
                    format!("{kbps}k"),
                    "-crf".into(),
                    custom_vp9_crf.unwrap_or(default_vp9_crf).to_string(),
                    "-deadline".into(),
                    "good".into(),
                    "-cpu-used".into(),
                    "4".into(),
                ]);
            }
            WebCodec::Av1 if status.has_av1 && !is_3gp && !is_avi => {
                if let Some(enc) = &status.av1_encoder {
                    encoder_label = enc.clone();
                    args.extend(["-c:v".into(), enc.clone()]);
                    if enc == "libsvtav1" {
                        args.extend(["-preset".into(), "8".into()]);
                        push_rc(&mut args, default_av1_crf, custom_av1_crf);
                    } else if enc == "libaom-av1" {
                        args.extend(["-cpu-used".into(), "6".into(), "-row-mt".into(), "1".into()]);
                        if let Some(kbps) = target_kbps {
                            args.extend(["-b:v".into(), format!("{kbps}k")]);
                        } else {
                            args.extend([
                                "-crf".into(),
                                custom_av1_crf.unwrap_or(default_av1_crf).to_string(),
                                "-b:v".into(),
                                "0".into(),
                            ]);
                        }
                    } else {
                        push_rc(&mut args, default_av1_crf, custom_av1_crf);
                    }
                    args.extend(["-pix_fmt".into(), "yuv420p".into()]);
                } else {
                    encoder_label = "libx264".to_string();
                }
            }
            WebCodec::H265 if status.has_x265 && !is_3gp && !is_avi => {
                encoder_label = "libx265".to_string();
                args.extend([
                    "-c:v".into(),
                    "libx265".into(),
                    "-preset".into(),
                    "faster".into(),
                ]);
                push_rc(&mut args, default_hevc_crf, custom_hevc_crf);
                args.extend([
                    "-tag:v".into(),
                    "hvc1".into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                ]);
            }
            WebCodec::Mpeg4 if status.has_mpeg4 => {
                encoder_label = "mpeg4".to_string();
                args.extend(["-c:v".into(), "mpeg4".into()]);
                if let Some(kbps) = target_kbps {
                    args.extend(["-b:v".into(), format!("{kbps}k")]);
                } else {
                    args.extend(["-q:v".into(), "5".into()]);
                }
                args.extend(["-pix_fmt".into(), "yuv420p".into()]);
            }
            _ => {
                encoder_label = "libx264".to_string();
                args.extend([
                    "-c:v".into(),
                    "libx264".into(),
                    "-preset".into(),
                    "veryfast".into(),
                ]);
                push_rc(&mut args, default_h264_crf, custom_h264_crf);
                if preset == Preset::Telegram && target_kbps.is_none() && custom_h264_crf.is_none()
                {
                    args.extend([
                        "-maxrate".into(),
                        "2400k".into(),
                        "-bufsize".into(),
                        "4800k".into(),
                    ]);
                }
                args.extend(["-pix_fmt".into(), "yuv420p".into()]);
            }
        }
    }

    push_container_audio(
        &mut args,
        &ext,
        audio_kbps,
        mono,
        settings.audio_codec,
        status,
        preset == Preset::Lossless,
    );

    if is_faststart_mp4 {
        args.extend(["-movflags".into(), "+faststart".into()]);
    }

    args.extend(["-progress".into(), "pipe:1".into(), "-nostats".into()]);
    args.push(output.into());
    EncodePlan {
        args,
        hw_encoder,
        encoder_label,
    }
}

/// Build the full ffmpeg argument list for an audio compression or conversion job.
#[allow(clippy::too_many_arguments)]
pub fn build_audio_args(
    mode: JobMode,
    preset: Preset,
    target_ext: &str,
    input: &str,
    output: &str,
    settings: &Settings,
    status: &FfmpegStatus,
    info: &MediaInfo,
    strip_video: bool,
) -> Vec<String> {
    build_audio_args_with_threads(
        mode,
        preset,
        target_ext,
        input,
        output,
        settings,
        status,
        info,
        strip_video,
        0,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_audio_args_with_threads(
    _mode: JobMode,
    preset: Preset,
    target_ext: &str,
    input: &str,
    output: &str,
    settings: &Settings,
    status: &FfmpegStatus,
    info: &MediaInfo,
    strip_video: bool,
    ffmpeg_threads: u32,
) -> Vec<String> {
    let ext = normalize_format(target_ext);
    let mut args = base_args(input, &[]);
    args.extend(["-threads".into(), ffmpeg_threads.to_string()]);
    if strip_video {
        args.push("-vn".into());
    }
    apply_metadata(&mut args, settings.strip_metadata);

    let (default_kbps, mono, sample_rate) = match preset {
        Preset::Telegram => (96, false, Some(48_000)),
        Preset::Web => (128, false, None),
        Preset::Balanced => (160, false, None),
        Preset::High => (256, false, None),
        Preset::Extreme => (64, true, Some(32_000)),
        Preset::Lossless => (320, false, None),
    };

    let kbps = match settings.quality_mode {
        QualityMode::Quality => quality_to_audio_kbps(settings.quality),
        QualityMode::TargetSize => settings
            .target_size_mb
            .and_then(|mb| target_audio_kbps(mb, info.duration_secs))
            .unwrap_or(default_kbps),
        QualityMode::Preset => default_kbps,
    };

    match ext.as_str() {
        "mp3" => {
            if status.has_mp3 {
                args.extend([
                    "-c:a".into(),
                    "libmp3lame".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]);
            } else {
                args.extend([
                    "-c:a".into(),
                    "aac".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]);
            }
        }
        "opus" => {
            if status.has_opus {
                args.extend([
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]);
            } else {
                args.extend([
                    "-c:a".into(),
                    "aac".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]);
            }
        }
        "ogg" => {
            if status.has_vorbis {
                args.extend([
                    "-c:a".into(),
                    "libvorbis".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]);
            } else if status.has_opus {
                args.extend([
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]);
            } else {
                args.extend([
                    "-c:a".into(),
                    "aac".into(),
                    "-b:a".into(),
                    format!("{kbps}k"),
                ]);
            }
        }
        "flac" => {
            let level = if settings.quality_mode == QualityMode::Quality {
                ((100 - settings.quality.clamp(1, 100)) * 12 / 100).clamp(0, 12)
            } else if preset == Preset::Extreme {
                12
            } else {
                8
            };
            args.extend([
                "-c:a".into(),
                "flac".into(),
                "-compression_level".into(),
                level.to_string(),
            ]);
        }
        "wav" => {
            args.extend(["-c:a".into(), "pcm_s16le".into()]);
            if preset == Preset::Extreme {
                args.extend(["-ar".into(), "22050".into(), "-ac".into(), "1".into()]);
            }
        }
        "aiff" => {
            args.extend(["-c:a".into(), "pcm_s16be".into()]);
        }
        "wma" => {
            args.extend([
                "-c:a".into(),
                "wmav2".into(),
                "-b:a".into(),
                format!("{kbps}k"),
            ]);
        }
        "ac3" => {
            let ac3_kbps = kbps.max(96);
            args.extend([
                "-c:a".into(),
                "ac3".into(),
                "-b:a".into(),
                format!("{ac3_kbps}k"),
            ]);
        }
        _ => {
            // m4a / aac
            args.extend([
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                format!("{kbps}k"),
            ]);
            if ext == "m4a" {
                args.extend(["-movflags".into(), "+faststart".into()]);
            }
        }
    }

    if mono && !matches!(ext.as_str(), "flac" | "wav" | "aiff") {
        args.extend(["-ac".into(), "1".into()]);
    }
    if let Some(sr) = sample_rate {
        if !matches!(ext.as_str(), "flac" | "wav" | "aiff") {
            args.extend(["-ar".into(), sr.to_string()]);
        }
    }
    args.push(output.into());
    args
}

/// Build the full ffmpeg argument list for an image job (compress or convert).
#[cfg(test)]
pub fn build_image_args(
    preset: Preset,
    input: &str,
    output: &str,
    settings: &Settings,
) -> Vec<String> {
    let ext = Path::new(output)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_else(|| "webp".to_string());
    build_image_args_for_ext(JobMode::Compress, preset, &ext, input, output, settings)
}

pub fn build_image_args_for_ext(
    mode: JobMode,
    preset: Preset,
    target_ext: &str,
    input: &str,
    output: &str,
    settings: &Settings,
) -> Vec<String> {
    let ext = normalize_format(target_ext);
    let mut args = base_args(input, &[]);
    apply_metadata(&mut args, settings.strip_metadata);

    let (cap_w, cap_h, default_webp_q, default_jpg_q) = match preset {
        Preset::Telegram => (1280, 1280, 78, 3),
        Preset::Web => (1920, 1920, 78, 4),
        Preset::Balanced => (2048, 2048, 84, 3),
        Preset::High => (8192, 8192, 92, 2),
        Preset::Extreme => (1600, 1600, 55, 7),
        Preset::Lossless => (8192, 8192, 100, 2),
    };

    let custom_q = (settings.quality_mode == QualityMode::Quality).then_some(settings.quality);

    let scale = if ext == "ico" {
        "scale=w='min(256,iw)':h='min(256,ih)':force_original_aspect_ratio=decrease".to_string()
    } else if mode == JobMode::Convert
        && preset == Preset::High
        && settings.resize_width.is_none()
        && settings.resize_height.is_none()
    {
        String::new()
    } else {
        resolve_scale_filter(cap_w, cap_h, settings)
    };
    if !scale.is_empty() {
        args.extend(["-vf".into(), scale]);
    }

    match ext.as_str() {
        "webp" => {
            if preset == Preset::Lossless && custom_q.is_none() {
                args.extend([
                    "-c:v".into(),
                    "libwebp".into(),
                    "-lossless".into(),
                    "1".into(),
                    "-compression_level".into(),
                    "4".into(),
                ]);
            } else {
                let q = custom_q.unwrap_or(default_webp_q).clamp(5, 100);
                args.extend([
                    "-c:v".into(),
                    "libwebp".into(),
                    "-q:v".into(),
                    q.to_string(),
                    "-compression_level".into(),
                    "4".into(),
                ]);
            }
        }
        "png" => {
            args.extend([
                "-c:v".into(),
                "png".into(),
                "-compression_level".into(),
                if preset == Preset::Extreme || preset == Preset::Lossless {
                    "9".into()
                } else {
                    "6".into()
                },
            ]);
        }
        "avif" => {
            let crf = custom_q.map_or(32, |q| (63 - (q * 48 / 100)).clamp(12, 55));
            args.extend([
                "-c:v".into(),
                "libaom-av1".into(),
                "-still-picture".into(),
                "1".into(),
                "-crf".into(),
                crf.to_string(),
                "-b:v".into(),
                "0".into(),
                "-cpu-used".into(),
                "6".into(),
            ]);
        }
        "bmp" => args.extend(["-c:v".into(), "bmp".into()]),
        "tif" | "tiff" => args.extend(["-c:v".into(), "tiff".into()]),
        "tga" => args.extend(["-c:v".into(), "tga".into()]),
        "ppm" => args.extend(["-c:v".into(), "ppm".into()]),
        "ico" => args.extend(["-c:v".into(), "png".into()]),
        _ => {
            // jpg / jpeg
            let q = custom_q.map_or(default_jpg_q, quality_to_jpeg_q);
            args.extend(["-q:v".into(), q.to_string()]);
        }
    }

    args.push(output.into());
    args
}

/// `true` for GIF inputs.
pub fn is_gif(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
}

/// Full ffmpeg argument list for an animated (or static) GIF job.
pub fn build_gif_args(
    preset: Preset,
    input: &str,
    output: &str,
    settings: &Settings,
    source_fps: Option<f32>,
) -> Vec<String> {
    let mut args = base_args(input, &[]);
    apply_metadata(&mut args, settings.strip_metadata);

    let (cap, max_fps, colors, dither) = match preset {
        Preset::Telegram => (1280, 25, 256, "bayer:bayer_scale=3"),
        Preset::Web => (1920, 20, 256, "bayer:bayer_scale=3"),
        Preset::Balanced => (1920, 24, 256, "bayer:bayer_scale=2"),
        Preset::High | Preset::Lossless => (4096, 30, 256, "floyd_steinberg"),
        Preset::Extreme => (1600, 12, 128, "bayer:bayer_scale=5"),
    };

    let fps_filter = match source_fps {
        Some(fps) if fps > max_fps as f32 + 0.5 => format!("fps={max_fps},"),
        _ => String::new(),
    };
    let scale = resolve_scale_filter(cap, cap, settings);
    let filter = format!(
        "{fps_filter}{scale},split[a][b];[a]palettegen=max_colors={colors}:stats_mode=diff[p];[b][p]paletteuse=dither={dither}:diff_mode=rectangle",
    );
    args.extend(["-filter_complex".into(), filter]);
    args.push(output.into());
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(has_x265: bool, has_vp9: bool) -> FfmpegStatus {
        FfmpegStatus {
            ffmpeg_path: Some("/usr/bin/ffmpeg".into()),
            ffprobe_path: Some("/usr/bin/ffprobe".into()),
            version: Some("9.1".into()),
            source: "system".into(),
            has_x265,
            has_vp9,
            has_vp8: has_vp9,
            has_av1: false,
            has_mpeg4: true,
            has_mp3: true,
            has_opus: true,
            has_vorbis: true,
            has_flac: true,
            has_wmav2: true,
            has_ac3: true,
            has_avif: false,
            av1_encoder: None,
            hw_accel: HwAccelStatus::default(),
        }
    }

    fn media(w: u32, h: u32, fps: f32) -> MediaInfo {
        MediaInfo {
            duration_secs: Some(60.0),
            width: Some(w),
            height: Some(h),
            fps: Some(fps),
            has_audio: true,
            video_codec: Some("h264".into()),
            audio_codec: Some("aac".into()),
            sample_rate: Some(48000),
            channels: Some(2),
        }
    }

    fn settings() -> Settings {
        Settings::default()
    }

    fn arg<'a>(args: &'a [String], flag: &str) -> Option<&'a String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    }

    #[test]
    fn every_conversion_format_is_supported_for_compression() {
        for ext in VIDEO_FORMATS {
            assert_eq!(format_kind(ext), Some(JobKind::Video), "video: {ext}");
        }
        for ext in IMAGE_FORMATS {
            assert_eq!(format_kind(ext), Some(JobKind::Image), "image: {ext}");
        }
        for ext in AUDIO_FORMATS {
            assert_eq!(format_kind(ext), Some(JobKind::Audio), "audio: {ext}");
        }
        assert!(is_valid_conversion(JobKind::Video, "mp3"));
        assert!(is_valid_conversion(JobKind::Video, "gif"));
        assert!(is_valid_conversion(JobKind::Audio, "flac"));
        assert!(is_valid_conversion(JobKind::Image, "ico"));
        assert!(!is_valid_conversion(JobKind::Audio, "mp4"));
    }

    #[test]
    fn output_ext_covers_all_presets_and_kinds() {
        assert_eq!(
            output_ext(Preset::Telegram, JobKind::Video, WebCodec::H264, false),
            "mp4"
        );
        assert_eq!(
            output_ext(Preset::Telegram, JobKind::Audio, WebCodec::H264, false),
            "m4a"
        );
        assert_eq!(
            output_ext(Preset::Extreme, JobKind::Audio, WebCodec::H264, false),
            "opus"
        );
        assert_eq!(
            output_ext(Preset::Lossless, JobKind::Audio, WebCodec::H264, false),
            "flac"
        );
        assert_eq!(
            output_ext(Preset::Lossless, JobKind::Image, WebCodec::H264, false),
            "png"
        );
        assert_eq!(
            output_ext(Preset::Web, JobKind::Video, WebCodec::Vp9, true),
            "webm"
        );
        assert_eq!(
            output_ext(Preset::Web, JobKind::Video, WebCodec::Vp9, false),
            "mp4"
        );
    }

    #[test]
    fn telegram_plan_uses_cpu_h264_with_faststart() {
        let args = plan_video(
            Preset::Telegram,
            &settings(),
            &status(false, false),
            "/in.mp4",
            "/out.mp4",
            &media(1920, 1080, 60.0),
        )
        .args;
        assert_eq!(arg(&args, "-c:v").unwrap(), "libx264");
        assert_eq!(arg(&args, "-crf").unwrap(), "24");
        assert_eq!(arg(&args, "-movflags").unwrap(), "+faststart");
        assert_eq!(arg(&args, "-preset").unwrap(), "veryfast");
        assert_eq!(arg(&args, "-threads").unwrap(), "0");
        let vf = arg(&args, "-vf").unwrap();
        assert!(vf.contains("fps=30"));
        assert!(vf.contains("1280"));
    }

    #[test]
    fn web_vp9_and_av1_plans_choose_expected_encoders() {
        let mut s = settings();
        s.web_codec = WebCodec::Vp9;
        let args = plan_video_for_ext(
            JobMode::Convert,
            Preset::Web,
            "webm",
            &s,
            &status(false, true),
            "/in.mkv",
            "/out.webm",
            &media(1920, 1080, 30.0),
        )
        .args;
        assert_eq!(arg(&args, "-c:v").unwrap(), "libvpx-vp9");
        assert_eq!(arg(&args, "-c:a").unwrap(), "libopus");

        let mut av1_status = status(true, true);
        av1_status.has_av1 = true;
        av1_status.av1_encoder = Some("libsvtav1".into());
        s.web_codec = WebCodec::Av1;
        let av1_args = plan_video_for_ext(
            JobMode::Compress,
            Preset::Balanced,
            "mp4",
            &s,
            &av1_status,
            "/in.mp4",
            "/out.mp4",
            &media(1920, 1080, 30.0),
        )
        .args;
        assert_eq!(arg(&av1_args, "-c:v").unwrap(), "libsvtav1");
    }

    #[test]
    fn video_to_audio_extraction_strips_video_stream() {
        let args = plan_video_for_ext(
            JobMode::Convert,
            Preset::Balanced,
            "mp3",
            &settings(),
            &status(true, true),
            "/in.mp4",
            "/out.mp3",
            &media(1920, 1080, 30.0),
        )
        .args;
        assert!(args.iter().any(|a| a == "-vn"));
        assert_eq!(arg(&args, "-c:a").unwrap(), "libmp3lame");
    }

    #[test]
    fn audio_compression_respects_preset_quality_and_target_size() {
        let mut s = settings();
        s.quality_mode = QualityMode::TargetSize;
        s.target_size_mb = Some(1.0);
        let args = build_audio_args(
            JobMode::Compress,
            Preset::Balanced,
            "mp3",
            "/in.wav",
            "/out.mp3",
            &s,
            &status(false, false),
            &media(0, 0, 0.0),
            false,
        );
        assert_eq!(arg(&args, "-c:a").unwrap(), "libmp3lame");
        assert!(arg(&args, "-b:a").is_some());

        let flac = build_audio_args(
            JobMode::Compress,
            Preset::Lossless,
            "flac",
            "/in.wav",
            "/out.flac",
            &settings(),
            &status(false, false),
            &media(0, 0, 0.0),
            false,
        );
        assert_eq!(arg(&flac, "-c:a").unwrap(), "flac");
    }

    #[test]
    fn ico_conversion_caps_dimensions_to_256() {
        let args = build_image_args_for_ext(
            JobMode::Convert,
            Preset::High,
            "ico",
            "/in.png",
            "/out.ico",
            &settings(),
        );
        let vf = arg(&args, "-vf").unwrap();
        assert!(vf.contains("min(256,iw)"), "got: {vf}");
        assert_eq!(arg(&args, "-c:v").unwrap(), "png");
    }

    #[test]
    fn extreme_plan_prefers_x265_over_x264() {
        let args = plan_video(
            Preset::Extreme,
            &settings(),
            &status(true, false),
            "/in.mp4",
            "/out.mp4",
            &media(3840, 2160, 60.0),
        )
        .args;
        assert_eq!(arg(&args, "-c:v").unwrap(), "libx265");
        assert_eq!(arg(&args, "-tag:v").unwrap(), "hvc1");

        let args = plan_video(
            Preset::Extreme,
            &settings(),
            &status(false, false),
            "/in.mp4",
            "/out.mp4",
            &media(3840, 2160, 60.0),
        )
        .args;
        assert_eq!(arg(&args, "-c:v").unwrap(), "libx264");
    }

    #[test]
    fn hw_encoder_is_picked_only_from_verified_list() {
        let mut st = status(true, false);
        st.hw_accel = HwAccelStatus {
            available: true,
            encoders: vec!["h264_nvenc".into()],
            vendor: Some("nvidia".into()),
            capabilities: Vec::new(),
        };
        let mut hw_settings = settings();
        hw_settings.hw_accel = true;
        let plan = plan_video(
            Preset::Telegram,
            &hw_settings,
            &st,
            "/in.mp4",
            "/out.mp4",
            &media(1280, 720, 30.0),
        );
        assert_eq!(plan.hw_encoder, Some("h264_nvenc"));
        hw_settings.hw_accel = false;
        let plan = plan_video(
            Preset::Telegram,
            &hw_settings,
            &st,
            "/in.mp4",
            "/out.mp4",
            &media(1280, 720, 30.0),
        );
        assert_eq!(plan.hw_encoder, None);
    }

    #[test]
    fn mediacodec_uses_ndk_vbr_nv12_and_respects_resolution_limits() {
        use crate::resources::HwEncoderCapability;
        let mut st = status(true, false);
        st.hw_accel = HwAccelStatus {
            available: true,
            encoders: vec!["h264_mediacodec".into(), "hevc_mediacodec".into()],
            vendor: Some("android".into()),
            capabilities: vec![HwEncoderCapability {
                encoder: "h264_mediacodec".into(),
                codec_name: Some("c2.qti.avc.encoder".into()),
                codec: "h264".into(),
                hardware_accelerated: true,
                max_width: Some(1920),
                max_height: Some(1080),
                pixel_formats: vec!["nv12".into()],
            }],
        };
        let mut s = settings();
        s.hw_accel = true;

        let plan_1080 = plan_video_for_ext_with_threads(
            JobMode::Compress,
            Preset::Balanced,
            "mp4",
            &s,
            &st,
            "/in.mp4",
            "/out.mp4",
            &media(1920, 1080, 30.0),
            3,
        );
        assert_eq!(plan_1080.hw_encoder, Some("h264_mediacodec"));
        assert_eq!(arg(&plan_1080.args, "-ndk_codec").unwrap(), "1");
        assert_eq!(arg(&plan_1080.args, "-bitrate_mode").unwrap(), "vbr");
        assert_eq!(arg(&plan_1080.args, "-pix_fmt").unwrap(), "nv12");
        assert_eq!(arg(&plan_1080.args, "-bsf:v").unwrap(), "extract_extradata");
        assert_eq!(arg(&plan_1080.args, "-threads").unwrap(), "3");
        assert!(arg(&plan_1080.args, "-hwaccel").is_none());

        // 4K video exceeds declared 1080p MediaCodec cap → falls back straight to libx264.
        let plan_4k = plan_video_for_ext_with_threads(
            JobMode::Compress,
            Preset::High,
            "mp4",
            &s,
            &st,
            "/in4k.mp4",
            "/out4k.mp4",
            &media(3840, 2160, 30.0),
            2,
        );
        assert_eq!(plan_4k.hw_encoder, None);
        assert_eq!(arg(&plan_4k.args, "-c:v").unwrap(), "libx264");
        assert_eq!(arg(&plan_4k.args, "-threads").unwrap(), "2");
    }

    #[test]
    fn image_args_and_gif_args_work_across_presets() {
        let s = settings();
        let args = build_image_args(Preset::Web, "/in.png", "/out.webp", &s);
        assert_eq!(arg(&args, "-c:v").unwrap(), "libwebp");
        let lossless = build_image_args(Preset::Lossless, "/in.png", "/out.webp", &s);
        assert_eq!(arg(&lossless, "-lossless").unwrap(), "1");
        let gif = build_gif_args(Preset::Balanced, "/in.gif", "/out.gif", &s, Some(40.0));
        assert!(arg(&gif, "-filter_complex").unwrap().contains("palettegen"));
    }

    #[test]
    fn quality_and_target_size_and_resize_apply_to_video_plan() {
        let mut s = settings();
        s.quality_mode = QualityMode::Quality;
        s.quality = 40;
        s.resize_width = Some(640);
        s.resize_height = Some(360);
        s.keep_aspect = false;
        let args = plan_video(
            Preset::Telegram,
            &s,
            &status(false, false),
            "/in.mp4",
            "/out.mp4",
            &media(1920, 1080, 30.0),
        )
        .args;
        assert_eq!(
            arg(&args, "-crf").unwrap(),
            &quality_to_h264_crf(40).to_string()
        );
        assert!(arg(&args, "-vf")
            .unwrap()
            .contains("scale=w=640:h=360:force_divisible_by=2"));

        s.quality_mode = QualityMode::TargetSize;
        s.target_size_mb = Some(5.0);
        let args = plan_video(
            Preset::Web,
            &s,
            &status(false, false),
            "/in.mp4",
            "/out.mp4",
            &media(1920, 1080, 30.0),
        )
        .args;
        assert!(arg(&args, "-b:v").is_some());
        assert!(arg(&args, "-crf").is_none());
    }
}
