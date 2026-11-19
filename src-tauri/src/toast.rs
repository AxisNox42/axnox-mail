//! Windows toast for new mail. Clicking it opens the window (and the mail, when there is one).
use crate::ui;
use axnox_mail::model::{Account, MsgHeader};
use serde_json::json;
use tauri::{AppHandle, Emitter};
use tauri_winrt_notification::Toast;

/// The installer registers the app's AUMID (= identifier); a dev build borrows PowerShell's.
fn app_id() -> &'static str {
    if cfg!(debug_assertions) { Toast::POWERSHELL_APP_ID } else { "com.axnox.mail" }
}

pub fn summary(items: &[(String, MsgHeader)], accounts: &[Account]) -> (String, String) {
    if let [(_, h)] = items {
        return (h.from_name.clone(), h.subject.clone());
    }
    let mut parts: Vec<(String, usize)> = Vec::new();
    for (id, _) in items {
        let name = accounts.iter().find(|a| &a.id == id).map(|a| a.name.clone()).unwrap_or_default();
        match parts.iter_mut().find(|(n, _)| *n == name) {
            Some(p) => p.1 += 1,
            None => parts.push((name, 1)),
        }
    }
    let body = parts.iter().map(|(n, c)| format!("{n} {c}")).collect::<Vec<_>>().join(" · ");
    (format!("새 메일 {}통", items.len()), body)
}

pub fn show(app: &AppHandle, items: &[(String, MsgHeader)], accounts: &[Account]) {
    let (title, body) = summary(items, accounts);
    let target = match items {
        [(id, h)] => json!({ "accountId": id, "uid": h.uid }),
        _ => json!({}),
    };
    let handle = app.clone();
    let _ = Toast::new(app_id())
        .title(&title)
        .text1(&body)
        .on_activated(move |_| {
            let target = target.clone();
            ui::show_main_then(&handle, Some(Box::new(move |app| {
                let _ = app.emit("open-message", target);
            })));
            Ok(())
        })
        .show();
}
