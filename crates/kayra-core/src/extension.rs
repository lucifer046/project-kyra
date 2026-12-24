//! "Set up the browser extension": puts a copy of the Kayra Bridge extension where Chrome can
//! load it, opens that folder and says the three clicks left. The copy lives in
//! `%LOCALAPPDATA%\Kayra\kayra-bridge`, because an installed (MSIX) Kayra's own folder can't
//! be browsed. kayra.exe refreshes the copy at start-up when an update brings a newer
//! extension; "update the browser extension" then reloads it in Chrome.

use crate::Core;
use kayra_policy::{Action, ActionResult};
use std::path::{Path, PathBuf};

/// The extension shipped with this Kayra: `extension\kayra-bridge` next to kayra.exe in a
/// release, or in the repository for a development build.
pub fn bundled_extension() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .take(5)
        .map(|dir| dir.join("extension").join("kayra-bridge"))
        .find(|dir| dir.join("manifest.json").exists())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Copies the bundled extension to `<data_dir>/kayra-bridge` when it's missing or different.
/// Returns the copy's folder.
pub fn sync_extension(data_dir: &Path) -> Result<PathBuf, String> {
    let from = bundled_extension().ok_or("this Kayra has no copy of the extension")?;
    let to = data_dir.join("kayra-bridge");
    let same = std::fs::read(from.join("manifest.json")).ok()
        == std::fs::read(to.join("manifest.json")).ok()
        && std::fs::read(from.join("background.js")).ok()
            == std::fs::read(to.join("background.js")).ok();
    if !same {
        copy_dir(&from, &to).map_err(|e| e.to_string())?;
    }
    Ok(to)
}

impl Core {
    pub(crate) async fn run_extension_setup(&self) -> ActionResult {
        let Some(paths) = self.paths.get().cloned() else {
            return ActionResult::failed("Kayra doesn't know its folders yet.");
        };
        let folder = match sync_extension(&paths.data_dir) {
            Ok(f) => f,
            Err(e) => {
                return ActionResult::failed(format!("I couldn't set up the extension: {e}."));
            }
        };
        let connected = self.browser().is_some_and(|b| b.connected());
        if connected {
            return ActionResult::ok(
                "Chrome is already connected. Say \"update the browser extension\" to reload it.",
            );
        }
        let open =
            Action::new("kayra", "open_extension_folder").target(folder.display().to_string());
        // Boxed: the gate leads back to run(), which called this.
        let opened = Box::pin(self.gate_from(open, "router")).await;
        let place = if opened.starts_with("Opened") {
            "I've opened the folder"
        } else {
            "It's in your Kayra data folder, under kayra-bridge"
        };
        ActionResult::ok(format!(
            "The Kayra Bridge extension is ready. {place}. In Chrome, go to chrome://extensions, turn on Developer mode, click Load unpacked and choose that kayra-bridge folder. It connects within half a minute."
        ))
    }
}
