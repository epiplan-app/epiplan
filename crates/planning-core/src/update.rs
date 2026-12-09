//! Looking for a newer Epiplan on GitHub Releases, and downloading it.
//!
//! Nothing here installs anything: that is the platform's job (replace the binary on Linux, the
//! system installer on Android, SideStore on iPhone), see `src-tauri/src/update.rs`.
//!
//! What can be trusted: the release list comes from api.github.com over HTTPS, and a file is only
//! downloaded from this repository's own release assets. On Linux the file must also match the
//! SHA-256 GitHub gives for the asset; on Android the system refuses an APK that is not signed
//! with the same key as the installed app.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Where the releases are.
pub const REPO: &str = "epiplan-app/epiplan";
/// A download must start with this: the repository's own release files, nothing else.
const DOWNLOAD_PREFIX: &str = "https://github.com/epiplan-app/epiplan/releases/download/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Linux,
    /// `arm64`: the phone is 64-bit ARM (the smaller APK), otherwise the universal one.
    Android { arm64: bool },
    Ios,
    /// Windows and macOS have no build in the releases yet.
    Other,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "android") {
            Platform::Android { arm64: cfg!(target_arch = "aarch64") }
        } else if cfg!(target_os = "ios") {
            Platform::Ios
        } else if cfg!(target_os = "linux") {
            Platform::Linux
        } else {
            Platform::Other
        }
    }

    /// Whether a release file is the one for this platform. The APKs carry the version
    /// (`Epiplan-1.1.0-arm64.apk`), the others do not.
    fn wants(self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        match self {
            Platform::Linux => name == "epiplan-linux-x86_64",
            Platform::Android { arm64: true } => name.starts_with("epiplan-") && name.ends_with("-arm64.apk"),
            Platform::Android { arm64: false } => name.starts_with("epiplan-") && name.ends_with("-universal.apk"),
            Platform::Ios => name == "epiplan-ios-unsigned.ipa",
            Platform::Other => false,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Platform::Linux => "linux",
            Platform::Android { .. } => "android",
            Platform::Ios => "ios",
            Platform::Other => "other",
        }
    }
}

/// A newer release, as the UI shows it. `url` and `sha256` stay on the Rust side (see `Offer`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub version: String,
    pub current: String,
    /// The release notes (Markdown).
    pub notes: String,
    /// The release page, for "see it on GitHub" and when an automatic install is not possible.
    pub page: String,
    pub platform: &'static str,
    /// The file for this platform is not in the release (yet): only the page can be offered.
    pub has_file: bool,
}

/// What the app keeps after a check, so that installing never trusts an address from the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub update: Update,
    pub url: Option<String>,
    pub sha256: Option<String>,
}

/// `1.2.3`, `v1.2.3` or `1.2.3-rc1` as numbers (a pre-release suffix is dropped).
fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Whether `latest` is strictly newer than `current`. An unreadable version is never "newer".
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// The offer in a `releases/latest` answer, if it is newer than `current`.
pub fn offer_from_release(release: &Value, current: &str, platform: Platform) -> Option<Offer> {
    if release.get("draft").and_then(Value::as_bool).unwrap_or(false)
        || release.get("prerelease").and_then(Value::as_bool).unwrap_or(false)
    {
        return None;
    }
    let tag = release.get("tag_name")?.as_str()?;
    if !is_newer(tag, current) {
        return None;
    }
    let asset = release
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|list| list.iter().find(|a| a.get("name").and_then(Value::as_str).is_some_and(|n| platform.wants(n))));
    let url = asset
        .and_then(|a| a.get("browser_download_url")?.as_str())
        .filter(|u| u.starts_with(DOWNLOAD_PREFIX))
        .map(str::to_string);
    let sha256 = asset
        .and_then(|a| a.get("digest")?.as_str())
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|d| d.to_ascii_lowercase());
    let page = release
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with(&format!("https://github.com/{REPO}/")))
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://github.com/{REPO}/releases/latest"));
    Some(Offer {
        update: Update {
            version: tag.trim_start_matches('v').to_string(),
            current: current.to_string(),
            notes: release.get("body").and_then(Value::as_str).unwrap_or("").trim().to_string(),
            page,
            platform: platform.name(),
            has_file: url.is_some(),
        },
        url,
        sha256,
    })
}

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("epiplan/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}

/// Asks GitHub for the latest release. `Ok(None)`: already up to date.
pub fn check(current: &str, platform: Platform) -> Result<Option<Offer>, String> {
    let response = http()?
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .map_err(|_| "Impossible de joindre GitHub.".to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None); // no release yet
    }
    if !response.status().is_success() {
        return Err(format!("GitHub a répondu {}.", response.status()));
    }
    let release: Value = response.json().map_err(|_| "Réponse de GitHub illisible.".to_string())?;
    Ok(offer_from_release(&release, current, platform))
}

