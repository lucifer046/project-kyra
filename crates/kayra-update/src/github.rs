//! The bits of GitHub's releases API that updates need.

use crate::Version;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    /// The download address (`browser_download_url`).
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub version: Version,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
    /// The release page, for "see what's new".
    pub page: String,
}

impl Release {
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

fn convert(raw: RawRelease) -> Option<Release> {
    if raw.draft {
        return None;
    }
    let version = Version::parse(&raw.tag_name)?;
    // Only GitHub's own download host: an asset pointing elsewhere is ignored.
    let assets = raw
        .assets
        .into_iter()
        .filter(|a| a.browser_download_url.starts_with("https://github.com/"))
        .map(|a| Asset {
            name: a.name,
            url: a.browser_download_url,
        })
        .collect();
    Some(Release {
        tag: raw.tag_name,
        version,
        prerelease: raw.prerelease,
        assets,
        page: raw.html_url,
    })
}

/// `GET /repos/{repo}/releases/latest`.
pub fn parse_latest(json: &str) -> Result<Release, String> {
    let raw: RawRelease =
        serde_json::from_str(json).map_err(|_| "GitHub's answer wasn't a release".to_owned())?;
    convert(raw).ok_or_else(|| "the latest release has no version number in its tag".into())
}

/// `GET /repos/{repo}/releases`: the newest by version, pre-releases included.
pub(crate) fn parse_newest(json: &str) -> Result<Option<Release>, String> {
    let raw: Vec<RawRelease> = serde_json::from_str(json)
        .map_err(|_| "GitHub's answer wasn't a list of releases".to_owned())?;
    Ok(raw
        .into_iter()
        .filter_map(convert)
        .max_by(|a, b| a.version.cmp(&b.version)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATEST: &str = r#"{
      "tag_name": "v2.0.1", "prerelease": false, "draft": false,
      "html_url": "https://github.com/lucifer046/project-kayra/releases/tag/v2.0.1",
      "assets": [
        { "name": "Kayra-2.0.1-portable-x64.zip", "browser_download_url": "https://github.com/lucifer046/project-kayra/releases/download/v2.0.1/Kayra-2.0.1-portable-x64.zip" },
        { "name": "SHA256SUMS", "browser_download_url": "https://github.com/lucifer046/project-kayra/releases/download/v2.0.1/SHA256SUMS" },
        { "name": "evil.zip", "browser_download_url": "https://example.com/evil.zip" }
      ]
    }"#;

    #[test]
    fn latest_release() {
        let r = parse_latest(LATEST).unwrap();
        assert_eq!(r.version, Version::parse("2.0.1").unwrap());
        assert!(r.asset("SHA256SUMS").is_some());
        assert!(
            r.asset("evil.zip").is_none(),
            "assets off GitHub are ignored"
        );
        assert!(parse_latest("{\"message\":\"Not Found\"}").is_err());
    }

    #[test]
    fn newest_with_prereleases() {
        let list = r#"[
          { "tag_name": "v2.1.0-beta.1", "prerelease": true },
          { "tag_name": "v2.0.1" },
          { "tag_name": "v9.0.0", "draft": true }
        ]"#;
        let r = parse_newest(list).unwrap().unwrap();
        assert_eq!(r.tag, "v2.1.0-beta.1");
    }
}
