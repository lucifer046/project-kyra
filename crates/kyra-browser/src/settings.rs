use serde::{Deserialize, Serialize};

/// The `[browser]` section of `config.toml`. Every field has a default, so the section can be
/// left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    /// Let Kyra work in Chrome.
    pub enabled: bool,
    /// The full path of open-browser-use.exe. Empty: Kyra looks where npm puts it, then on PATH.
    pub command: String,
    /// Which Chrome profile to use when several have the extension: its folder ("Profile 1")
    /// or its name. Empty: the one that connected last.
    pub profile: String,
    /// How long to wait for Chrome to answer one step.
    pub timeout_seconds: u64,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            command: String::new(),
            profile: String::new(),
            timeout_seconds: 15,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_settings_from_before_open_browser_use() {
        let s: BrowserSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, BrowserSettings::default());
        // The old extension's settings are ignored, not an error.
        let old = r#"{ "enabled": false, "port": 17893, "extra_extension_ids": [] }"#;
        assert!(
            !serde_json::from_str::<BrowserSettings>(old)
                .unwrap()
                .enabled
        );
    }
}
