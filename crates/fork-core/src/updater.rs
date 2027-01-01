use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::ForkError;
use crate::models::now_iso;

pub const GITHUB_REPO: &str = "neational/fork";
const ALLOWED_RELEASE_URL_PREFIX: &str = "https://github.com/neational/fork/";
const ALLOWED_DOWNLOAD_PREFIXES: &[&str] = &[
    "https://github.com/neational/fork/",
    "https://objects.githubusercontent.com/",
    "https://release-assets.githubusercontent.com/",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_url: Option<String>,
    pub release_notes: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

fn pick_platform_asset_for(
    assets: &[(String, String)],
    os: &str,
    arch: &str,
) -> Option<(String, String)> {
    let match_suffix = |suffix: &str| -> Option<(String, String)> {
        assets
            .iter()
            .find(|(name, _)| name.to_lowercase().ends_with(suffix))
            .cloned()
    };

    match (os, arch) {
        ("windows", "x86_64") => match_suffix("_x64-setup.exe")
            .or_else(|| match_suffix("setup.exe"))
            .or_else(|| match_suffix(".msi")),
        ("macos", "aarch64") => match_suffix("_aarch64.dmg").or_else(|| match_suffix("arm64.dmg")),
        ("macos", "x86_64") => match_suffix("_x64.dmg").or_else(|| match_suffix("x86_64.dmg")),
        ("linux", "x86_64") => match_suffix("_amd64.deb").or_else(|| match_suffix(".deb")),
        _ => None,
    }
}

pub fn check_latest_release(current_version: &str) -> Result<UpdateInfo, ForkError> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build();

    let resp = agent
        .get(&url)
        .set("User-Agent", &format!("Fork/{current_version}"))
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| ForkError::Io(format!("检查更新失败: {e}")))?;

    let release: GithubRelease = resp
        .into_json()
        .map_err(|e| ForkError::Io(format!("解析更新信息失败: {e}")))?;

    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_string();

    let has_update = is_newer_version(current_version, &latest_version);
    let pairs: Vec<(String, String)> = release
        .assets
        .into_iter()
        .map(|a| (a.name, a.browser_download_url))
        .collect();
    let matched = pick_platform_asset_for(&pairs, std::env::consts::OS, std::env::consts::ARCH);

    Ok(UpdateInfo {
        current_version: current_version.trim_start_matches('v').to_string(),
        latest_version,
        has_update,
        release_url: release.html_url,
        asset_name: matched.as_ref().map(|(n, _)| n.clone()),
        asset_url: matched.map(|(_, u)| u),
        release_notes: release.body,
        published_at: release.published_at,
        checked_at: now_iso(),
    })
}

fn open_path_or_url(target: &str) -> Result<(), ForkError> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", target])
            .spawn()
            .map_err(|e| ForkError::Io(format!("启动失败: {e}")))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(target)
            .spawn()
            .map_err(|e| ForkError::Io(format!("启动失败: {e}")))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|e| ForkError::Io(format!("启动失败: {e}")))?;
        Ok(())
    }
}

pub fn open_release_url(url: &str) -> Result<(), ForkError> {
    if !url.starts_with(ALLOWED_RELEASE_URL_PREFIX) {
        return Err(ForkError::Manifest("不允许打开非官方 Release 链接".into()));
    }
    open_path_or_url(url)
}

pub fn download_and_open_installer(url: &str, file_name: &str) -> Result<PathBuf, ForkError> {
    if !ALLOWED_DOWNLOAD_PREFIXES.iter().any(|p| url.starts_with(p)) {
        return Err(ForkError::Manifest("不允许从非官方地址下载更新".into()));
    }
    let safe_name = Path::new(file_name)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .ok_or_else(|| ForkError::Manifest("无效的安装包文件名".into()))?;

    let downloads_dir = directories::UserDirs::new()
        .and_then(|d| d.download_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&downloads_dir)?;
    let target_path = downloads_dir.join(safe_name);

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", "Fork-Updater")
        .call()
        .map_err(|e| ForkError::Io(format!("下载安装包失败: {e}")))?;

    let mut reader = resp.into_reader();
    let mut file = fs::File::create(&target_path)?;
    std::io::copy(&mut reader, &mut file)?;
    file.flush()?;
    drop(file);

    open_path_or_url(&target_path.to_string_lossy())?;
    Ok(target_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_prefix_and_segments() {
        assert!(is_newer_version("0.2.1", "0.2.2"));
        assert!(is_newer_version("0.2.1", "v0.3.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.2.1", "0.2.1"));
        assert!(!is_newer_version("0.3.0", "0.2.9"));
        assert!(!is_newer_version("0.2.1", "invalid"));
    }

    #[test]
    fn picks_expected_installer_per_platform() {
        let assets = vec![
            ("Fork_0.3.0_aarch64.dmg".into(), "https://example/arm.dmg".into()),
            ("Fork_0.3.0_x64.dmg".into(), "https://example/x64.dmg".into()),
            ("Fork_0.3.0_x64-setup.exe".into(), "https://example/win.exe".into()),
            ("Fork_0.3.0_x64_en-US.msi".into(), "https://example/win.msi".into()),
            ("Fork_0.3.0_amd64.deb".into(), "https://example/lin.deb".into()),
        ];
        assert_eq!(
            pick_platform_asset_for(&assets, "windows", "x86_64").unwrap().0,
            "Fork_0.3.0_x64-setup.exe"
        );
        assert_eq!(
            pick_platform_asset_for(&assets, "macos", "aarch64").unwrap().0,
            "Fork_0.3.0_aarch64.dmg"
        );
        assert_eq!(
            pick_platform_asset_for(&assets, "macos", "x86_64").unwrap().0,
            "Fork_0.3.0_x64.dmg"
        );
        assert_eq!(
            pick_platform_asset_for(&assets, "linux", "x86_64").unwrap().0,
            "Fork_0.3.0_amd64.deb"
        );
    }
}
