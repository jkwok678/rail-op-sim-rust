//! Release update checking against GitHub Releases `latest.json`.

use std::cmp::Ordering;

use serde_json::{Map, Value};

use crate::platform;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/jkwok678/rail-op-sim-rust/releases/latest/download/latest.json";
pub const RELEASES_URL: &str = "https://github.com/jkwok678/rail-op-sim-rust/releases";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseArtifact {
    pub kind: String,
    pub filename: String,
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
}

/// Parsed form of the `latest.json` manifest emitted by `scripts/bundle-macos.sh`.
///
/// why: `serde` is not a direct dependency of `rail-app`, so this is parsed via `serde_json::Value`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseManifest {
    pub app: String,
    pub bundle_id: String,
    pub version: String,
    pub tag: String,
    pub platform: String,
    pub arch: String,
    pub minimum_macos: String,
    pub release_date: String,
    pub release_url: String,
    pub notes_url: Option<String>,
    pub download_url: Option<String>,
    pub sha256: Option<String>,
    pub signed: String,
    pub notarized: bool,
    pub artifacts: Vec<ReleaseArtifact>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate {
        current: String,
    },
    Available {
        current: String,
        latest: String,
        download_url: String,
        release_url: String,
    },
    Failed(String),
}

fn is_https_url(url: &str) -> bool {
    url.starts_with("https://") && !url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
}

fn required_string(obj: &Map<String, Value>, key: &str) -> Result<String, String> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("Update manifest is missing string field \"{key}\"."))
}

fn optional_string(obj: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(format!("Update manifest field \"{key}\" must be a string.")),
    }
}

fn required_bool(obj: &Map<String, Value>, key: &str) -> Result<bool, String> {
    obj.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("Update manifest is missing boolean field \"{key}\"."))
}

fn required_u64(obj: &Map<String, Value>, key: &str) -> Result<u64, String> {
    obj.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("Update manifest is missing integer field \"{key}\"."))
}

fn parse_artifacts(obj: &Map<String, Value>) -> Result<Vec<ReleaseArtifact>, String> {
    let Some(value) = obj.get("artifacts") else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or_else(|| "Update manifest field \"artifacts\" must be an array.".to_owned())?;
    let mut artifacts = Vec::with_capacity(items.len());
    for item in items {
        let entry = item
            .as_object()
            .ok_or_else(|| "Each artifact entry must be an object.".to_owned())?;
        artifacts.push(ReleaseArtifact {
            kind: required_string(entry, "kind")?,
            filename: required_string(entry, "filename")?,
            url: required_string(entry, "url")?,
            sha256: required_string(entry, "sha256")?,
            size_bytes: required_u64(entry, "size_bytes")?,
        });
    }
    Ok(artifacts)
}

