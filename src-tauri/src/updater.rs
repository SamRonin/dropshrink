//! Hardened cross-platform in-app updater backed strictly by official
//! GitHub Releases of `SamRonin/dropshrink`.
//!
//! Security guarantees:
//! - Only fetches metadata from `https://api.github.com/repos/SamRonin/dropshrink/releases/latest`.
//! - Restricts initial download URLs strictly to
//!   `https://github.com/SamRonin/dropshrink/releases/download/v<ver>/<asset>`.
//! - Validates every redirect hop manually (`redirects(0)`), allowing only
//!   HTTPS, default port 443, no userinfo (`@`), and exact allowlisted GitHub hosts.
//! - Verifies version monotonicity (no downgrades) and exact OS/architecture match.
//! - Verifies integrity via SHA-256 (GitHub Release asset `digest` and/or
//!   `SHA256SUMS.txt` from the exact same release), failing closed if absent
//!   or mismatched, and checks file-header magic bytes before install/open.
//! - Streams into `$APPCACHE/updates/` with a hard 512 MiB cap, atomic rename,
//!   and guaranteed `.part` cleanup on error.

use std::io::{Read, Write};
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use uuid::Uuid;

use crate::state::AppState;

const REPO_OWNER_NAME: &str = "SamRonin/dropshrink";
const REPO_API_LATEST: &str = "https://api.github.com/repos/SamRonin/dropshrink/releases/latest";
const OFFICIAL_RELEASE_PAGE_PREFIX: &str = "https://github.com/SamRonin/dropshrink/releases/";
const OFFICIAL_DOWNLOAD_PREFIX: &str = "https://github.com/SamRonin/dropshrink/releases/download/";
const CHECKSUMS_ASSET_NAME: &str = "SHA256SUMS.txt";

const ALLOWED_REDIRECT_HOSTS: &[&str] = &[
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

const MAX_REDIRECTS: usize = 5;
const MAX_UPDATE_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB hard ceiling
const MAX_CHECKSUMS_BYTES: u64 = 256 * 1024; // 256 KiB cap for SHA256SUMS.txt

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
    pub asset_sha256: Option<String>,
}

/// Verified update snapshot stored server-side by `check_for_update`.
/// `download_and_install` verifies incoming arguments against this snapshot so
/// the frontend cannot substitute an arbitrary URL, version, or asset.
#[derive(Debug, Clone)]
pub struct VerifiedUpdate {
    pub version: String,
    pub asset_name: String,
    pub asset_url: String,
    pub expected_size: Option<u64>,
    pub expected_sha256: String,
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
    #[serde(default)]
    digest: Option<String>,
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

/// Parse a strict semver string (`"v0.8.0"` or `"0.8.0"`) into `(major, minor, patch)`.
pub(crate) fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let major = parts[0].parse().ok()?;
    let minor = parts[1].parse().ok()?;
    let patch = parts[2].parse().ok()?;
    Some((major, minor, patch))
}

pub(crate) fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Split an `https://` URL into `(authority, path_and_query)` and reject
/// malformed authorities, userinfo (`@`), backslashes, and non-443 ports.
fn split_https_authority(raw: &str) -> Result<(String, String), String> {
    if raw.contains('\\') || raw.chars().any(|c| c.is_control()) {
        return Err("update_invalid_url: forbidden characters".to_string());
    }
    let rest = raw
        .strip_prefix("https://")
        .ok_or_else(|| "update_invalid_url: must use https".to_string())?;
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("update_invalid_url: invalid authority".to_string());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if let Some(p) = port {
        if p != "443" {
            return Err(format!("update_invalid_url: disallowed port {p}"));
        }
    }
    let host_lc = host.to_ascii_lowercase();
    let path = tail.split(['?', '#']).next().unwrap_or("/").to_string();
    Ok((host_lc, path))
}

/// Verify a release page URL points strictly to `SamRonin/dropshrink` releases.
pub(crate) fn validate_release_page_url(raw: &str) -> Result<(), String> {
    let (host, path) = split_https_authority(raw)?;
    if host != "github.com" || !raw.starts_with(OFFICIAL_RELEASE_PAGE_PREFIX) || path.contains("..")
    {
        return Err("update_invalid_url: disallowed release page".to_string());
    }
    Ok(())
}

/// Verify an initial asset download URL points strictly to the official
/// `SamRonin/dropshrink` release download path for the given tag & asset.
pub(crate) fn validate_official_asset_url(
    raw: &str,
    version: &str,
    asset_name: &str,
) -> Result<(), String> {
    let (host, path) = split_https_authority(raw)?;
    if host != "github.com" || path.contains("..") {
        return Err(format!("update_invalid_url: disallowed host/path {host}"));
    }
    let expected = format!(
        "{OFFICIAL_DOWNLOAD_PREFIX}v{}/{asset_name}",
        version.trim().trim_start_matches(['v', 'V'])
    );
    let url_no_query = raw.split(['?', '#']).next().unwrap_or(raw);
    if url_no_query != expected {
        return Err(format!(
            "update_invalid_url: asset URL does not match official {REPO_OWNER_NAME} release"
        ));
    }
    Ok(())
}

