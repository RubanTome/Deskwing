//! What Deskwing remembers from one run to the next.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::display::Mode;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Light,
    #[default]
    Balanced,
    Sharp,
}

impl Quality {
    /// Frames per second, and bits per second.
    pub fn values(self) -> (u32, u32) {
        match self {
            Self::Light => (30, 15_000_000),
            Self::Balanced => (60, 30_000_000),
            Self::Sharp => (60, 60_000_000),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub quality: Quality,
    /// Size of the iPad the virtual screen was prepared for.
    pub ipad_size: Option<(u32, u32)>,
    /// Modes already prepared for that size. Afterwards, Windows remembers by
    /// itself what the person chooses in each of them.
    pub prepared: Vec<Mode>,
}

static LOCK: Mutex<()> = Mutex::new(());

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Deskwing/config.json"))
}

pub fn load() -> Config {
    path()
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Failing to save only means asking or preparing again next time.
pub fn update(change: impl FnOnce(&mut Config)) {
    let _guard = LOCK.lock().unwrap();
    let mut config = load();
    change(&mut config);
    if let (Some(path), Ok(json)) = (path(), serde_json::to_vec_pretty(&config)) {
        let _ = path.parent().map(fs::create_dir_all);
        if let Err(error) = fs::write(path, json) {
            eprintln!("Réglages impossibles à enregistrer : {error}");
        }
    }
}