/// Downloads the offer's file to `dest`, calling `progress(done, total)` (total 0 when unknown).
/// With `require_hash`, a file that does not match GitHub's SHA-256 (or has none) is refused and
/// removed.
pub fn download(offer: &Offer, dest: &Path, require_hash: bool, mut progress: impl FnMut(u64, u64)) -> Result<(), String> {
    let url = offer.url.as_deref().filter(|u| u.starts_with(DOWNLOAD_PREFIX)).ok_or("Pas de fichier pour cet appareil dans la release.")?;
    if require_hash && offer.sha256.is_none() {
        return Err("La release ne donne pas l'empreinte du fichier : installation refusée.".into());
    }
    let mut response = http()?.get(url).send().map_err(|_| "Téléchargement impossible.".to_string())?;
    if !response.status().is_success() {
        return Err(format!("Téléchargement refusé ({}).", response.status()));
    }
    let total = response.content_length().unwrap_or(0);
    let result = (|| -> Result<(), String> {
        let mut file = std::fs::File::create(dest).map_err(|e| format!("Écriture impossible : {e}"))?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        let mut done = 0u64;
        loop {
            let n = response.read(&mut buf).map_err(|_| "Téléchargement interrompu.".to_string())?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n]).map_err(|e| format!("Écriture impossible : {e}"))?;
            done += n as u64;
            progress(done, total);
        }
        file.flush().map_err(|e| e.to_string())?;
        if let Some(expected) = &offer.sha256 {
            let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if &got != expected {
                return Err("Le fichier téléchargé ne correspond pas à la release : installation refusée.".into());
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn release(tag: &str) -> Value {
        json!({
            "tag_name": tag,
            "body": "- Nouveautés\n",
            "draft": false,
            "prerelease": false,
            "html_url": format!("https://github.com/epiplan-app/epiplan/releases/tag/{tag}"),
            "assets": [
                { "name": "epiplan-linux-x86_64",
                  "browser_download_url": format!("https://github.com/epiplan-app/epiplan/releases/download/{tag}/epiplan-linux-x86_64"),
                  "digest": "sha256:ABCDEF" },
                { "name": "Epiplan-1.1.0-arm64.apk",
                  "browser_download_url": format!("https://github.com/epiplan-app/epiplan/releases/download/{tag}/Epiplan-1.1.0-arm64.apk") },
                { "name": "epiplan-ios-unsigned.ipa",
                  "browser_download_url": format!("https://github.com/epiplan-app/epiplan/releases/download/{tag}/epiplan-ios-unsigned.ipa") },
            ],
        })
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(is_newer("v1.1.0", "1.0.9"));
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(!is_newer("1.0.1", "1.0.1"));
        assert!(!is_newer("1.0.0", "1.0.1"));
        assert!(!is_newer("garbage", "1.0.0"));
        assert!(!is_newer("1.0.0.0", "0.9.0"));
    }

    #[test]
    fn offers_the_file_of_the_platform() {
        let offer = offer_from_release(&release("v1.1.0"), "1.0.1", Platform::Linux).unwrap();
        assert_eq!(offer.update.version, "1.1.0");
        assert_eq!(offer.update.platform, "linux");
        assert!(offer.update.has_file);
        assert_eq!(offer.sha256.as_deref(), Some("abcdef"));
        let apk = offer_from_release(&release("v1.1.0"), "1.0.1", Platform::Android { arm64: true }).unwrap();
        assert!(apk.url.unwrap().ends_with("Epiplan-1.1.0-arm64.apk"));
        assert_eq!(apk.sha256, None);
    }

    #[test]
    fn nothing_when_up_to_date_or_not_final() {
        assert!(offer_from_release(&release("v1.0.1"), "1.0.1", Platform::Linux).is_none());
        let mut draft = release("v1.1.0");
        draft["prerelease"] = json!(true);
        assert!(offer_from_release(&draft, "1.0.1", Platform::Linux).is_none());
    }

    #[test]
    fn a_missing_file_leaves_only_the_page() {
        // The universal APK is not in this release.
        let offer = offer_from_release(&release("v1.1.0"), "1.0.1", Platform::Android { arm64: false }).unwrap();
        assert!(!offer.update.has_file);
        assert!(offer.url.is_none());
        assert!(offer.update.page.ends_with("/releases/tag/v1.1.0"));
    }

    #[test]
    fn refuses_files_from_elsewhere() {
        let mut r = release("v1.1.0");
        r["assets"][0]["browser_download_url"] = json!("https://evil.example/epiplan-linux-x86_64");
        r["html_url"] = json!("https://evil.example/");
        let offer = offer_from_release(&r, "1.0.1", Platform::Linux).unwrap();
        assert!(offer.url.is_none());
        assert_eq!(offer.update.page, "https://github.com/epiplan-app/epiplan/releases/latest");
    }

    #[test]
    fn a_download_without_hash_is_refused_when_required() {
        let offer = offer_from_release(&release("v1.1.0"), "1.0.1", Platform::Android { arm64: true }).unwrap();
        let dest = std::env::temp_dir().join("epiplan-update-test-never-written");
        assert!(download(&offer, &dest, true, |_, _| {}).is_err());
        assert!(!dest.exists());
    }

    /// Against the real releases (network): `cargo test -p planning-core live -- --ignored`.
    #[test]
    #[ignore]
    fn live_release_has_a_file_for_each_platform() {
        for platform in [Platform::Linux, Platform::Android { arm64: true }, Platform::Android { arm64: false }, Platform::Ios] {
            let offer = check("0.0.1", platform).unwrap().expect("a release newer than 0.0.1");
            assert!(offer.update.has_file, "{platform:?}: no file in {}", offer.update.version);
        }
        // Download the smallest one and check it against GitHub's hash.
        let offer = check("0.0.1", Platform::Ios).unwrap().unwrap();
        let dest = std::env::temp_dir().join("epiplan-live-update-test.ipa");
        download(&offer, &dest, true, |_, _| {}).unwrap();
        assert!(std::fs::metadata(&dest).unwrap().len() > 1_000_000);
        std::fs::remove_file(dest).unwrap();
    }
}
