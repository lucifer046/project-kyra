//! Updates for Kayra.
//!
//! * **MSIX install:** Windows updates Kayra itself. The package was installed from
//!   `Kayra.appinstaller` on the latest GitHub release, which tells App Installer to check for
//!   a newer version every time Kayra starts. Nothing here runs for it except the check that
//!   tells you a newer version exists.
//! * **Portable zip:** a folder with a `kayra.portable` marker next to `kayra.exe`. Once a day
//!   Kayra asks GitHub for the latest release, downloads the portable zip and `SHA256SUMS`,
//!   checks the hash, unpacks it into `%LOCALAPPDATA%\Kayra\updates\<version>` and says so.
//!   On the next start, before anything else, [`apply_pending`] swaps the files in (renaming
//!   the old ones to `*.old`, put back if anything fails) and starts the new `kayra.exe`.
//! * **Development build** (cargo, no marker): only says that a newer release exists.
//!
//! Downloads use Windows' own `curl.exe` and unpacking its `tar.exe`, so Kayra carries no HTTP
//! or zip code. Turn all of it off with `[updates] enabled = false`.

mod github;
mod install;
mod version;

pub use github::{Asset, Release, parse_latest};
pub use install::{
    InstallKind, Pending, apply_pending, cleanup_old, install_kind, pending, sha256_hex,
    verify_sum, write_pending,
};
pub use version::Version;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// `[updates]` in config.toml.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    pub enabled: bool,
    /// Also take pre-releases (betas).
    pub prerelease: bool,
    /// Where releases are published ("owner/name").
    pub repo: String,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            prerelease: false,
            repo: "lucifer046/project-kayra".into(),
        }
    }
}

/// The portable zip's name in a release, for a version ("2.0.1" -> "Kayra-2.0.1-portable-x64.zip").
pub fn portable_asset(version: &Version) -> String {
    format!("Kayra-{version}-portable-x64.zip")
}

fn curl() -> Command {
    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.args([
        "-fsSL",
        "--proto",
        "=https",
        "--max-time",
        "900",
        "-A",
        "Kayra-updater",
    ]);
    cmd
}

/// GET a URL as text.
pub fn fetch_text(url: &str) -> Result<String, String> {
    let out = curl()
        .args(["-H", "Accept: application/vnd.github+json", url])
        .output()
        .map_err(|e| format!("couldn't run curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "GitHub didn't answer ({})",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Download a URL to a file.
pub fn fetch_file(url: &str, dest: &Path) -> Result<(), String> {
    let status = curl()
        .arg("-o")
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("couldn't run curl: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("the download failed".into())
    }
}

/// The newest release newer than `current`, if any.
pub fn check(settings: &UpdateSettings, current: &Version) -> Result<Option<Release>, String> {
    let url = if settings.prerelease {
        format!(
            "https://api.github.com/repos/{}/releases?per_page=10",
            settings.repo
        )
    } else {
        format!(
            "https://api.github.com/repos/{}/releases/latest",
            settings.repo
        )
    };
    let body = fetch_text(&url)?;
    let release = if settings.prerelease {
        github::parse_newest(&body)?
    } else {
        Some(parse_latest(&body)?)
    };
    Ok(release.filter(|r| r.version > *current))
}

/// Downloads, checks and unpacks a release's portable zip into `updates_dir/<version>`, and
/// records it as pending. Returns the folder.
pub fn stage(release: &Release, updates_dir: &Path) -> Result<PathBuf, String> {
    let zip_name = portable_asset(&release.version);
    let zip = release
        .asset(&zip_name)
        .ok_or_else(|| format!("the release has no {zip_name}"))?;
    let sums = release
        .asset("SHA256SUMS")
        .ok_or("the release has no SHA256SUMS")?;
    std::fs::create_dir_all(updates_dir).map_err(|e| e.to_string())?;
    let zip_path = updates_dir.join(&zip_name);
    fetch_file(&zip.url, &zip_path)?;
    let sums_text = fetch_text(&sums.url)?;
    verify_sum(&zip_path, &zip_name, &sums_text)?;
    let dir = updates_dir.join(release.version.to_string());
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut tar = Command::new(if cfg!(windows) { "tar.exe" } else { "tar" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        tar.creation_flags(0x0800_0000);
    }
    let ok = tar
        .arg("-xf")
        .arg(&zip_path)
        .arg("-C")
        .arg(&dir)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::fs::remove_file(&zip_path);
    if !ok || !dir.join("kayra.exe").exists() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("the downloaded zip didn't unpack into a Kayra folder".into());
    }
    write_pending(
        updates_dir,
        &Pending {
            version: release.version.to_string(),
            dir: dir.clone(),
        },
    )?;
    Ok(dir)
}
