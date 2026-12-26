//! Lightweight cross-platform in-app updater backed by GitHub Releases.
//!
//! Uses `ureq` (with bundled rustls/webpki roots) so there are zero OpenSSL
//! dependencies across Windows, macOS, Linux, and Android, and no external
//! signing key configuration is required to check for or download official
//! releases. Downloads are restricted to HTTPS GitHub release hosts and
//! streamed directly into `$APPCACHE/updates/` with live progress events.

use std::io::{Read, Write};
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};

const REPO_API_LATEST: &str = "https://api.github.com/repos/SamRonin/dropshrink/releases/latest";

const ALLOWED_DOWNLOAD_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    pub release_notes: String,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    /// "restarting" | "opened" | "android_install"
    pub action: String,
    pub path: String,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Parse a semver-like string (`"v0.7.0"` or `"0.7.0"`) into `(major, minor, patch)`.
pub(crate) fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub(crate) fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Verify a download URL uses HTTPS and points to an allowed GitHub host.
pub(crate) fn validate_download_url(raw: &str) -> Result<(), String> {
    let rest = raw
        .strip_prefix("https://")
        .ok_or_else(|| "update_invalid_url: must use https".to_string())?;
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if ALLOWED_DOWNLOAD_HOSTS.contains(&host.as_str()) {
        Ok(())
    } else {
        Err(format!("update_invalid_url: disallowed host {host}"))
    }
}

/// Ensure an asset filename cannot traverse directories.
pub(crate) fn sanitize_asset_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return Err(format!("update_invalid_asset_name: {name}"));
    }
    Ok(trimmed.to_string())
}

/// Pick the best release asset name for the given platform tuple.
pub(crate) fn select_asset_index(
    names: &[&str],
    os: &str,
    arch: &str,
    is_appimage: bool,
) -> Option<usize> {
    let find =
        |pred: &dyn Fn(&str) -> bool| names.iter().position(|n| pred(&n.to_ascii_lowercase()));

    match os {
        "android" => {
            find(&|n| n.ends_with("_arm64.apk")).or_else(|| find(&|n| n.ends_with(".apk")))
        }
        "windows" => {
            if arch == "aarch64" {
                find(&|n| n.ends_with("_arm64-setup.exe"))
                    .or_else(|| find(&|n| n.contains("arm64") && n.ends_with(".msi")))
            } else {
                find(&|n| n.ends_with("_x64-setup.exe"))
                    .or_else(|| find(&|n| n.contains("x64") && n.ends_with(".msi")))
            }
        }
        "macos" => {
            if arch == "aarch64" {
                find(&|n| n.ends_with("_aarch64.dmg"))
            } else {
                find(&|n| n.ends_with("_x64.dmg"))
            }
        }
        "linux" => {
            if is_appimage {
                find(&|n| n.ends_with(".appimage")).or_else(|| find(&|n| n.ends_with(".deb")))
            } else {
                find(&|n| n.ends_with(".deb")).or_else(|| find(&|n| n.ends_with(".appimage")))
            }
        }
        _ => None,
    }
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(120))
        .redirects(5)
        .build()
}

pub async fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    let current = current_version();
    tauri::async_runtime::spawn_blocking(move || {
        let agent = http_agent();
        let response = agent
            .get(REPO_API_LATEST)
            .set("Accept", "application/vnd.github+json")
            .set("User-Agent", &format!("DropShrink/{current}"))
            .call()
            .map_err(|e| format!("update_check_failed: {e}"))?;

        let release: GithubRelease = response
            .into_json()
            .map_err(|e| format!("update_parse_failed: {e}"))?;

        if release.draft || release.prerelease {
            return Ok(None);
        }

        let latest_clean = release
            .tag_name
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_string();
        if !is_newer_version(&latest_clean, &current) {
            return Ok(None);
        }

        let names: Vec<&str> = release.assets.iter().map(|a| a.name.as_str()).collect();
        let is_appimage = std::env::var_os("APPIMAGE").is_some();
        let asset = select_asset_index(
            &names,
            std::env::consts::OS,
            std::env::consts::ARCH,
            is_appimage,
        )
        .and_then(|idx| release.assets.get(idx));

        Ok(Some(UpdateInfo {
            version: latest_clean,
            current_version: current,
            release_notes: release.body.unwrap_or_default(),
            release_url: release.html_url,
            asset_name: asset.map(|a| a.name.clone()),
            asset_url: asset.map(|a| a.browser_download_url.clone()),
            asset_size: asset.and_then(|a| a.size),
        }))
    })
    .await
    .map_err(|e| format!("update_check_failed: {e}"))?
}

