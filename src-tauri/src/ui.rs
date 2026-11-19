//! Tray and main window. The window is created on demand and discarded on close (tray resident).
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const BG: Color = Color(12, 12, 16, 255);

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "열기", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", "지금 확인", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &check, &quit])?;
    TrayIconBuilder::with_id("tray")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("AxNox Mail")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show_main(app),
            "check" => app.state::<crate::AppState>().wake.ring(),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn set_tray_unread(app: &AppHandle, unread: u32) {
    if let Some(t) = app.tray_by_id("tray") {
        let tip = if unread == 0 { "AxNox Mail".to_string() } else { format!("AxNox Mail · 안 읽은 메일 {unread}통") };
        let _ = t.set_tooltip(Some(tip));
    }
}

pub fn main_focused(app: &AppHandle) -> bool {
    app.get_webview_window("main").map(|w| w.is_focused().unwrap_or(false) && w.is_visible().unwrap_or(false)).unwrap_or(false)
}

/// Shows (or creates) the main window; `then` runs once it exists (used to deliver `open-message`).
pub fn show_main_then(app: &AppHandle, then: Option<Box<dyn FnOnce(&AppHandle) + Send>>) {
    let app = app.clone();
    // Window creation must not block the main thread.
    std::thread::spawn(move || {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        } else {
            let _ = WebviewWindowBuilder::new(&app, "main", WebviewUrl::App("index.html".into()))
                .title("AxNox Mail")
                .inner_size(1100.0, 720.0)
                .min_inner_size(420.0, 520.0)
                .decorations(false)
                .background_color(BG)
                .center()
                .build();
            // Give a fresh webview time to load and register its listeners.
            if then.is_some() {
                std::thread::sleep(std::time::Duration::from_millis(1200));
            }
        }
        if let Some(f) = then {
            f(&app);
        }
    });
}

pub fn show_main(app: &AppHandle) {
    show_main_then(app, None);
}