/// Parses a `latest.json` release manifest.
pub fn parse_manifest(text: &str) -> Result<ReleaseManifest, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| "The update manifest is not valid JSON.".to_owned())?;
    let obj = value
        .as_object()
        .ok_or_else(|| "The update manifest must be a JSON object.".to_owned())?;

    Ok(ReleaseManifest {
        app: required_string(obj, "app")?,
        bundle_id: required_string(obj, "bundle_id")?,
        version: required_string(obj, "version")?,
        tag: required_string(obj, "tag")?,
        platform: required_string(obj, "platform")?,
        arch: required_string(obj, "arch")?,
        minimum_macos: required_string(obj, "minimum_macos")?,
        release_date: required_string(obj, "release_date")?,
        release_url: required_string(obj, "release_url")?,
        notes_url: optional_string(obj, "notes_url")?,
        download_url: optional_string(obj, "download_url")?,
        sha256: optional_string(obj, "sha256")?,
        signed: required_string(obj, "signed")?,
        notarized: required_bool(obj, "notarized")?,
        artifacts: parse_artifacts(obj)?,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParsedVersion<'a> {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Option<&'a str>,
}

fn parse_number(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

fn parse_version(raw: &str) -> Option<ParsedVersion<'_>> {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let without_build = without_v
        .split_once('+')
        .map_or(without_v, |(before, _)| before);
    let (core, prerelease) = match without_build.split_once('-') {
        Some((core, pre)) => {
            if pre.is_empty() {
                return None;
            }
            for ident in pre.split('.') {
                if ident.is_empty()
                    || !ident
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                {
                    return None;
                }
            }
            (core, Some(pre))
        }
        None => (without_build, None),
    };

    let mut parts = core.split('.');
    let major = parse_number(parts.next()?)?;
    let minor = parse_number(parts.next()?)?;
    let patch = parse_number(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some(ParsedVersion {
        major,
        minor,
        patch,
        prerelease,
    })
}

fn is_numeric_ident(ident: &str) -> bool {
    !ident.is_empty() && ident.bytes().all(|byte| byte.is_ascii_digit())
}

fn cmp_numeric_ident(a: &str, b: &str) -> Ordering {
    let a = a.trim_start_matches('0');
    let b = b.trim_start_matches('0');
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

fn cmp_prerelease(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(la), Some(rb)) => {
                let ord = match (is_numeric_ident(la), is_numeric_ident(rb)) {
                    (true, true) => cmp_numeric_ident(la, rb),
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => la.cmp(rb),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

fn cmp_versions(left: ParsedVersion<'_>, right: ParsedVersion<'_>) -> Ordering {
    (left.major, left.minor, left.patch)
        .cmp(&(right.major, right.minor, right.patch))
        .then_with(|| match (left.prerelease, right.prerelease) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => cmp_prerelease(a, b),
        })
}

/// Returns `true` when `latest` is a valid semver strictly newer than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (Some(latest), Some(current)) = (parse_version(latest), parse_version(current)) else {
        return false;
    };
    cmp_versions(latest, current) == Ordering::Greater
}

/// Validates a parsed manifest's URLs and compares its version against `current`.
pub fn evaluate_manifest(manifest: &ReleaseManifest, current: &str) -> UpdateCheck {
    if !is_https_url(&manifest.release_url) {
        return UpdateCheck::Failed("The update manifest has an invalid release URL.".to_owned());
    }
    let download_url = match manifest.download_url.as_deref() {
        Some(url) if !url.is_empty() => {
            if !is_https_url(url) {
                return UpdateCheck::Failed(
                    "The update manifest has an invalid download URL.".to_owned(),
                );
            }
            url.to_owned()
        }
        _ => manifest.release_url.clone(),
    };
    if parse_version(&manifest.version).is_none() {
        return UpdateCheck::Failed("The update manifest has an invalid version.".to_owned());
    }

    if is_newer(&manifest.version, current) {
        UpdateCheck::Available {
            current: current.to_owned(),
            latest: manifest.version.clone(),
            download_url,
            release_url: manifest.release_url.clone(),
        }
    } else {
        UpdateCheck::UpToDate {
            current: current.to_owned(),
        }
    }
}

/// Fetches and evaluates the latest release manifest.
///
/// Intended to be called from a background thread.
pub fn check_for_updates() -> UpdateCheck {
    let body = match platform::updates::fetch_manifest(DEFAULT_MANIFEST_URL) {
        Ok(body) => body,
        Err(error) => return UpdateCheck::Failed(error),
    };
    let manifest = match parse_manifest(&body) {
        Ok(manifest) => manifest,
        Err(error) => return UpdateCheck::Failed(error),
    };
    evaluate_manifest(&manifest, CURRENT_VERSION)
}

/// Opens a verified HTTPS download or release page URL in the browser.
pub fn open_download(url: &str) -> Result<(), String> {
    platform::updates::open_url(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_MANIFEST: &str = r#"{
  "app": "Rail Ops Sim",
  "bundle_id": "io.github.jkwok678.rail-op-sim",
  "version": "0.2.0",
  "tag": "v0.2.0",
  "platform": "macos",
  "arch": "universal",
  "minimum_macos": "12.0",
  "release_date": "2026-12-25T18:00:00Z",
  "release_url": "https://github.com/jkwok678/rail-op-sim-rust/releases/tag/v0.2.0",
  "notes_url": "https://github.com/jkwok678/rail-op-sim-rust/releases/tag/v0.2.0",
  "download_url": "https://github.com/jkwok678/rail-op-sim-rust/releases/download/v0.2.0/Rail-Ops-Sim-0.2.0-macos-universal.dmg",
  "sha256": "deadbeef",
  "signed": "developer-id",
  "notarized": true,
  "artifacts": [
    {
      "kind": "dmg",
      "filename": "Rail-Ops-Sim-0.2.0-macos-universal.dmg",
      "url": "https://github.com/jkwok678/rail-op-sim-rust/releases/download/v0.2.0/Rail-Ops-Sim-0.2.0-macos-universal.dmg",
      "sha256": "deadbeef",
      "size_bytes": 12345678
    }
  ]
}"#;

    #[test]
    fn parses_bundle_macos_manifest() {
        let manifest = parse_manifest(SAMPLE_MANIFEST).unwrap();
        assert_eq!(manifest.app, "Rail Ops Sim");
        assert_eq!(manifest.bundle_id, "io.github.jkwok678.rail-op-sim");
        assert_eq!(manifest.version, "0.2.0");
        assert_eq!(manifest.tag, "v0.2.0");
        assert_eq!(manifest.platform, "macos");
        assert_eq!(manifest.arch, "universal");
        assert_eq!(manifest.minimum_macos, "12.0");
        assert_eq!(manifest.signed, "developer-id");
        assert!(manifest.notarized);
        assert_eq!(manifest.artifacts.len(), 1);
        assert_eq!(manifest.artifacts[0].kind, "dmg");
        assert_eq!(manifest.artifacts[0].size_bytes, 12_345_678);
    }

    #[test]
    fn rejects_invalid_manifest() {
        assert!(parse_manifest("not json").is_err());
        assert!(parse_manifest("[]").is_err());
        assert!(parse_manifest("{}").is_err());
    }

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.1.1", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.1.0", "0.1.0-rc.1"));
        assert!(is_newer("0.1.0-rc.2", "0.1.0-rc.1"));
        assert!(is_newer("0.1.0-rc.10", "0.1.0-rc.2"));
        assert!(is_newer("0.1.0-rc.1", "0.1.0-alpha.1"));
        assert!(is_newer("0.1.0-alpha.1", "0.1.0-alpha"));

        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-rc.1", "0.1.0"));
        assert!(!is_newer("0.1.0+build.2", "0.1.0+build.1"));
        assert!(!is_newer("0.0.9", "0.1.0"));

        assert!(!is_newer("", "0.1.0"));
        assert!(!is_newer("latest", "0.1.0"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(!is_newer("0.1.0.1", "0.1.0"));
        assert!(!is_newer("0.1.0-", "0.1.0"));
        assert!(!is_newer("0.1.0", "bad"));
    }

    #[test]
    fn evaluates_available_and_up_to_date() {
        let manifest = parse_manifest(SAMPLE_MANIFEST).unwrap();
        assert_eq!(
            evaluate_manifest(&manifest, "0.1.0"),
            UpdateCheck::Available {
                current: "0.1.0".to_owned(),
                latest: "0.2.0".to_owned(),
                download_url: "https://github.com/jkwok678/rail-op-sim-rust/releases/download/v0.2.0/Rail-Ops-Sim-0.2.0-macos-universal.dmg".to_owned(),
                release_url: "https://github.com/jkwok678/rail-op-sim-rust/releases/tag/v0.2.0".to_owned(),
            }
        );
        assert_eq!(
            evaluate_manifest(&manifest, "0.2.0"),
            UpdateCheck::UpToDate {
                current: "0.2.0".to_owned()
            }
        );
        assert_eq!(
            evaluate_manifest(&manifest, "0.3.0"),
            UpdateCheck::UpToDate {
                current: "0.3.0".to_owned()
            }
        );
    }

    #[test]
    fn falls_back_to_release_url_when_download_url_missing() {
        let mut manifest = parse_manifest(SAMPLE_MANIFEST).unwrap();
        manifest.download_url = None;
        assert_eq!(
            evaluate_manifest(&manifest, "0.1.0"),
            UpdateCheck::Available {
                current: "0.1.0".to_owned(),
                latest: "0.2.0".to_owned(),
                download_url: manifest.release_url.clone(),
                release_url: manifest.release_url.clone(),
            }
        );
    }

    #[test]
    fn refuses_non_https_urls() {
        let mut manifest = parse_manifest(SAMPLE_MANIFEST).unwrap();
        manifest.download_url = Some("http://example.com/app.dmg".to_owned());
        assert!(matches!(
            evaluate_manifest(&manifest, "0.1.0"),
            UpdateCheck::Failed(_)
        ));

        manifest.download_url = Some("file:///tmp/app.dmg".to_owned());
        assert!(matches!(
            evaluate_manifest(&manifest, "0.1.0"),
            UpdateCheck::Failed(_)
        ));

        manifest.download_url = None;
        manifest.release_url = "javascript:alert(1)".to_owned();
        assert!(matches!(
            evaluate_manifest(&manifest, "0.1.0"),
            UpdateCheck::Failed(_)
        ));

        assert!(platform::updates::fetch_manifest("http://example.com/latest.json").is_err());
        assert!(open_download("http://example.com/app.dmg").is_err());
    }
}
