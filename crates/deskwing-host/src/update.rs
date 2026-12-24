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
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CLASSES_ROOT, RRF_RT_REG_SZ};

const LATEST: &str = "https://api.github.com/repos/RubanTome/Deskwing/releases/latest";
const DOWNLOADS: &str = "https://github.com/RubanTome/Deskwing/releases/download/";
const INSTALLER: &str = "Deskwing-Setup.exe";
const IPAD_APP: &str = "Deskwing.ipa";
/// Command Windows runs for `sideloadly:` links.
const SIDELOADLY_KEY: PCWSTR = w!("sideloadly\\shell\\open\\command");
/// In development builds, address used instead of GitHub.
const FEED_VARIABLE: &str = "DESKWING_RELEASES";
const TIMEOUT: Duration = Duration::from_secs(300);
const MAX_SIZE: u64 = 200 * 1024 * 1024;

/// A version of one of the two apps, ready to be downloaded.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub version: String,
    file: &'static str,
    url: String,
    sha256: String,
}

/// What the latest release offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Latest {
    /// Only when it is newer than this program.
    pub pc: Option<Update>,
    /// Whatever its version. Missing while GitHub is still building it.
    pub ipad: Option<Update>,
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
pub fn check() -> anyhow::Result<Latest> {
    let feed = test_feed();
    let release = serde_json::from_slice(&get(feed.as_deref().unwrap_or(LATEST))?)?;
    let latest = read(release, env!("CARGO_PKG_VERSION"))?;
    if feed.is_none() {
        for update in latest.pc.iter().chain(&latest.ipad) {
            ensure!(update.url.starts_with(DOWNLOADS), "adresse inattendue");
        }
    }
    Ok(latest)
}

fn read(release: Release, current: &str) -> anyhow::Result<Latest> {
    let version = release.tag_name.trim_start_matches('v');
    parse(version).context("numéro de version illisible")?;
    let find = |file: &'static str| {
        let asset = release.assets.iter().find(|asset| asset.name == file);
        let asset = asset.with_context(|| format!("{file} absent de la version"))?;
        let digest = asset.digest.as_deref();
        anyhow::Ok(Update {
            version: version.to_owned(),
            file,
            url: asset.browser_download_url.clone(),
            sha256: digest
                .and_then(|digest| digest.strip_prefix("sha256:"))
                .with_context(|| format!("empreinte de {file} absente"))?
                .to_lowercase(),
        })
    };
    Ok(Latest {
        pc: is_newer(version, current)
            .then(|| find(INSTALLER))
            .transpose()?,
        ipad: find(IPAD_APP).ok(),
    })
}

/// A version that cannot be read is older than any other.
pub fn is_newer(version: &str, than: &str) -> bool {
    parse(version) > parse(than)
}

fn parse(version: &str) -> Option<[u32; 3]> {
    let parts: Result<Vec<u32>, _> = version.split('.').map(str::parse).collect();
    parts.ok()?.try_into().ok()
}

impl Update {
    /// Runs the installer, which closes this program and starts the new
    /// version. So this only returns when nothing was installed.
    pub fn install(&self) -> anyhow::Result<()> {
        let (path, _guard) = self.download()?;
        let status = Command::new(&path)
            .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/UPDATE"])
            .status()
            .context("installateur impossible à lancer")?;
        bail!("mise à jour annulée ({status})")
    }

    /// Opens the iPad app in Sideloadly, which signs it for its owner: iPadOS
    /// refuses anything else.
    pub fn open_in_sideloadly(&self) -> anyhow::Result<()> {
        let program = sideloadly().context("Sideloadly n'est pas installé")?;
        let (path, _guard) = self.download()?;
        Command::new(program)
            .arg(path)
            .spawn()
            .context("Sideloadly impossible à lancer")?;
        Ok(())
    }

    fn download(&self) -> anyhow::Result<(PathBuf, File)> {
        let folder =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").context("dossier introuvable")?)
                .join("Deskwing");
        let path = folder.join(self.file);
        let bytes = get(&self.url).context("téléchargement impossible")?;
        fs::create_dir_all(&folder)?;
        fs::write(&path, bytes)?;
        let guard = self.verify(&path)?;
        Ok((path, guard))
    }

    /// The returned file keeps others from replacing the download between its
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

/// Where Sideloadly is installed, if it is.
pub fn sideloadly() -> Option<PathBuf> {
    let mut command = [0u16; 1024];
    let mut size = size_of_val(&command) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            SIDELOADLY_KEY,
            None,
            RRF_RT_REG_SZ,
            None,
            Some(command.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let length = command.iter().position(|&unit| unit == 0)?;
    program(&String::from_utf16_lossy(&command[..length])).filter(|path| path.is_file())
}

/// The program of a command such as `"C:\folder\app.exe" "%1"`.
fn program(command: &str) -> Option<PathBuf> {
    let path = match command.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => command.split(' ').next(),
    };
    path.filter(|path| !path.is_empty()).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, files: &[(&str, Option<&str>)]) -> Release {
        Release {
            tag_name: tag.into(),
            assets: files
                .iter()
                .map(|(name, digest)| Asset {
                    name: (*name).into(),
                    browser_download_url: "https://example.com".into(),
                    digest: digest.map(Into::into),
                })
                .collect(),
        }
    }

    #[test]
    fn only_offers_newer_versions() {
        let version = |tag| {
            read(release(tag, &[(INSTALLER, Some("sha256:AB"))]), "0.9.1")
                .unwrap()
                .pc
                .map(|update| update.version)
        };
        assert_eq!(version("v0.9.0"), None);
        assert_eq!(version("v0.9.1"), None);
        assert_eq!(version("v0.10.0"), Some("0.10.0".into()));
        assert!(is_newer("0.3.0", "0"));
        assert!(!is_newer("0.3.0", "0.3.0"));
    }

    #[test]
    fn refuses_a_release_that_cannot_be_verified() {
        let read = |tag, files: &[_]| read(release(tag, files), "0.9.1");
        assert!(read("v1.0.0", &[(INSTALLER, None)]).is_err());
        assert!(read("v1.0.0", &[("other.exe", Some("sha256:ab"))]).is_err());
        assert!(read("latest", &[(INSTALLER, Some("sha256:ab"))]).is_err());
    }

    #[test]
    fn the_ipad_app_may_come_later() {
        let pc = (INSTALLER, Some("sha256:ab"));
        let read = |files: &[_]| read(release("v1.0.0", files), "1.0.0").unwrap().ipad;
        assert_eq!(read(&[pc]), None);
        assert_eq!(read(&[pc, (IPAD_APP, None)]), None);
        assert!(read(&[pc, (IPAD_APP, Some("sha256:ab"))]).is_some());
    }

    #[test]
    fn finds_the_program_of_a_command() {
        let path = |command| program(command).map(|path| path.display().to_string());
        assert_eq!(path(r#""C:\a b\c.exe" "%1""#).unwrap(), r"C:\a b\c.exe");
        assert_eq!(path(r"C:\c.exe %1").unwrap(), r"C:\c.exe");
        assert_eq!(path(""), None);
    }

    #[test]
    fn refuses_a_damaged_installer() {
        let path = std::env::temp_dir().join(format!("deskwing-test-{}", std::process::id()));
        fs::write(&path, "abc").unwrap();
        let mut update = Update {
            version: String::new(),
            file: INSTALLER,
            url: String::new(),
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert!(update.verify(&path).is_ok());
        update.sha256 = "00".into();
        assert!(update.verify(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}
