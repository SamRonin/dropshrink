//! Cross-platform hardware capability, thermal, and resource budget manager.
//!
//! Desktop keeps full auto-threading (`-threads 0`) and user-selected parallel
//! slots. Android reads `android_device_caps.json` (written natively by Kotlin
//! using `MediaCodecList`, `ActivityManager`, `StatFs`, and `PowerManager`) so
//! encoding dynamically caps threads/concurrency under thermal or RAM pressure
//! and skips hardware encoders whose real limits cannot handle a given input.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Real device encoder capability reported by Android's `MediaCodecList`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct HwEncoderCapability {
    /// FFmpeg encoder name, e.g. `"h264_mediacodec"` or `"hevc_mediacodec"`.
    pub encoder: String,
    /// Native codec name, e.g. `"c2.qti.avc.encoder"`.
    pub codec_name: Option<String>,
    /// Normalized codec family (`"h264"`, `"hevc"`, `"av1"`).
    pub codec: String,
    pub hardware_accelerated: bool,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub pixel_formats: Vec<String>,
}

/// Device snapshot persisted atomically by Android Kotlin (`MainActivity`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeviceCapabilities {
    pub is_android: bool,
    pub cpu_cores: u32,
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub free_storage_mb: u64,
    pub low_ram_device: bool,
    /// Android `PowerManager.THERMAL_STATUS_*` (`0` = none .. `6` = shutdown).
    pub thermal_status: u32,
    pub hw_encoders: Vec<HwEncoderCapability>,
    pub updated_at_ms: u64,
}

/// Runtime resource policy computed from [`DeviceCapabilities`] and settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourcePolicy {
    /// Passed to FFmpeg `-threads`. `0` = auto (desktop).
    pub ffmpeg_threads: u32,
    /// Effective upper bound on simultaneous encodes.
    pub effective_max_concurrent: u32,
    /// Whether background card thumbnail generation should proceed right now.
    pub allow_thumbnails: bool,
    /// `"none"` | `"moderate"` | `"severe"`
    pub throttle_level: String,
    pub thermal_status: u32,
    pub low_ram: bool,
    pub available_ram_mb: u64,
    pub free_storage_mb: u64,
    pub cpu_cores: u32,
    pub hw_fallback_counts: HashMap<String, u32>,
}

pub fn host_cpu_cores() -> u32 {
    std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(4)
        .max(1)
}

pub const DEVICE_CAPS_FILE: &str = "android_device_caps.json";

/// Read the latest Android capabilities file when present.
pub fn load_device_caps(cache_dir: &Path) -> Option<DeviceCapabilities> {
    let raw = std::fs::read_to_string(cache_dir.join(DEVICE_CAPS_FILE)).ok()?;
    let mut caps: DeviceCapabilities = serde_json::from_str(&raw).ok()?;
    if caps.cpu_cores == 0 {
        caps.cpu_cores = host_cpu_cores();
    }
    Some(caps)
}

/// Compute the active resource policy for desktop or Android.
/// Pure function so every thermal/RAM/core branch is unit-tested deterministically.
pub fn compute_policy(
    caps: Option<&DeviceCapabilities>,
    user_max_concurrent: u32,
    is_android: bool,
) -> ResourcePolicy {
    let user_max = user_max_concurrent.clamp(1, crate::state::MAX_CONCURRENT_SLOTS);
    let cores = caps
        .map(|c| c.cpu_cores)
        .filter(|&c| c > 0)
        .unwrap_or_else(host_cpu_cores);

    if !is_android && !caps.is_some_and(|c| c.is_android) {
        return ResourcePolicy {
            ffmpeg_threads: 0,
            effective_max_concurrent: user_max,
            allow_thumbnails: true,
            throttle_level: "none".to_string(),
            thermal_status: 0,
            low_ram: false,
            available_ram_mb: caps.map_or(0, |c| c.available_ram_mb),
            free_storage_mb: caps.map_or(0, |c| c.free_storage_mb),
            cpu_cores: cores,
            hw_fallback_counts: HashMap::new(),
        };
    }

    let thermal = caps.map_or(0, |c| c.thermal_status);
    let low_ram = caps.is_some_and(|c| c.low_ram_device);
    let avail_ram = caps.map_or(0, |c| c.available_ram_mb);
    let free_storage = caps.map_or(0, |c| c.free_storage_mb);
    let ram_pressure = low_ram || (avail_ram > 0 && avail_ram < 512);

    // Reserve CPU headroom on mobile so the WebView UI stays smooth and cool.
    if thermal >= 4 {
        ResourcePolicy {
            ffmpeg_threads: 1,
            effective_max_concurrent: 1,
            allow_thumbnails: false,
            throttle_level: "severe".to_string(),
            thermal_status: thermal,
            low_ram,
            available_ram_mb: avail_ram,
            free_storage_mb: free_storage,
            cpu_cores: cores,
            hw_fallback_counts: HashMap::new(),
        }
    } else if thermal >= 2 || ram_pressure {
        ResourcePolicy {
            ffmpeg_threads: cores.clamp(1, 2),
            effective_max_concurrent: 1,
            allow_thumbnails: false,
            throttle_level: "moderate".to_string(),
            thermal_status: thermal,
            low_ram,
            available_ram_mb: avail_ram,
            free_storage_mb: free_storage,
            cpu_cores: cores,
            hw_fallback_counts: HashMap::new(),
        }
    } else {
        // Leave ~2 cores free on big.LITTLE SoCs for UI, audio, and system.
        let threads = cores.saturating_sub(2).clamp(2, 4).min(cores);
        let max_allowed = if cores >= 6 && !low_ram && (avail_ram == 0 || avail_ram >= 1536) {
            2
        } else {
            1
        };
        ResourcePolicy {
            ffmpeg_threads: threads,
            effective_max_concurrent: user_max.min(max_allowed),
            allow_thumbnails: true,
            throttle_level: "none".to_string(),
            thermal_status: thermal,
            low_ram,
            available_ram_mb: avail_ram,
            free_storage_mb: free_storage,
            cpu_cores: cores,
            hw_fallback_counts: HashMap::new(),
        }
    }
}