/// Verify a redirect target URL during download (allows only GitHub's official
/// asset CDN hosts or the exact official repo download prefix).
pub(crate) fn validate_redirect_url(raw: &str) -> Result<(), String> {
    let (host, path) = split_https_authority(raw)?;
    if ALLOWED_REDIRECT_HOSTS.contains(&host.as_str()) {
        return Ok(());
    }
    if host == "github.com"
        && path.starts_with("/SamRonin/dropshrink/releases/download/")
        && !path.contains("..")
    {
        return Ok(());
    }
    Err(format!(
        "update_invalid_url: disallowed redirect host {host}"
    ))
}

/// Ensure an asset filename cannot traverse directories or inject control chars.
pub(crate) fn sanitize_asset_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_control())
        || trimmed.len() > 128
    {
        return Err(format!("update_invalid_asset_name: {name}"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err(format!("update_invalid_asset_name: {name}"));
    }
    Ok(trimmed.to_string())
}

/// Normalize a GitHub API digest string (`"sha256:<64 hex>"`) into lowercase hex.
pub(crate) fn parse_sha256_digest(raw: &str) -> Option<String> {
    let hex = raw
        .trim()
        .strip_prefix("sha256:")
        .or_else(|| raw.trim().strip_prefix("SHA256:"))?;
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

/// Parse a `SHA256SUMS.txt` file and return the lowercase 64-hex digest for `target`.
pub(crate) fn lookup_sha256sum(contents: &str, target: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let file = parts
            .next()?
            .trim_start_matches('*')
            .trim_start_matches("./");
        if file == target && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Extract a concise, updater-friendly Markdown summary from a GitHub release
/// body. Prefers hidden `<!-- updater-summary:<lang>\n...\n-->` comments (so
/// GitHub release pages stay clean), then legacy
/// `<!-- updater-summary:<lang> -->...<!-- /updater-summary:<lang> -->` blocks,
/// and otherwise extracts the matching language changelog section while
/// skipping the top direct-download table, badges, HTML tags, and redundant
/// "use the in-app updater" tips.
pub(crate) fn extract_updater_summary(body: &str, lang: &str) -> String {
    fn extract_between(text: &str, start_tag: &str, end_tag: &str) -> Option<String> {
        let start = text.find(start_tag)? + start_tag.len();
        let rest = &text[start..];
        let end = rest.find(end_tag)?;
        let inner = rest[..end].trim();
        if inner.is_empty() {
            None
        } else {
            Some(inner.to_string())
        }
    }

    fn is_divider(trimmed: &str) -> bool {
        trimmed.contains("ــــــــــــ")
            || (trimmed.len() >= 3
                && (trimmed.chars().all(|c| c == '-')
                    || trimmed.chars().all(|c| c == '*')
                    || trimmed.chars().all(|c| c == '_')))
    }

    fn is_download_heading(trimmed: &str) -> bool {
        if !trimmed.starts_with('#') {
            return false;
        }
        let lower = trimmed.to_ascii_lowercase();
        lower.contains("direct download") || trimmed.contains("دانلود مستقیم")
    }

    fn is_table_or_html_line(trimmed: &str) -> bool {
        (trimmed.starts_with('|') && trimmed.ends_with('|'))
            || trimmed.starts_with("<sub")
            || trimmed.starts_with("</sub")
            || trimmed.starts_with("<img")
            || trimmed.starts_with("[![")
    }

    fn is_section_lang_header(trimmed: &str, target_fa: bool) -> bool {
        let lower = trimmed.to_ascii_lowercase();
        if target_fa {
            trimmed.contains("Fa | فارسی")
                || lower.starts_with("**fa")
                || trimmed.contains("فارسی**")
        } else {
            trimmed.contains("En | انگلیسی")
                || lower.starts_with("**en")
                || lower.contains("english**")
        }
    }

    fn clean_section(lines: &[&str]) -> String {
        let mut out = String::new();
        let mut out_chars = 0usize;
        let mut out_bullets = 0usize;
        let mut in_tip_alert = false;

        for raw in lines {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                in_tip_alert = false;
                continue;
            }
            if trimmed.starts_with("<!--") && trimmed.ends_with("-->") {
                continue;
            }
            if is_table_or_html_line(trimmed) {
                continue;
            }
            if trimmed.starts_with('>') {
                let inner = trimmed.trim_start_matches('>').trim();
                if inner.eq_ignore_ascii_case("[!TIP]") {
                    in_tip_alert = true;
                    continue;
                }
                if in_tip_alert {
                    continue;
                }
                if inner.is_empty() {
                    continue;
                }
                // Unwrap blockquote bullets so MarkdownView renders real <ul><li>.
                let line = if inner.starts_with("- ") || inner.starts_with("* ") {
                    if out_bullets >= 6 {
                        break;
                    }
                    out_bullets += 1;
                    inner
                } else {
                    inner
                };
                let add_len = line.chars().count();
                if out_chars + add_len > 900 && !out.is_empty() {
                    break;
                }
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(line);
                out_chars += add_len + 1;
                continue;
            }
            in_tip_alert = false;
            if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
                if out_bullets >= 6 {
                    break;
                }
                out_bullets += 1;
            }
            let add_len = trimmed.chars().count();
            if out_chars + add_len > 900 && !out.is_empty() {
                break;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(trimmed);
            out_chars += add_len + 1;
        }
        out.trim().to_string()
    }

    let normalized = body.replace("\r\n", "\n");
    let normalized_lang = crate::android_sync::normalize_lang(lang);

    // 1. Hidden single-comment markers (invisible on GitHub release pages).
    for candidate in [normalized_lang, "en"] {
        let start_tag = format!("<!-- updater-summary:{candidate}\n");
        if let Some(found) = extract_between(&normalized, &start_tag, "-->") {
            return found;
        }
    }
    // 2. Legacy explicit open/close markers.
    for candidate in [normalized_lang, "en"] {
        let start_tag = format!("<!-- updater-summary:{candidate} -->");
        let end_tag = format!("<!-- /updater-summary:{candidate} -->");
        if let Some(found) = extract_between(&normalized, &start_tag, &end_tag) {
            return found;
        }
    }
    if let Some(found) = extract_between(
        &normalized,
        "<!-- updater-summary -->",
        "<!-- /updater-summary -->",
    ) {
        return found;
    }

    // 3. Fallback: strip the top direct-download table & split by language dividers.
    let mut sections: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let mut skipping_download = false;

    for raw in normalized.lines() {
        let trimmed = raw.trim();
        if is_divider(trimmed) {
            if skipping_download {
                skipping_download = false;
                current.clear();
                continue;
            }
            if current.iter().any(|l| !l.trim().is_empty()) {
                sections.push(std::mem::take(&mut current));
            }
            continue;
        }
        if is_download_heading(trimmed) {
            skipping_download = true;
            current.clear();
            continue;
        }
        if skipping_download {
            if trimmed.is_empty() || is_table_or_html_line(trimmed) {
                continue;
            }
            if is_section_lang_header(trimmed, true) || is_section_lang_header(trimmed, false) {
                skipping_download = false;
            } else {
                continue;
            }
        }
        if is_table_or_html_line(trimmed) {
            continue;
        }
        current.push(raw);
    }
    if current.iter().any(|l| !l.trim().is_empty()) {
        sections.push(current);
    }

    let want_fa = normalized_lang == "fa";
    let picked = sections
        .iter()
        .find(|sec| {
            sec.iter()
                .take(4)
                .any(|l| is_section_lang_header(l.trim(), want_fa))
        })
        .or_else(|| {
            if want_fa {
                None
            } else {
                sections.iter().find(|sec| {
                    sec.iter()
                        .take(4)
                        .any(|l| is_section_lang_header(l.trim(), false))
                })
            }
        })
        .or_else(|| sections.first());

    picked.map(|sec| clean_section(sec)).unwrap_or_default()
}

/// Verify magic bytes match the downloaded installer/package extension.
pub(crate) fn verify_magic_bytes(asset_name: &str, header: &[u8]) -> Result<(), String> {
    let lower = asset_name.to_ascii_lowercase();
    let ok = if lower.ends_with(".apk") {
        header.len() >= 4 && header.starts_with(b"PK\x03\x04")
    } else if lower.ends_with(".exe") {
        header.len() >= 2 && header.starts_with(b"MZ")
    } else if lower.ends_with(".msi") {
        header.len() >= 8 && header.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1])
    } else if lower.ends_with(".appimage") {
        header.len() >= 4 && header.starts_with(b"\x7fELF")
    } else if lower.ends_with(".deb") {
        header.len() >= 8 && header.starts_with(b"!<arch>\n")
    } else if lower.ends_with(".rpm") {
        header.len() >= 4 && header.starts_with(&[0xED, 0xAB, 0xEE, 0xDB])
    } else if lower.ends_with(".dmg") {
        header.len() >= 4
    } else {
        false
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "update_integrity_failed: unexpected file signature for {asset_name}"
        ))
    }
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
        "android" => match arch {
            "aarch64" => find(&|n| n.ends_with("_arm64.apk"))
                .or_else(|| find(&|n| n.ends_with("_arm64-v8a.apk"))),
            "arm" => find(&|n| n.ends_with("_armeabi-v7a.apk")),
            "x86_64" => find(&|n| n.ends_with("_x86_64.apk")),
            "x86" => find(&|n| n.ends_with("_x86.apk")),
            _ => None,
        },
        "windows" => {
            if arch == "aarch64" {
                find(&|n| n.ends_with("_arm64-setup.exe"))
                    .or_else(|| find(&|n| n.ends_with("_arm64_en-us.msi")))
            } else if arch == "x86_64" {
                find(&|n| n.ends_with("_x64-setup.exe"))
                    .or_else(|| find(&|n| n.ends_with("_x64_en-us.msi")))
            } else {
                None
            }
        }
        "macos" => {
            if arch == "aarch64" {
                find(&|n| n.ends_with("_aarch64.dmg"))
            } else if arch == "x86_64" {
                find(&|n| n.ends_with("_x64.dmg"))
            } else {
                None
            }
        }
        "linux" => {
            if arch == "x86_64" {
                if is_appimage {
                    find(&|n| n.ends_with("_amd64.appimage"))
                        .or_else(|| find(&|n| n.ends_with("_amd64.deb")))
                        .or_else(|| find(&|n| n.ends_with(".x86_64.rpm")))
                } else {
                    find(&|n| n.ends_with("_amd64.deb"))
                        .or_else(|| find(&|n| n.ends_with("_amd64.appimage")))
                        .or_else(|| find(&|n| n.ends_with(".x86_64.rpm")))
                }
            } else if arch == "aarch64" {
                if is_appimage {
                    find(&|n| n.ends_with("_aarch64.appimage"))
                        .or_else(|| find(&|n| n.ends_with("_arm64.deb")))
                        .or_else(|| find(&|n| n.ends_with(".aarch64.rpm")))
                } else {
                    find(&|n| n.ends_with("_arm64.deb"))
                        .or_else(|| find(&|n| n.ends_with("_aarch64.appimage")))
                        .or_else(|| find(&|n| n.ends_with(".aarch64.rpm")))
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Ensure the asset name contains the matching release version (when versioned)
/// and matches this device's exact OS/arch selection rules.
pub(crate) fn verify_asset_matches_platform(
    asset_name: &str,
    version: &str,
    os: &str,
    arch: &str,
    is_appimage: bool,
) -> Result<(), String> {
    let safe = sanitize_asset_name(asset_name)?;
    if select_asset_index(&[safe.as_str()], os, arch, is_appimage).is_none() {
        return Err(format!(
            "update_arch_mismatch: asset {safe} does not match {os}/{arch}"
        ));
    }
    let prefix = format!("DropShrink_{version}_");
    if !safe.starts_with(&prefix) {
        return Err(format!(
            "update_version_mismatch: asset {safe} does not match version {version}"
        ));
    }
    Ok(())
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .redirects(0)
        .build()
}

/// Fetch a URL while manually validating every redirect hop.
fn get_validated(
    agent: &ureq::Agent,
    initial_url: &str,
    user_agent: &str,
    validate_initial: impl FnOnce(&str) -> Result<(), String>,
) -> Result<ureq::Response, String> {
    validate_initial(initial_url)?;
    let mut current_url = initial_url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let resp = agent
            .get(&current_url)
            .set("User-Agent", user_agent)
            .call()
            .map_err(|e| format!("update_download_failed: {e}"))?;
        let status = resp.status();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = resp
                .header("Location")
                .ok_or_else(|| "update_invalid_url: redirect missing Location".to_string())?
                .to_string();
            validate_redirect_url(&location)?;
            current_url = location;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("update_download_failed: HTTP {status}"));
        }
        return Ok(resp);
    }
    Err("update_download_failed: too many redirects".to_string())
}

