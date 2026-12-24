use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tokio::io::AsyncWriteExt;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_RELEASES_API: &str = "https://api.github.com/repos/anmoldev06/TypeX/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/anmoldev06/TypeX/releases/latest";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
    pub sha256_url: Option<String>,
    pub release_notes: String,
    pub html_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub fn parse_semver(version: &str) -> Option<(u64, u64, u64)> {
    let trimmed = version
        .trim()
        .trim_start_matches(['v', 'V']);
    let core = trimmed
        .split(['-', '+'])
        .next()
        .unwrap_or(trimmed);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

pub fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.trim().to_ascii_lowercase();
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next().unwrap_or("").trim_start_matches('*');
        if hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
            && name.to_ascii_lowercase() == target
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn user_agent() -> String {
    format!("TypeX-Client/{CURRENT_VERSION}")
}

pub async fn check_latest_release(client: &Client) -> Result<Option<UpdateInfo>, String> {
    let resp = client
        .get(REPO_RELEASES_API)
        .header("User-Agent", user_agent())
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed to reach GitHub Releases: {e}"))?;

    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub API returned HTTP {}", resp.status()));
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Invalid GitHub release payload: {e}"))?;

    if !is_newer_version(&release.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let installer = release
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.starts_with("typex-setup") && n.ends_with(".exe")
        })
        .ok_or_else(|| {
            format!(
                "Update {} found, but no TypeX-Setup installer asset is attached.",
                release.tag_name
            )
        })?;

    let sha256_url = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|a| a.browser_download_url.clone());

    let clean_ver = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    Ok(Some(UpdateInfo {
        version: clean_ver,
        tag: release.tag_name,
        asset_name: installer.name.clone(),
        download_url: installer.browser_download_url.clone(),
        asset_size: installer.size,
        sha256_url,
        release_notes: release.body.trim().to_string(),
        html_url: if release.html_url.is_empty() {
            RELEASES_PAGE_URL.to_string()
        } else {
            release.html_url
        },
    }))
}

fn update_temp_dir() -> PathBuf {
    std::env::temp_dir().join("TypeX_Update")
}

fn verify_pe_header(path: &Path) -> Result<(), String> {
    let mut file = File::open(path).map_err(|e| format!("Failed to open installer: {e}"))?;
    let mut magic = [0u8; 2];
    let n = file
        .read(&mut magic)
        .map_err(|e| format!("Failed to read installer header: {e}"))?;
    if n < 2 || &magic != b"MZ" {
        return Err("Downloaded file is not a valid Windows executable (missing MZ header).".into());
    }
    Ok(())
}

pub async fn download_installer(
    client: &Client,
    info: &UpdateInfo,
    on_progress: impl Fn(u64, u64),
) -> Result<PathBuf, String> {
    let dir = update_temp_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create update temp folder: {e}"))?;

    let expected_hash = if let Some(sum_url) = &info.sha256_url {
        match client
            .get(sum_url)
            .header("User-Agent", user_agent())
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r
                .text()
                .await
                .ok()
                .and_then(|txt| parse_sha256_for_asset(&txt, &info.asset_name)),
            _ => None,
        }
    } else {
        None
    };

    let part_path = dir.join(format!("{}.part", info.asset_name));
    let final_path = dir.join(&info.asset_name);

    let mut resp = client
        .get(&info.download_url)
        .header("User-Agent", user_agent())
        .send()
        .await
        .map_err(|e| format!("Failed to download update: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed with HTTP {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(info.asset_size);
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .map_err(|e| format!("Failed to create temp installer: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download interrupted: {e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Failed to write update chunk: {e}"))?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        on_progress(downloaded, total);
    }
    file.flush()
        .await
        .map_err(|e| format!("Failed to flush installer file: {e}"))?;
    drop(file);

    if downloaded == 0 {
        let _ = tokio::fs::remove_file(&part_path).await;
        return Err("Downloaded installer is empty.".to_string());
    }

    let check_path = part_path.clone();
    let header_res = tokio::task::spawn_blocking(move || verify_pe_header(&check_path))
        .await
        .map_err(|e| format!("Header check task failed: {e}"))?;
    if let Err(err) = header_res {
        let _ = tokio::fs::remove_file(&part_path).await;
        return Err(err);
    }

    if let Some(expected) = expected_hash {
        let actual = format!("{:x}", hasher.finalize());
        if actual != expected {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err("SHA-256 verification failed. Update download was discarded.".to_string());
        }
    }

    if final_path.exists() {
        let _ = tokio::fs::remove_file(&final_path).await;
    }
    tokio::fs::rename(&part_path, &final_path)
        .await
        .map_err(|e| format!("Failed to finalize installer file: {e}"))?;

    Ok(final_path)
}

