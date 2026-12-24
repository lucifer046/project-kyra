//! Reading the PC, the parts that work on any OS. Battery and Wi-Fi are read by
//! `kayra-hands` on Windows.

use std::path::Path;

/// File endings browsers and download tools use while a file is still arriving.
const PARTIAL_ENDINGS: &[&str] = &[
    ".crdownload",
    ".part",
    ".partial",
    ".download",
    ".opdownload",
    ".tmp",
];

/// True while `dir` (the Downloads folder) holds a partial download. Only the top level is
/// looked at; `None` if the folder can't be read.
pub fn downloading(dir: &Path) -> Option<bool> {
    let entries = std::fs::read_dir(dir).ok()?;
    Some(entries.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        PARTIAL_ENDINGS.iter().any(|end| name.ends_with(end))
    }))
}

/// The user's Downloads folder.
pub fn downloads_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| Path::new(&home).join("Downloads"))
}

/// Running process names, lowercase, without ".exe".
pub fn process_names() -> Option<Vec<String>> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new().ok()?;
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut names: Vec<String> = sys
        .processes()
        .values()
        .map(|p| {
            p.name()
                .to_string_lossy()
                .to_lowercase()
                .trim_end_matches(".exe")
                .to_owned()
        })
        .collect();
    names.sort();
    names.dedup();
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_files_mean_downloading() {
        let dir = std::env::temp_dir().join(format!("kayra-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("done.zip"), b"x").unwrap();
        assert_eq!(downloading(&dir), Some(false));
        std::fs::write(dir.join("big.iso.crdownload"), b"x").unwrap();
        assert_eq!(downloading(&dir), Some(true));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(downloading(&dir), None);
    }

    #[test]
    fn processes_can_be_listed() {
        let names = process_names().unwrap();
        assert!(!names.is_empty());
    }
}