fn fetch_checksums_txt(
    agent: &ureq::Agent,
    release: &GithubRelease,
    version: &str,
    user_agent: &str,
) -> Option<String> {
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == CHECKSUMS_ASSET_NAME)?;
    if validate_official_asset_url(&asset.browser_download_url, version, CHECKSUMS_ASSET_NAME)
        .is_err()
    {
        return None;
    }
    let resp = get_validated(agent, &asset.browser_download_url, user_agent, |_| Ok(())).ok()?;
    let mut buf = Vec::new();
    let mut limited = resp.into_reader().take(MAX_CHECKSUMS_BYTES + 1);
    limited.read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > MAX_CHECKSUMS_BYTES {
        return None;
    }
    String::from_utf8(buf).ok()
}

pub async fn check_for_update(state: &AppState) -> Result<Option<UpdateInfo>, String> {
    let current = current_version();
    let ui_lang = state.ui_lang.lock().unwrap().clone();
    let (info, verified) = tauri::async_runtime::spawn_blocking(
        move || -> Result<(Option<UpdateInfo>, Option<VerifiedUpdate>), String> {
            let agent = http_agent();
            let ua = format!("DropShrink/{current}");
            let response = agent
                .get(REPO_API_LATEST)
                .set("Accept", "application/vnd.github+json")
                .set("User-Agent", &ua)
                .call()
                .map_err(|e| format!("update_check_failed: {e}"))?;

            let release: GithubRelease = response
                .into_json()
                .map_err(|e| format!("update_parse_failed: {e}"))?;

            if release.draft || release.prerelease {
                return Ok((None, None));
            }
            validate_release_page_url(&release.html_url)?;

            let latest_clean = release
                .tag_name
                .trim()
                .trim_start_matches(['v', 'V'])
                .to_string();
            if !is_newer_version(&latest_clean, &current) {
                return Ok((None, None));
            }

            let names: Vec<&str> = release.assets.iter().map(|a| a.name.as_str()).collect();
            let is_appimage = std::env::var_os("APPIMAGE").is_some();
            let selected = select_asset_index(
                &names,
                std::env::consts::OS,
                std::env::consts::ARCH,
                is_appimage,
            )
            .and_then(|idx| release.assets.get(idx));

            let (asset_name, asset_url, asset_size, asset_sha256, verified) =
                if let Some(asset) = selected {
                    let safe_name = sanitize_asset_name(&asset.name)?;
                    verify_asset_matches_platform(
                        &safe_name,
                        &latest_clean,
                        std::env::consts::OS,
                        std::env::consts::ARCH,
                        is_appimage,
                    )?;
                    validate_official_asset_url(
                        &asset.browser_download_url,
                        &latest_clean,
                        &safe_name,
                    )?;
                    let api_sha = asset.digest.as_deref().and_then(parse_sha256_digest);
                    let sums_sha = fetch_checksums_txt(&agent, &release, &latest_clean, &ua)
                        .and_then(|txt| lookup_sha256sum(&txt, &safe_name));
                    let resolved_sha = match (api_sha, sums_sha) {
                        (Some(a), Some(b)) if a != b => {
                            return Err("update_integrity_failed: checksum mismatch".to_string());
                        }
                        (Some(a), _) => Some(a),
                        (None, Some(b)) => Some(b),
                        (None, None) => None,
                    };
                    let verified = resolved_sha.clone().map(|sha| VerifiedUpdate {
                        version: latest_clean.clone(),
                        asset_name: safe_name.clone(),
                        asset_url: asset.browser_download_url.clone(),
                        expected_size: asset.size,
                        expected_sha256: sha,
                    });
                    (
                        Some(safe_name),
                        Some(asset.browser_download_url.clone()),
                        asset.size,
                        resolved_sha,
                        verified,
                    )
                } else {
                    (None, None, None, None, None)
                };

            let release_notes =
                extract_updater_summary(release.body.as_deref().unwrap_or_default(), &ui_lang);
            Ok((
                Some(UpdateInfo {
                    version: latest_clean,
                    current_version: current,
                    release_notes,
                    release_url: release.html_url,
                    asset_name,
                    asset_url,
                    asset_size,
                    asset_sha256,
                }),
                verified,
            ))
        },
    )
    .await
    .map_err(|e| format!("update_check_failed: {e}"))??;

    *state.verified_update.lock().unwrap() = verified;
    Ok(info)
}