pub async fn download_and_install<R: Runtime>(
    app: &AppHandle<R>,
    asset_url: String,
    asset_name: String,
) -> Result<InstallResult, String> {
    validate_download_url(&asset_url)?;
    let safe_name = sanitize_asset_name(&asset_name)?;

    let updates_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("cache_dir_failed: {e}"))?
        .join("updates");
    std::fs::create_dir_all(&updates_dir).map_err(|e| format!("cache_dir_failed: {e}"))?;
    let dest_path = updates_dir.join(&safe_name);
    let temp_path = updates_dir.join(format!("{safe_name}.part"));

    let app_for_dl = app.clone();
    let dl_path = temp_path.clone();
    let final_path = dest_path.clone();
    let current = current_version();

    tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
        let agent = http_agent();
        let response = agent
            .get(&asset_url)
            .set("User-Agent", &format!("DropShrink/{current}"))
            .call()
            .map_err(|e| format!("update_download_failed: {e}"))?;

        let final_url = response.get_url().to_string();
        validate_download_url(&final_url)?;

        let total = response
            .header("Content-Length")
            .and_then(|v| v.parse::<u64>().ok());

        let mut reader = response.into_reader();
        let mut file =
            std::fs::File::create(&dl_path).map_err(|e| format!("update_download_failed: {e}"))?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut downloaded: u64 = 0;
        let mut last_emit = Instant::now();

        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("update_download_failed: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("update_download_failed: {e}"))?;
            downloaded += n as u64;

            if last_emit.elapsed() >= Duration::from_millis(120) {
                last_emit = Instant::now();
                let percent = total
                    .filter(|&t| t > 0)
                    .map(|t| ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 99.9) as f32);
                let _ = app_for_dl.emit(
                    "update-progress",
                    UpdateProgress {
                        downloaded,
                        total,
                        percent,
                    },
                );
            }
        }
        file.flush()
            .map_err(|e| format!("update_download_failed: {e}"))?;
        drop(file);

        if downloaded == 0 {
            let _ = std::fs::remove_file(&dl_path);
            return Err("update_download_failed: empty file".to_string());
        }

        if final_path.exists() {
            let _ = std::fs::remove_file(&final_path);
        }
        std::fs::rename(&dl_path, &final_path)
            .map_err(|e| format!("update_download_failed: {e}"))?;

        let _ = app_for_dl.emit(
            "update-progress",
            UpdateProgress {
                downloaded,
                total: total.or(Some(downloaded)),
                percent: Some(100.0),
            },
        );
        Ok(downloaded)
    })
    .await
    .map_err(|e| format!("update_download_failed: {e}"))??;

    install_downloaded(app, &dest_path)
}

#[cfg(target_os = "android")]
fn install_downloaded<R: Runtime>(
    _app: &AppHandle<R>,
    path: &Path,
) -> Result<InstallResult, String> {
    Ok(InstallResult {
        action: "android_install".to_string(),
        path: path.to_string_lossy().to_string(),
    })
}

#[cfg(target_os = "windows")]
fn install_downloaded<R: Runtime>(
    app: &AppHandle<R>,
    path: &Path,
) -> Result<InstallResult, String> {
    let path_str = path.to_string_lossy().to_string();
    if path_str.to_ascii_lowercase().ends_with(".exe") {
        std::process::Command::new(path)
            .spawn()
            .map_err(|e| format!("update_install_failed: {e}"))?;
        let app_exit = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            app_exit.exit(0);
        });
        return Ok(InstallResult {
            action: "restarting".to_string(),
            path: path_str,
        });
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(path_str.clone(), None::<String>)
        .map_err(|e| format!("update_install_failed: {e}"))?;
    Ok(InstallResult {
        action: "opened".to_string(),
        path: path_str,
    })
}

