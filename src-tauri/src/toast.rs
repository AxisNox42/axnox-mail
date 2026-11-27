//! New-mail notification (Windows toast / macOS notification). Clicking it opens the window (and
//! the mail, when there is one).
use crate::ui;
use axnox_mail::model::{Account, MsgHeader};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter};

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

/// Opens the window, then the mail `target` points at (empty: just the window).
#[allow(dead_code)]
fn open_target(app: &AppHandle, target: Value) {
    ui::show_main_then(app, Some(Box::new(move |app| {
        let _ = app.emit("open-message", target);
    })));
}

pub fn show(app: &AppHandle, items: &[(String, MsgHeader)], accounts: &[Account]) {
    let (title, body) = summary(items, accounts);
    let target = match items {
        [(id, h)] => json!({ "accountId": id, "uid": h.uid }),
        _ => json!({}),
    };
    notify(app.clone(), title, body, target);
}

#[cfg(windows)]
fn notify(app: AppHandle, title: String, body: String, target: Value) {
    use tauri_winrt_notification::Toast;
    // The installer registers the app's AUMID (= identifier); a dev build borrows PowerShell's.
    let id = if cfg!(debug_assertions) { Toast::POWERSHELL_APP_ID } else { "com.axnox.mail" };
    let _ = Toast::new(id)
        .title(&title)
        .text1(&body)
        .on_activated(move |_| {
            open_target(&app, target.clone());
            Ok(())
        })
        .show();
}

/// macOS: waits for the click on its own thread, so each notification keeps its own target.
#[cfg(target_os = "macos")]
fn notify(app: AppHandle, title: String, body: String, target: Value) {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let bundle = if cfg!(debug_assertions) { "com.apple.Terminal" } else { "com.axnox.mail" };
        let _ = mac_notification_sys::set_application(bundle);
    });
    std::thread::spawn(move || {
        let resp = mac_notification_sys::Notification::new().title(&title).message(&body).wait_for_click(true).send();
        if let Ok(mac_notification_sys::NotificationResponse::Click) = resp {
            open_target(&app, target);
        }
    });
}

#[cfg(not(any(windows, target_os = "macos")))]
fn notify(_app: AppHandle, _title: String, _body: String, _target: Value) {}
