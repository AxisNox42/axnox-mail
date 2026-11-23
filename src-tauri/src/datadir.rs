//! Where the app keeps its data: `%APPDATA%\<product name>` (e.g. `AxNox Mail`), apart from the
//! install. The uninstaller's "앱 데이터 삭제" option removes only `%APPDATA%\<identifier>` and
//! `%LOCALAPPDATA%\<identifier>`, so data here survives uninstalling and reinstalling the app.
//!
//! Data in the old `<identifier>` folder is copied over once, on the first start of this version.
//! The old folder is left as it was, as a fallback copy. Same file in every AxNox Tauri app.
use std::io;
use std::path::{Path, PathBuf};
use tauri::Manager;

/// Webview cache and window position stay with the identifier folder; they are not user data.
const SKIP: [&str; 2] = ["EBWebView", ".window-state.json"];

pub fn resolve<R: tauri::Runtime>(app: &tauri::AppHandle<R>, product: &str) -> Result<PathBuf, String> {
    let roaming = app.path().data_dir().map_err(|e| format!("데이터 폴더를 찾지 못했습니다: {e}"))?;
    let dir = roaming.join(product);
    if let Ok(old) = app.path().app_data_dir() {
        migrate(&old, &dir).map_err(|e| format!("이전 데이터를 옮기지 못했습니다 ({}): {e}", old.display()))?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("데이터 폴더를 만들지 못했습니다: {e}"))?;
    Ok(dir)
}

/// Copies `old` into `new` when `new` does not exist yet. Copies into `new.migrating` first and
/// renames at the end, so an interrupted copy is redone next time instead of being taken as done.
pub fn migrate(old: &Path, new: &Path) -> io::Result<()> {
    if new.exists() || !old.is_dir() || old == new {
        return Ok(());
    }
    let mut tmp = new.as_os_str().to_owned();
    tmp.push(".migrating");
    let tmp = PathBuf::from(tmp);
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    copy_tree(old, &tmp)?;
    std::fs::rename(&tmp, new)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if SKIP.iter().any(|s| name.eq_ignore_ascii_case(s)) {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::migrate;

    #[test]
    fn copies_old_data_once_and_skips_webview_cache() {
        let root = std::env::temp_dir().join(format!("axnox-datadir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old, new) = (root.join("com.axnox.x"), root.join("AxNox X"));
        std::fs::create_dir_all(old.join("entries")).unwrap();
        std::fs::create_dir_all(old.join("EBWebView/Default")).unwrap();
        std::fs::write(old.join("settings.json"), b"{\"a\":1}").unwrap();
        std::fs::write(old.join("entries/one.json"), b"1").unwrap();
        std::fs::write(old.join(".window-state.json"), b"{}").unwrap();

        migrate(&old, &new).unwrap();
        assert_eq!(std::fs::read(new.join("settings.json")).unwrap(), b"{\"a\":1}");
        assert_eq!(std::fs::read(new.join("entries/one.json")).unwrap(), b"1");
        assert!(!new.join("EBWebView").exists() && !new.join(".window-state.json").exists());
        assert!(old.join("settings.json").exists(), "old folder is left as a fallback");

        // Later starts never copy again (new data must not be replaced by old data).
        std::fs::write(new.join("settings.json"), b"{\"a\":2}").unwrap();
        migrate(&old, &new).unwrap();
        assert_eq!(std::fs::read(new.join("settings.json")).unwrap(), b"{\"a\":2}");

        // A half-finished copy from an interrupted start is redone, not trusted.
        let (old2, new2) = (root.join("com.axnox.y"), root.join("AxNox Y"));
        std::fs::create_dir_all(&old2).unwrap();
        std::fs::write(old2.join("data.json"), b"ok").unwrap();
        std::fs::create_dir_all(root.join("AxNox Y.migrating")).unwrap();
        std::fs::write(root.join("AxNox Y.migrating/partial"), b"x").unwrap();
        migrate(&old2, &new2).unwrap();
        assert!(new2.join("data.json").exists() && !new2.join("partial").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