#[cfg(target_os = "linux")]
fn install_downloaded<R: Runtime>(
    app: &AppHandle<R>,
    path: &Path,
) -> Result<InstallResult, String> {
    use std::os::unix::fs::PermissionsExt;
    let path_str = path.to_string_lossy().to_string();
    if let Some(appimage_env) = std::env::var_os("APPIMAGE") {
        if path_str.to_ascii_lowercase().ends_with(".appimage") {
            let target = PathBuf::from(appimage_env);
            if let Some(parent) = target.parent() {
                let staged = parent.join(format!(
                    ".dropshrink-update-{}.AppImage",
                    std::process::id()
                ));
                std::fs::copy(path, &staged).map_err(|e| format!("update_install_failed: {e}"))?;
                let mut perms = std::fs::metadata(&staged)
                    .map_err(|e| format!("update_install_failed: {e}"))?
                    .permissions();
                perms.set_mode(0o755);
                std::fs::set_permissions(&staged, perms)
                    .map_err(|e| format!("update_install_failed: {e}"))?;
                std::fs::rename(&staged, &target)
                    .map_err(|e| format!("update_install_failed: {e}"))?;
                let _ = std::fs::remove_file(path);
                std::process::Command::new(&target)
                    .spawn()
                    .map_err(|e| format!("update_install_failed: {e}"))?;
                let app_exit = app.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    app_exit.exit(0);
                });
                return Ok(InstallResult {
                    action: "restarting".to_string(),
                    path: target.to_string_lossy().to_string(),
                });
            }
        }
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(path_str.clone(), None::<String>)
        .map_err(|e| format!("update_install_failed: {e}"))?;
    Ok(InstallResult {
        action: "opened".to_string(),
        path: path_str,
    })
}

#[cfg(target_os = "macos")]
fn install_downloaded<R: Runtime>(
    app: &AppHandle<R>,
    path: &Path,
) -> Result<InstallResult, String> {
    use tauri_plugin_opener::OpenerExt;
    let path_str = path.to_string_lossy().to_string();
    app.opener()
        .open_path(path_str.clone(), None::<String>)
        .map_err(|e| format!("update_install_failed: {e}"))?;
    Ok(InstallResult {
        action: "opened".to_string(),
        path: path_str,
    })
}

#[cfg(not(any(
    target_os = "android",
    target_os = "windows",
    target_os = "linux",
    target_os = "macos"
)))]
fn install_downloaded<R: Runtime>(
    _app: &AppHandle<R>,
    _path: &Path,
) -> Result<InstallResult, String> {
    Err("update_install_failed: unsupported platform".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_prefixes_and_ordering() {
        assert!(is_newer_version("v0.7.1", "0.7.0"));
        assert!(is_newer_version("0.10.0", "0.7.9"));
        assert!(is_newer_version("1.0.0", "0.99.99"));
        assert!(!is_newer_version("0.7.0", "0.7.0"));
        assert!(!is_newer_version("0.6.1", "0.7.0"));
        assert!(!is_newer_version("invalid", "0.7.0"));
    }

    #[test]
    fn validate_download_url_restricts_to_https_github() {
        assert!(validate_download_url(
            "https://github.com/SamRonin/dropshrink/releases/download/v0.7.1/DropShrink_0.7.1_x64-setup.exe"
        )
        .is_ok());
        assert!(validate_download_url("https://objects.githubusercontent.com/abc/xyz").is_ok());
        assert!(validate_download_url("http://github.com/SamRonin/dropshrink").is_err());
        assert!(validate_download_url("https://evil.example.com/app.exe").is_err());
    }

    #[test]
    fn sanitize_asset_name_blocks_traversal() {
        assert_eq!(
            sanitize_asset_name("DropShrink_0.7.0_arm64.apk").unwrap(),
            "DropShrink_0.7.0_arm64.apk"
        );
        assert!(sanitize_asset_name("../evil.apk").is_err());
        assert!(sanitize_asset_name("a/b.apk").is_err());
        assert!(sanitize_asset_name("").is_err());
    }

    #[test]
    fn select_asset_index_picks_matching_platform_artifact() {
        let assets = [
            "DropShrink_0.7.1_aarch64.dmg",
            "DropShrink_0.7.1_x64.dmg",
            "DropShrink_0.7.1_arm64-setup.exe",
            "DropShrink_0.7.1_x64-setup.exe",
            "DropShrink_0.7.1_amd64.AppImage",
            "DropShrink_0.7.1_amd64.deb",
            "DropShrink_0.7.1_arm64.apk",
        ];
        assert_eq!(
            select_asset_index(&assets, "macos", "aarch64", false),
            Some(0)
        );
        assert_eq!(
            select_asset_index(&assets, "macos", "x86_64", false),
            Some(1)
        );
        assert_eq!(
            select_asset_index(&assets, "windows", "aarch64", false),
            Some(2)
        );
        assert_eq!(
            select_asset_index(&assets, "windows", "x86_64", false),
            Some(3)
        );
        assert_eq!(
            select_asset_index(&assets, "linux", "x86_64", true),
            Some(4)
        );
        assert_eq!(
            select_asset_index(&assets, "linux", "x86_64", false),
            Some(5)
        );
        assert_eq!(
            select_asset_index(&assets, "android", "aarch64", false),
            Some(6)
        );
    }
}
