//! `accounts.json` and `settings.json`. Passwords never live here (see `secret.rs`).
use crate::model::{Account, Settings};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io;
use std::path::Path;

fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Write to a temp file, then rename over the target so a crash never leaves half a file.
pub fn write_atomic<T: Serialize + ?Sized>(path: &Path, v: &T) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    std::fs::rename(&tmp, path)
}

pub fn load_accounts(dir: &Path) -> Vec<Account> {
    load(&dir.join("accounts.json"))
}

pub fn save_accounts(dir: &Path, a: &[Account]) -> io::Result<()> {
    write_atomic(&dir.join("accounts.json"), a)
}

pub fn load_settings(dir: &Path) -> Settings {
    load(&dir.join("settings.json"))
}

pub fn save_settings(dir: &Path, s: &Settings) -> io::Result<()> {
    write_atomic(&dir.join("settings.json"), s)
}
