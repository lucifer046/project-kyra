//! How Kayra was installed, and swapping a staged portable update in.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The marker file in a portable Kayra folder.
pub const PORTABLE_MARKER: &str = "kayra.portable";
const PENDING: &str = "pending.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    /// Installed from the MSIX package; Windows updates it.
    Packaged,
    /// A portable folder; Kayra updates it itself.
    Portable(PathBuf),
    /// A development build; updates are only reported.
    Dev,
}

/// Which kind of install the running `exe` belongs to.
pub fn install_kind(exe: &Path) -> InstallKind {
    let text = exe.to_string_lossy().to_lowercase();
    if text.contains("\\windowsapps\\") {
        return InstallKind::Packaged;
    }
    match exe.parent() {
        Some(dir) if dir.join(PORTABLE_MARKER).exists() => InstallKind::Portable(dir.to_path_buf()),
        _ => InstallKind::Dev,
    }
}

/// An update downloaded and waiting for the next start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub version: String,
    pub dir: PathBuf,
}

pub fn write_pending(updates_dir: &Path, p: &Pending) -> Result<(), String> {
    let text = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    std::fs::write(updates_dir.join(PENDING), text).map_err(|e| e.to_string())
}

pub fn pending(updates_dir: &Path) -> Option<Pending> {
    let text = std::fs::read_to_string(updates_dir.join(PENDING)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn sha256_hex(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let digest = Sha256::digest(&bytes);
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Checks `path` against its line in a `SHA256SUMS` file ("<hex>  <name>").
pub fn verify_sum(path: &Path, name: &str, sums: &str) -> Result<(), String> {
    let expected = sums
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let hash = parts.next()?;
            let file = parts.next()?.trim_start_matches('*');
            (file == name).then(|| hash.to_lowercase())
        })
        .ok_or_else(|| format!("SHA256SUMS doesn't list {name}"))?;
    let actual = sha256_hex(path)?;
    if actual == expected {
        Ok(())
    } else {
        let _ = std::fs::remove_file(path);
        Err("the download didn't match its checksum, so I deleted it".into())
    }
}

fn files_under(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_path_buf());
            }
        }
    }
    out
}

fn old_name(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".old");
    PathBuf::from(s)
}

/// Swaps a pending update into `install_dir`. Each existing file is renamed to `*.old` (a
/// running exe can be renamed on Windows) and the new one copied in; if anything fails, every
/// change is put back. Returns the version applied.
pub fn apply_pending(install_dir: &Path, updates_dir: &Path) -> Result<Option<String>, String> {
    let Some(p) = pending(updates_dir) else {
        return Ok(None);
    };
    let _ = std::fs::remove_file(updates_dir.join(PENDING));
    if !p.dir.join("kayra.exe").exists() {
        return Err("the staged update is incomplete".into());
    }
    let mut done: Vec<(PathBuf, bool)> = Vec::new(); // (target, had an old file)
    let result = (|| -> Result<(), String> {
        for rel in files_under(&p.dir) {
            let target = install_dir.join(&rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let had_old = target.exists();
            if had_old {
                let old = old_name(&target);
                let _ = std::fs::remove_file(&old);
                std::fs::rename(&target, &old).map_err(|e| format!("{}: {e}", rel.display()))?;
            }
            done.push((target.clone(), had_old));
            std::fs::copy(p.dir.join(&rel), &target)
                .map_err(|e| format!("{}: {e}", rel.display()))?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        for (target, had_old) in done.into_iter().rev() {
            let _ = std::fs::remove_file(&target);
            if had_old {
                let _ = std::fs::rename(old_name(&target), &target);
            }
        }
        return Err(format!(
            "the update couldn't be applied, so nothing changed: {e}"
        ));
    }
    let _ = std::fs::remove_dir_all(&p.dir);
    Ok(Some(p.version))
}

/// Deletes the `*.old` files a previous update left (they're no longer running).
pub fn cleanup_old(install_dir: &Path) {
    for rel in files_under(install_dir) {
        if rel.extension().is_some_and(|e| e == "old") {
            let _ = std::fs::remove_file(install_dir.join(rel));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kayra-update-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn kinds() {
        assert_eq!(
            install_kind(Path::new(
                r"C:\Program Files\WindowsApps\Kayra_2.0.0.0_x64__abc\kayra.exe"
            )),
            InstallKind::Packaged
        );
        let d = temp("kind");
        assert_eq!(install_kind(&d.join("kayra.exe")), InstallKind::Dev);
        std::fs::write(d.join(PORTABLE_MARKER), "").unwrap();
        assert_eq!(
            install_kind(&d.join("kayra.exe")),
            InstallKind::Portable(d.clone())
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn checksums() {
        let d = temp("sum");
        let f = d.join("a.zip");
        std::fs::write(&f, b"hello").unwrap();
        let hex = sha256_hex(&f).unwrap();
        assert_eq!(
            hex,
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert!(verify_sum(&f, "a.zip", &format!("{hex}  a.zip\nffff  other.zip")).is_ok());
        assert!(verify_sum(&f, "b.zip", &format!("{hex}  a.zip")).is_err());
        assert!(verify_sum(&f, "a.zip", "0000  a.zip").is_err());
        assert!(!f.exists(), "a bad download is deleted");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn apply_swaps_files_and_cleans_up() {
        let root = temp("apply");
        let install = root.join("Kayra");
        let updates = root.join("updates");
        let staged = updates.join("2.0.1");
        std::fs::create_dir_all(install.join("extension")).unwrap();
        std::fs::create_dir_all(staged.join("extension")).unwrap();
        std::fs::write(install.join("kayra.exe"), "old exe").unwrap();
        std::fs::write(install.join("extension/background.js"), "old js").unwrap();
        std::fs::write(staged.join("kayra.exe"), "new exe").unwrap();
        std::fs::write(staged.join("extension/background.js"), "new js").unwrap();
        std::fs::write(staged.join("kayra-ui.exe"), "new ui").unwrap();
        write_pending(
            &updates,
            &Pending {
                version: "2.0.1".into(),
                dir: staged.clone(),
            },
        )
        .unwrap();

        assert_eq!(
            apply_pending(&install, &updates).unwrap().as_deref(),
            Some("2.0.1")
        );
        assert_eq!(
            std::fs::read_to_string(install.join("kayra.exe")).unwrap(),
            "new exe"
        );
        assert_eq!(
            std::fs::read_to_string(install.join("kayra-ui.exe")).unwrap(),
            "new ui"
        );
        assert_eq!(
            std::fs::read_to_string(install.join("kayra.exe.old")).unwrap(),
            "old exe"
        );
        assert!(pending(&updates).is_none());
        assert!(!staged.exists());
        assert_eq!(
            apply_pending(&install, &updates).unwrap(),
            None,
            "nothing twice"
        );
        cleanup_old(&install);
        assert!(!install.join("kayra.exe.old").exists());
        assert!(install.join("kayra.exe").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
