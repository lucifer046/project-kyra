//! The handle the rest of Kyra holds.

use crate::obu::Obu;
use crate::{BrowserSettings, commands};
use serde_json::Value;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Why a command did not produce a result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BrowserError {
    #[error("Open Browser Use isn't installed")]
    NotInstalled,
    #[error("Chrome isn't connected to Open Browser Use")]
    NotConnected,
    #[error("Chrome didn't answer in time")]
    Timeout,
    #[error("Chrome disconnected before answering")]
    Disconnected,
    /// Chrome or the page reported an error (its own words).
    #[error("{0}")]
    Chrome(String),
}

/// A borrowed tab is given back after this long without a command. Long enough for the brain
/// to think between two steps on a page, short enough that Chrome's "started debugging this
/// browser" bar doesn't linger.
const IDLE: Duration = Duration::from_secs(20);

type Fake = dyn Fn(&str, &Value) -> Result<Value, String> + Send + Sync;
type PageTitle = dyn Fn() -> Option<String> + Send + Sync;

enum Backend {
    /// One command at a time: they share the borrowed tab.
    Obu(Box<tokio::sync::Mutex<Obu>>),
    Fake(Box<Fake>),
}

struct Inner {
    backend: Backend,
    front_page: OnceLock<Arc<PageTitle>>,
}

/// Cheap to clone; every clone uses the same Open Browser Use process.
#[derive(Clone)]
pub struct Browser {
    inner: Arc<Inner>,
}

impl Browser {
    fn with(backend: Backend) -> Self {
        Self {
            inner: Arc::new(Inner {
                backend,
                front_page: OnceLock::new(),
            }),
        }
    }

    /// Starts nothing yet: Open Browser Use runs from the first command on.
    pub fn new(settings: &BrowserSettings) -> Self {
        Self::with(Backend::Obu(Box::new(tokio::sync::Mutex::new(Obu::new(
            settings.clone(),
        )))))
    }

    /// A stand-in Chrome for tests: `respond` answers every command.
    pub fn fake<F>(respond: F) -> Self
    where
        F: Fn(&str, &Value) -> Result<Value, String> + Send + Sync + 'static,
    {
        Self::with(Backend::Fake(Box::new(respond)))
    }

    /// How to learn the title of the page in the front Chrome window, which Open Browser Use
    /// doesn't say. May block. Only the first call counts.
    pub fn set_front_page(&self, title: Arc<PageTitle>) {
        let _ = self.inner.front_page.set(title);
    }

    /// Runs one command (`commands.rs` lists them).
    pub async fn call(&self, cmd: &str, args: Value) -> Result<Value, BrowserError> {
        let obu = match &self.inner.backend {
            Backend::Fake(respond) => return respond(cmd, &args).map_err(BrowserError::Chrome),
            Backend::Obu(obu) => obu,
        };
        let front = match self.inner.front_page.get().cloned() {
            Some(title) => tokio::task::spawn_blocking(move || title())
                .await
                .ok()
                .flatten(),
            None => None,
        };
        let mut obu = obu.lock().await;
        let result = commands::run(&mut obu, front.as_deref(), cmd, &args).await;
        if obu.holds_a_tab() {
            self.release_when_idle();
        }
        result
    }

    fn release_when_idle(&self) {
        let inner = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            tokio::time::sleep(IDLE).await;
            if let Some(inner) = inner.upgrade()
                && let Backend::Obu(obu) = &inner.backend
            {
                let mut obu = obu.lock().await;
                if obu.idle_for() >= IDLE {
                    obu.release().await;
                }
            }
        });
    }

    /// Gives a borrowed tab back now (Kyra is closing).
    pub async fn release(&self) {
        if let Backend::Obu(obu) = &self.inner.backend {
            obu.lock().await.release().await;
        }
    }

    pub async fn connected(&self) -> bool {
        self.call("info", Value::Null).await.is_ok()
    }

    /// Runs Open Browser Use's own set-up: it registers itself with Chrome and opens the
    /// extension's page in the Chrome Web Store, where you add it.
    pub async fn set_up(&self) -> Result<(), BrowserError> {
        match &self.inner.backend {
            Backend::Fake(respond) => respond("setup", &Value::Null)
                .map(|_| ())
                .map_err(BrowserError::Chrome),
            Backend::Obu(obu) => obu.lock().await.set_up().await,
        }
    }
}
