use serde::{Deserialize, Serialize};

/// The `[browser]` section of `config.toml`. Every field has a default, so the section can be
/// left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BridgeSettings {
    /// Start the bridge server with Kayra.
    pub enabled: bool,
    /// Must match `PORTS` in `extension/kayra-bridge/background.js`.
    pub port: u16,
    /// Extra extension IDs allowed to connect, for a fork of the extension with its own key.
    pub extra_extension_ids: Vec<String>,
    /// How long to wait for the extension to answer one command.
    pub timeout_seconds: u64,
}

impl Default for BridgeSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: crate::DEFAULT_PORT,
            extra_extension_ids: Vec::new(),
            timeout_seconds: 15,
        }
    }
}

impl BridgeSettings {
    /// The `Origin` header values the server accepts.
    pub fn allowed_origins(&self) -> Vec<String> {
        std::iter::once(crate::EXTENSION_ID)
            .chain(self.extra_extension_ids.iter().map(String::as_str))
            .map(str::trim)
            .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_lowercase()))
            .map(|id| format!("chrome-extension://{id}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_origins() {
        let s: BridgeSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.port, 17893);
        assert!(s.enabled);
        assert_eq!(
            s.allowed_origins(),
            vec!["chrome-extension://gdllbbphfpgfcgmpjjklkkkpebimeeel"]
        );
        let s = BridgeSettings {
            extra_extension_ids: vec!["abcdefabcdefabcdefabcdefabcdefab".into(), "Bad ID!".into()],
            ..Default::default()
        };
        assert_eq!(s.allowed_origins().len(), 2);
    }
}