pub fn launch_installer_script(installer_path: &Path) -> Result<(), String> {
    let dir = update_temp_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create update temp folder: {e}"))?;

    let script_path = dir.join("apply_update.bat");
    let log_path = dir.join("update.log");
    let current_exe = std::env::current_exe().ok();
    let default_target = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\"))
        .join("Programs")
        .join("TypeX")
        .join("typex.exe");
    let relaunch_exe = if default_target.exists() {
        default_target
    } else {
        current_exe.unwrap_or(default_target)
    };

    let installer_str = installer_path.display().to_string();
    let log_str = log_path.display().to_string();
    let relaunch_str = relaunch_exe.display().to_string();
    let dir_str = dir.display().to_string();

    let script = format!(
        "@echo off\r\n\
setlocal\r\n\
set TRIES=0\r\n\
:wait_loop\r\n\
tasklist /FI \"IMAGENAME eq typex.exe\" /NH 2>nul | find /I \"typex.exe\" >nul\r\n\
if errorlevel 1 goto run_setup\r\n\
set /a TRIES+=1\r\n\
if %TRIES% GEQ 15 goto run_setup\r\n\
timeout /t 1 /nobreak >nul\r\n\
goto wait_loop\r\n\
:run_setup\r\n\
\"{installer_str}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /LOG=\"{log_str}\"\r\n\
set EXITCODE=%ERRORLEVEL%\r\n\
if not \"%EXITCODE%\"==\"0\" (\r\n\
  powershell -NoProfile -Command \"Add-Type -AssemblyName PresentationFramework; [System.Windows.MessageBox]::Show('TypeX update failed (exit code %EXITCODE%). Your data backup is safe at %APPDATA%\\TypeX\\state.json.pre-update.bak. Log: {log_str}','TypeX Update Error','OK','Error')\"\r\n\
  exit /b %EXITCODE%\r\n\
)\r\n\
if exist \"{relaunch_str}\" (\r\n\
  start \"\" \"{relaunch_str}\"\r\n\
)\r\n\
timeout /t 2 /nobreak >nul\r\n\
rmdir /s /q \"{dir_str}\" >nul 2>&1\r\n"
    );

    fs::write(&script_path, script)
        .map_err(|e| format!("Failed to write update helper script: {e}"))?;

    Command::new("cmd")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("Failed to launch update script: {e}"))?;

    Ok(())
}

pub fn open_url_in_browser(url: &str) {
    let _ = Command::new("cmd")
        .args(["/C", "start", "", url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("0.1.0"), Some((0, 1, 0)));
        assert_eq!(parse_semver("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_semver("V2.0"), Some((2, 0, 0)));
        assert_eq!(parse_semver("v1.2.3-beta.1+build4"), Some((1, 2, 3)));
        assert_eq!(parse_semver("invalid"), None);

        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(is_newer_version("0.1.1", "0.1.0"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("v0.0.9", "0.1.0"));
    }

    #[test]
    fn sha256sums_parser_matches_asset() {
        let hash = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let text = format!("{hash}  TypeX-Setup-v0.2.0.exe\n");
        assert_eq!(
            parse_sha256_for_asset(&text, "typex-setup-v0.2.0.exe"),
            Some(hash.to_string())
        );
        assert_eq!(
            parse_sha256_for_asset(&text, "Other.exe"),
            None
        );
    }
}
