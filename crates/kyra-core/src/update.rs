//! "Check for updates", and the daily check kyra.exe runs. The mechanics are in
//! `kyra-update`; this decides what to do for each kind of install and what to say.

use crate::Core;
use kyra_policy::ActionResult;
use kyra_update::{InstallKind, Version};

/// The running version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

impl Core {
    /// Checks GitHub for a newer release and acts on it: a portable install downloads it for
    /// the next start; an MSIX install is updated by Windows; a development build is told.
    /// With `quiet`, says nothing when Kyra is up to date or the check fails (the daily
    /// check), so `None` means nothing worth saying.
    pub async fn check_for_updates(&self, quiet: bool) -> Option<String> {
        let settings = self.updates.clone();
        let updates_dir = self.paths.get().map(|p| p.data_dir.join("updates"));
        let outcome = tokio::task::spawn_blocking(move || -> Result<Option<String>, String> {
            let current = Version::parse(VERSION).ok_or("this build has no version number")?;
            let Some(release) = kyra_update::check(&settings, &current)? else {
                return Ok(None);
            };
            let v = release.version.to_string();
            let kind = std::env::current_exe()
                .map(|exe| kyra_update::install_kind(&exe))
                .unwrap_or(InstallKind::Dev);
            Ok(Some(match kind {
                InstallKind::Packaged => format!(
                    "Kyra {v} is out. Windows installs it by itself, and it's used the next time Kyra starts."
                ),
                InstallKind::Portable(_) => {
                    let dir = updates_dir.ok_or("Kyra doesn't know its folders yet")?;
                    if kyra_update::pending(&dir).is_some_and(|p| p.version == v) {
                        format!("Kyra {v} is already downloaded. It's used the next time Kyra starts.")
                    } else {
                        kyra_update::stage(&release, &dir)?;
                        format!("Kyra {v} is downloaded. It's used the next time Kyra starts.")
                    }
                }
                InstallKind::Dev => format!(
                    "Kyra {v} is out on GitHub. This is a development build, so update it with git."
                ),
            }))
        })
        .await
        .unwrap_or_else(|_| Err("the check stopped unexpectedly".into()));
        match outcome {
            Ok(Some(text)) => Some(text),
            Ok(None) if quiet => None,
            Ok(None) => Some(format!("You have the latest Kyra ({VERSION}).")),
            Err(e) if quiet => {
                tracing::info!(error = %e, "update check");
                None
            }
            Err(e) => Some(format!("I couldn't check for updates: {e}.")),
        }
    }

    pub(crate) async fn run_update_action(&self) -> ActionResult {
        if !self.updates.enabled {
            return ActionResult::ok(
                "Update checks are turned off in config.toml ([updates] enabled = false).",
            );
        }
        ActionResult::ok(self.check_for_updates(false).await.unwrap_or_default())
    }
}