pub async fn download_and_install<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    asset_url: String,
    asset_name: String,
) -> Result<InstallResult, String> {
    let verified = state
        .verified_update
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "update_integrity_missing: check for updates first".to_string())?;

    let safe_name = sanitize_asset_name(&asset_name)?;
    if safe_name != verified.asset_name || asset_url != verified.asset_url {
        return Err("update_invalid_url: requested asset does not match verified release".into());
    }
    let current = current_version();
    if !is_newer_version(&verified.version, &current) {
        return Err("update_version_mismatch: target is not newer than current version".into());
    }
    let is_appimage = std::env::var_os("APPIMAGE").is_some();
    verify_asset_matches_platform(
        &safe_name,
        &verified.version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        is_appimage,
    )?;
    validate_official_asset_url(&verified.asset_url, &verified.version, &safe_name)?;

    if let Some(expected) = verified.expected_size {
        if expected == 0 || expected > MAX_UPDATE_BYTES {
            return Err("update_download_failed: invalid asset size".into());
        }
    }

    let updates_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("cache_dir_failed: {e}"))?
        .join("updates");
    std::fs::create_dir_all(&updates_dir).map_err(|e| format!("cache_dir_failed: {e}"))?;
    let dest_path = updates_dir.join(&safe_name);
    let temp_path = updates_dir.join(format!("{safe_name}.part-{}", Uuid::new_v4().simple()));

    let app_for_dl = app.clone();
    let dl_path = temp_path.clone();
    let final_path = dest_path.clone();
    let expected_sha = verified.expected_sha256.clone();
    let expected_size = verified.expected_size;
    let dl_asset_name = safe_name.clone();

    tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
        let agent = http_agent();
        let ua = format!("DropShrink/{current}");
        let response = get_validated(&agent, &asset_url, &ua, |u| {
            validate_official_asset_url(u, &verified.version, &dl_asset_name)
        })?;

        let total = expected_size.or_else(|| {
            response
                .header("Content-Length")
                .and_then(|v| v.parse::<u64>().ok())
        });
        if let Some(t) = total {
            if t > MAX_UPDATE_BYTES {
                return Err("update_download_failed: file exceeds safety limit".to_string());
            }
        }

        let mut reader = response.into_reader();
        let mut file =
            std::fs::File::create(&dl_path).map_err(|e| format!("update_download_failed: {e}"))?;
        let mut hasher = Sha256::new();
        let mut header = Vec::with_capacity(16);
        let mut buf = vec![0u8; 64 * 1024];
        let mut downloaded: u64 = 0;
        let mut last_emit = Instant::now();

        let download_res: Result<(), String> = (|| {
            loop {
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| format!("update_download_failed: {e}"))?;
                if n == 0 {
                    break;
                }
                downloaded += n as u64;
                if downloaded > MAX_UPDATE_BYTES {
                    return Err("update_download_failed: file exceeds safety limit".to_string());
                }
                if header.len() < 16 {
                    let take = (16 - header.len()).min(n);
                    header.extend_from_slice(&buf[..take]);
                }
                hasher.update(&buf[..n]);
                file.write_all(&buf[..n])
                    .map_err(|e| format!("update_download_failed: {e}"))?;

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
            file.sync_all()
                .map_err(|e| format!("update_download_failed: {e}"))?;
            drop(file);

            if downloaded == 0 {
                return Err("update_download_failed: empty file".to_string());
            }
            if let Some(exp) = expected_size {
                if downloaded != exp {
                    return Err(format!(
                        "update_integrity_failed: size mismatch ({downloaded} != {exp})"
                    ));
                }
            }
            verify_magic_bytes(&dl_asset_name, &header)?;

            let digest_bytes = hasher.finalize();
            let actual_sha: String = digest_bytes.iter().map(|b| format!("{b:02x}")).collect();
            if actual_sha != expected_sha {
                return Err("update_integrity_failed: SHA-256 checksum mismatch".to_string());
            }
            Ok(())
        })();

        if let Err(err) = download_res {
            let _ = std::fs::remove_file(&dl_path);
            return Err(err);
        }

        if final_path.exists() {
            let _ = std::fs::remove_file(&final_path);
        }
        std::fs::rename(&dl_path, &final_path).map_err(|e| {
            let _ = std::fs::remove_file(&dl_path);
            format!("update_download_failed: {e}")
        })?;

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
            if target.is_file() {
                if let Some(parent) = target.parent() {
                    let staged = parent.join(format!(
                        ".dropshrink-update-{}.AppImage",
                        Uuid::new_v4().simple()
                    ));
                    std::fs::copy(path, &staged)
                        .map_err(|e| format!("update_install_failed: {e}"))?;
                    let mut perms = std::fs::metadata(&staged)
                        .map_err(|e| format!("update_install_failed: {e}"))?
                        .permissions();
                    perms.set_mode(0o755);
                    std::fs::set_permissions(&staged, perms)
                        .map_err(|e| format!("update_install_failed: {e}"))?;
                    if let Err(err) = std::fs::rename(&staged, &target) {
                        let _ = std::fs::remove_file(&staged);
                        return Err(format!("update_install_failed: {err}"));
                    }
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
    fn semver_comparison_handles_prefixes_and_strict_triplets() {
        assert!(is_newer_version("v0.8.0", "0.7.0"));
        assert!(is_newer_version("0.10.0", "0.7.9"));
        assert!(is_newer_version("1.0.0", "0.99.99"));
        assert!(!is_newer_version("0.8.0", "0.8.0"));
        assert!(!is_newer_version("0.7.1", "0.8.0"));
        assert!(!is_newer_version("0.8", "0.7.0"));
        assert!(!is_newer_version("invalid", "0.7.0"));
    }

    #[test]
    fn official_url_and_redirect_validation_blocks_other_repos_ports_and_userinfo() {
        assert!(validate_official_asset_url(
            "https://github.com/SamRonin/dropshrink/releases/download/v0.8.0/DropShrink_0.8.0_x64-setup.exe",
            "0.8.0",
            "DropShrink_0.8.0_x64-setup.exe"
        )
        .is_ok());
        // Different repo on github.com MUST be rejected.
        assert!(validate_official_asset_url(
            "https://github.com/attacker/dropshrink/releases/download/v0.8.0/DropShrink_0.8.0_x64-setup.exe",
            "0.8.0",
            "DropShrink_0.8.0_x64-setup.exe"
        )
        .is_err());
        // Userinfo / custom port / HTTP / traversal MUST be rejected.
        assert!(validate_official_asset_url(
            "https://github.com@evil.example/SamRonin/dropshrink/releases/download/v0.8.0/DropShrink_0.8.0_x64-setup.exe",
            "0.8.0",
            "DropShrink_0.8.0_x64-setup.exe"
        )
        .is_err());
        assert!(validate_official_asset_url(
            "https://github.com:8443/SamRonin/dropshrink/releases/download/v0.8.0/DropShrink_0.8.0_x64-setup.exe",
            "0.8.0",
            "DropShrink_0.8.0_x64-setup.exe"
        )
        .is_err());
        assert!(validate_official_asset_url(
            "http://github.com/SamRonin/dropshrink/releases/download/v0.8.0/DropShrink_0.8.0_x64-setup.exe",
            "0.8.0",
            "DropShrink_0.8.0_x64-setup.exe"
        )
        .is_err());

        assert!(
            validate_redirect_url("https://objects.githubusercontent.com/bucket/item?sig=1")
                .is_ok()
        );
        assert!(validate_redirect_url("https://release-assets.githubusercontent.com/a/b").is_ok());
        assert!(validate_redirect_url("https://evil.example.com/app.exe").is_err());
        assert!(
            validate_redirect_url("https://github.com/other/repo/releases/download/v1/a.exe")
                .is_err()
        );
        assert!(validate_release_page_url(
            "https://github.com/SamRonin/dropshrink/releases/tag/v0.8.0"
        )
        .is_ok());
        assert!(
            validate_release_page_url("https://github.com/evil/repo/releases/tag/v0.8.0").is_err()
        );
    }

    #[test]
    fn checksum_and_digest_parsing_work() {
        let hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(
            parse_sha256_digest(&format!("sha256:{hex}")),
            Some(hex.to_string())
        );
        assert!(parse_sha256_digest("md5:abc").is_none());
        assert!(parse_sha256_digest("sha256:short").is_none());

        let sums = format!(
            "# comment\n{hex}  DropShrink_0.8.0_arm64.apk\n{hex} *./DropShrink_0.8.0_x64-setup.exe\n"
        );
        assert_eq!(
            lookup_sha256sum(&sums, "DropShrink_0.8.0_arm64.apk"),
            Some(hex.to_string())
        );
        assert_eq!(
            lookup_sha256sum(&sums, "DropShrink_0.8.0_x64-setup.exe"),
            Some(hex.to_string())
        );
        assert!(lookup_sha256sum(&sums, "other.apk").is_none());
    }

    #[test]
    fn verify_magic_bytes_and_platform_match_reject_mismatch() {
        assert!(verify_magic_bytes("DropShrink_0.8.0_arm64.apk", b"PK\x03\x04\x14\x00").is_ok());
        assert!(verify_magic_bytes("DropShrink_0.8.0_arm64.apk", b"<html>bad</html>").is_err());
        assert!(verify_magic_bytes("DropShrink_0.8.0_x64-setup.exe", b"MZ\x90\x00").is_ok());
        assert!(verify_magic_bytes("DropShrink_0.8.0_amd64.AppImage", b"\x7fELF\x02").is_ok());
        assert!(verify_magic_bytes("DropShrink_0.8.0_amd64.deb", b"!<arch>\n").is_ok());

        assert!(verify_asset_matches_platform(
            "DropShrink_0.8.0_arm64.apk",
            "0.8.0",
            "android",
            "aarch64",
            false
        )
        .is_ok());
        assert!(verify_asset_matches_platform(
            "DropShrink_0.8.0_x64-setup.exe",
            "0.8.0",
            "windows",
            "aarch64",
            false
        )
        .is_err());
        assert!(verify_asset_matches_platform(
            "DropShrink_0.7.0_arm64.apk",
            "0.8.0",
            "android",
            "aarch64",
            false
        )
        .is_err());
    }

    #[test]
    fn sanitize_asset_name_blocks_traversal_and_symbols() {
        assert_eq!(
            sanitize_asset_name("DropShrink_0.8.0_arm64.apk").unwrap(),
            "DropShrink_0.8.0_arm64.apk"
        );
        assert!(sanitize_asset_name("../evil.apk").is_err());
        assert!(sanitize_asset_name("a/b.apk").is_err());
        assert!(sanitize_asset_name("a;b.apk").is_err());
        assert!(sanitize_asset_name("").is_err());
    }

    #[test]
    fn select_asset_index_picks_matching_platform_artifact() {
        let assets = [
            "DropShrink_0.8.0_aarch64.dmg",
            "DropShrink_0.8.0_x64.dmg",
            "DropShrink_0.8.0_arm64-setup.exe",
            "DropShrink_0.8.0_x64-setup.exe",
            "DropShrink_0.8.0_amd64.AppImage",
            "DropShrink_0.8.0_amd64.deb",
            "DropShrink_0.8.0_arm64.apk",
            "DropShrink_0.8.0_armeabi-v7a.apk",
            "DropShrink_0.8.0_x86_64.apk",
            "DropShrink_0.8.0_x86.apk",
            "DropShrink_0.8.0_aarch64.AppImage",
            "DropShrink_0.8.0_arm64.deb",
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
        assert_eq!(
            select_asset_index(&assets, "android", "arm", false),
            Some(7)
        );
        assert_eq!(
            select_asset_index(&assets, "android", "x86_64", false),
            Some(8)
        );
        assert_eq!(
            select_asset_index(&assets, "android", "x86", false),
            Some(9)
        );
        assert_eq!(
            select_asset_index(&assets, "linux", "aarch64", true),
            Some(10)
        );
        assert_eq!(
            select_asset_index(&assets, "linux", "aarch64", false),
            Some(11)
        );
    }

    #[test]
    fn extract_updater_summary_prefers_lang_marker_and_trims_fallback() {
        let body = "\
<!-- updater-summary:fa -->
- **سریع‌تر** و سبک‌تر
<!-- /updater-summary:fa -->
<!-- updater-summary:en -->
- **Faster** and smaller
<!-- /updater-summary:en -->
Full long release notes here...";
        assert_eq!(extract_updater_summary(body, "fa"), "- **سریع‌تر** و سبک‌تر");
        assert_eq!(
            extract_updater_summary(body, "en"),
            "- **Faster** and smaller"
        );
        assert_eq!(
            extract_updater_summary(body, "de"),
            "- **Faster** and smaller"
        );

        let hidden = "\
<!-- updater-summary:fa
- **خلاصه مخفی**
-->
<!-- updater-summary:en
- **Hidden summary**
-->
## 📥 دانلود مستقیم / Direct Download
| OS | x64 |
| --- | --- |
| Windows | [EXE](https://example.com) |
";
        assert_eq!(extract_updater_summary(hidden, "fa"), "- **خلاصه مخفی**");
        assert_eq!(
            extract_updater_summary(hidden, "en"),
            "- **Hidden summary**"
        );

        let table_notes = "\
## 📥 دانلود مستقیم / Direct Download

| سیستم‌عامل / OS | `x64` |
| :---: | :---: |
| **Windows** | [![EXE](https://img.shields.io/badge/EXE-blue)](https://github.com/SamRonin/dropshrink/releases/download/v0.9.0/a.exe) |

<sub>SHA256SUMS.txt</sub>

ــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــ

**Fa | فارسی**
نسخه ۰.۹.۰

> [!TIP]
> آپدیت درون‌برنامه‌ای

> تغییرات اصلی:
>
> - **تغییر اول** فارسی
> - **تغییر دوم** فارسی

ــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــــ

**En | انگلیسی**
Version 0.9.0

> [!TIP]
> In-app updating

> What's new:
>
> - **First change** English
> - **Second change** English
";
        let fa_clean = extract_updater_summary(table_notes, "fa");
        assert!(fa_clean.contains("- **تغییر اول** فارسی"));
        assert!(!fa_clean.contains("Direct Download"));
        assert!(!fa_clean.contains("img.shields.io"));
        assert!(!fa_clean.contains("[!TIP]"));
        assert!(!fa_clean.contains("First change"));

        let en_clean = extract_updater_summary(table_notes, "en");
        assert!(en_clean.contains("- **First change** English"));
        assert!(!en_clean.contains("Direct Download"));
        assert!(!en_clean.contains("تغییر اول"));

        let unmarked = "Intro\n- One\n- Two\n- Three\n- Four\n- Five\n- Six\n- Seven\n---\nSecond";
        let trimmed = extract_updater_summary(unmarked, "en");
        assert!(trimmed.contains("- Six"));
        assert!(!trimmed.contains("- Seven"));
        assert!(!trimmed.contains("Second"));
    }

    #[test]
    fn verify_magic_bytes_accepts_rpm_header() {
        assert!(verify_magic_bytes(
            "DropShrink-0.9.0-1.x86_64.rpm",
            &[0xED, 0xAB, 0xEE, 0xDB, 0, 0]
        )
        .is_ok());
        assert!(verify_magic_bytes("DropShrink-0.9.0-1.x86_64.rpm", b"nope").is_err());
    }
}
