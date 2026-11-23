//! `accounts.json` and `settings.json`. Passwords never live here (see `secret.rs`).
use crate::model::{Account, Settings};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io;
use std::path::Path;

fn read_parse<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn bak(path: &Path) -> std::path::PathBuf {
    path.with_extension("json.bak")
}

/// The file, else its `.bak`, else the default. An unreadable file is kept aside as
/// `name.corrupt-<time>.json` (never deleted) so a later save can't silently replace the only copy.
fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    if let Some(v) = read_parse(path) {
        return v;
    }
    if path.exists() {
        let ts = chrono::Utc::now().timestamp();
        let _ = std::fs::copy(path, path.with_extension(format!("corrupt-{ts}.json")));
    }
    read_parse(&bak(path)).unwrap_or_default()
}

/// Keeps the previous good file as `.bak`, writes a temp file, then renames it over the target so
/// a crash never leaves half a file.
pub fn write_atomic<T: Serialize + ?Sized>(path: &Path, v: &T) -> io::Result<()> {
    if read_parse::<serde_json::Value>(path).is_some() {
        let _ = std::fs::copy(path, bak(path));
    }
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