/// Check whether an encoder's declared resolution ceiling can handle the input
/// (checks both landscape and portrait orientation since mobile HW encoders
/// accept swapped dimensions on most SoCs).
pub fn capability_allows_dimensions(
    cap: &HwEncoderCapability,
    width: Option<u32>,
    height: Option<u32>,
) -> bool {
    let (Some(w), Some(h)) = (width, height) else {
        return true;
    };
    let (Some(max_w), Some(max_h)) = (cap.max_width, cap.max_height) else {
        return true;
    };
    if max_w == 0 || max_h == 0 {
        return true;
    }
    let normal_fit = w <= max_w && h <= max_h;
    let rotated_fit = h <= max_w && w <= max_h;
    normal_fit || rotated_fit
}

/// Pick an adaptive stream-copy buffer size for Android `content://` imports.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn import_buffer_bytes(caps: Option<&DeviceCapabilities>) -> usize {
    let low_ram = caps.is_some_and(|c| c.low_ram_device);
    let avail = caps.map_or(0, |c| c.available_ram_mb);
    if low_ram || (avail > 0 && avail < 768) {
        1024 * 1024
    } else {
        4 * 1024 * 1024
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_policy_keeps_auto_threads_and_user_concurrency() {
        let policy = compute_policy(None, 5, false);
        assert_eq!(policy.ffmpeg_threads, 0);
        assert_eq!(policy.effective_max_concurrent, 5);
        assert!(policy.allow_thumbnails);
        assert_eq!(policy.throttle_level, "none");
    }

    #[test]
    fn android_policy_caps_threads_and_reacts_to_thermal_and_ram() {
        let normal = DeviceCapabilities {
            is_android: true,
            cpu_cores: 8,
            available_ram_mb: 3072,
            thermal_status: 0,
            ..Default::default()
        };
        let p = compute_policy(Some(&normal), 4, true);
        assert_eq!(p.ffmpeg_threads, 4);
        assert_eq!(p.effective_max_concurrent, 2);
        assert!(p.allow_thumbnails);
        assert_eq!(p.throttle_level, "none");

        let warm = DeviceCapabilities {
            thermal_status: 2,
            ..normal.clone()
        };
        let pw = compute_policy(Some(&warm), 4, true);
        assert_eq!(pw.ffmpeg_threads, 2);
        assert_eq!(pw.effective_max_concurrent, 1);
        assert!(!pw.allow_thumbnails);
        assert_eq!(pw.throttle_level, "moderate");

        let critical = DeviceCapabilities {
            thermal_status: 4,
            ..normal.clone()
        };
        let pc = compute_policy(Some(&critical), 4, true);
        assert_eq!(pc.ffmpeg_threads, 1);
        assert_eq!(pc.effective_max_concurrent, 1);
        assert!(!pc.allow_thumbnails);
        assert_eq!(pc.throttle_level, "severe");

        let low_ram = DeviceCapabilities {
            low_ram_device: true,
            available_ram_mb: 380,
            ..normal
        };
        let pr = compute_policy(Some(&low_ram), 4, true);
        assert_eq!(pr.throttle_level, "moderate");
        assert_eq!(pr.effective_max_concurrent, 1);
        assert_eq!(import_buffer_bytes(Some(&low_ram)), 1024 * 1024);
    }

    #[test]
    fn capability_checks_both_landscape_and_portrait_dimensions() {
        let cap = HwEncoderCapability {
            encoder: "h264_mediacodec".into(),
            codec: "h264".into(),
            hardware_accelerated: true,
            max_width: Some(1920),
            max_height: Some(1080),
            ..Default::default()
        };
        assert!(capability_allows_dimensions(&cap, Some(1920), Some(1080)));
        assert!(capability_allows_dimensions(&cap, Some(1080), Some(1920)));
        assert!(!capability_allows_dimensions(&cap, Some(3840), Some(2160)));
        assert!(capability_allows_dimensions(&cap, None, None));
    }
}
