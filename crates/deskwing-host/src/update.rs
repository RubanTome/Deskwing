//! Finds new versions on GitHub, and installs them.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{bail, ensure, Context};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

const LATEST: &str = "https://api.github.com/repos/RubanTome/Deskwing/releases/latest";
const DOWNLOADS: &str = "https://github.com/RubanTome/Deskwing/releases/download/";
const INSTALLER: &str = "Deskwing-Setup.exe";
/// In development builds, address used instead of GitHub.
const FEED_VARIABLE: &str = "DESKWING_RELEASES";
const TIMEOUT: Duration = Duration::from_secs(300);
const MAX_SIZE: u64 = 200 * 1024 * 1024;

/// A version newer than this one.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub version: String,
    url: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// `sha256:` then the hash, computed by GitHub.
    digest: Option<String>,
}

fn test_feed() -> Option<String> {
    std::env::var(FEED_VARIABLE)
        .ok()
        .filter(|_| cfg!(debug_assertions))
}

fn get(url: &str) -> anyhow::Result<Vec<u8>> {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent: Agent = Agent::config_builder()
        .tls_config(tls)
        .https_only(test_feed().is_none())
        .timeout_global(Some(TIMEOUT))
        .user_agent("Deskwing")
        .build()
        .into();
    let mut response = agent.get(url).call()?;
    Ok(response
        .body_mut()
        .with_config()
        .limit(MAX_SIZE)
        .read_to_vec()?)
}

/// Asks GitHub for the latest version. `None` when this one is up to date.
pub fn check() -> anyhow::Result<Option<Update>> {
    let feed = test_feed();
    let release = serde_json::from_slice(&get(feed.as_deref().unwrap_or(LATEST))?)?;
    let update = newer(release, env!("CARGO_PKG_VERSION"))?;
    if let (Some(update), None) = (&update, &feed) {
        ensure!(update.url.starts_with(DOWNLOADS), "adresse inattendue");
    }
    Ok(update)
}

fn newer(release: Release, current: &str) -> anyhow::Result<Option<Update>> {
    let version = release.tag_name.trim_start_matches('v');
    let latest = parse(version).context("numéro de version illisible")?;
    if Some(latest) <= parse(current) {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == INSTALLER)
        .context("installateur absent de la version")?;
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .context("empreinte de l'installateur absente")?
        .to_lowercase();
    Ok(Some(Update {
        version: version.to_owned(),
        url: asset.browser_download_url,
        sha256,
    }))
}

fn parse(version: &str) -> Option<[u32; 3]> {
    let parts: Result<Vec<u32>, _> = version.split('.').map(str::parse).collect();
    parts.ok()?.try_into().ok()
}

impl Update {
    /// Downloads and runs the installer, which closes this program and starts
    /// the new version. So this only returns when nothing was installed.
    pub fn install(&self) -> anyhow::Result<()> {
        let folder =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").context("dossier introuvable")?)
                .join("Deskwing");
        let path = folder.join(INSTALLER);
        let bytes = get(&self.url).context("téléchargement impossible")?;
        fs::create_dir_all(&folder)?;
        fs::write(&path, bytes)?;
        let _guard = self.verify(&path)?;
        let status = Command::new(&path)
            .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/UPDATE"])
            .status()
            .context("installateur impossible à lancer")?;
        bail!("mise à jour annulée ({status})")
    }

    /// The returned file keeps others from replacing the installer between its
    /// verification and its start with administrator rights.
    fn verify(&self, path: &Path) -> anyhow::Result<File> {
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(path)?;
        let mut hasher = Sha256::new();
        io::copy(&mut file, &mut hasher)?;
        let actual: String = hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        ensure!(actual == self.sha256, "fichier téléchargé endommagé");
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, name: &str, digest: Option<&str>) -> Release {
        Release {
            tag_name: tag.into(),
            assets: vec![Asset {
                name: name.into(),
                browser_download_url: "https://example.com".into(),
                digest: digest.map(Into::into),
            }],
        }
    }

    #[test]
    fn only_offers_newer_versions() {
        let version = |tag| {
            newer(release(tag, INSTALLER, Some("sha256:AB")), "0.9.1")
                .unwrap()
                .map(|update| update.version)
        };
        assert_eq!(version("v0.9.0"), None);
        assert_eq!(version("v0.9.1"), None);
        assert_eq!(version("v0.10.0"), Some("0.10.0".into()));
    }

    #[test]
    fn refuses_a_release_that_cannot_be_verified() {
        assert!(newer(release("v1.0.0", INSTALLER, None), "0.9.1").is_err());
        assert!(newer(release("v1.0.0", "other.exe", Some("sha256:ab")), "0.9.1").is_err());
        assert!(newer(release("latest", INSTALLER, Some("sha256:ab")), "0.9.1").is_err());
    }

    #[test]
    fn refuses_a_damaged_installer() {
        let path = std::env::temp_dir().join(format!("deskwing-test-{}", std::process::id()));
        fs::write(&path, "abc").unwrap();
        let mut update = Update {
            version: String::new(),
            url: String::new(),
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert!(update.verify(&path).is_ok());
        update.sha256 = "00".into();
        assert!(update.verify(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}
