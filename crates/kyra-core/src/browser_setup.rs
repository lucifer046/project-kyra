//! "Set up the browser": connects Chrome through Open Browser Use. Its own set-up registers it
//! with Chrome and opens the extension's page in the Chrome Web Store; adding the extension is
//! your click.

use crate::Core;
use kyra_browser::BrowserError;
use kyra_policy::ActionResult;

impl Core {
    pub(crate) async fn run_browser_setup(&self) -> ActionResult {
        let Some(browser) = self.browser() else {
            return ActionResult::failed(crate::BROWSER_OFF);
        };
        if browser.connected().await {
            return ActionResult::ok("Chrome is already connected.");
        }
        // What an installed (MSIX) Kyra writes to the registry stays inside the package, where
        // Chrome can't see it.
        let packaged = std::env::current_exe().is_ok_and(|exe| {
            matches!(
                kyra_update::install_kind(&exe),
                kyra_update::InstallKind::Packaged
            )
        });
        if packaged {
            return ActionResult::ok(
                "In a terminal, run npm install -g open-browser-use and then open-browser-use setup. Add the extension on the page that opens, then ask me for the browser status.",
            );
        }
        match browser.set_up().await {
            Ok(()) => ActionResult::ok(
                "I've opened the Open Browser Use page in the Chrome Web Store. Add the extension there, and restart Chrome if it asks. Then say \"browser status\".",
            ),
            Err(BrowserError::NotInstalled) => {
                ActionResult::failed(kyra_browser::actions::NOT_INSTALLED)
            }
            Err(e) => ActionResult::failed(format!("I couldn't set up Open Browser Use: {e}.")),
        }
    }
}
