mod commands;
mod datadir;
mod fonts;
mod scheduler;
mod toast;
mod ui;

use axnox_mail::imap_client;
use axnox_mail::secret::KeyringSecrets;
use axnox_mail::service::Service;
use axnox_mail::store::Store;
use std::sync::Arc;
use tauri::{Manager, RunEvent};

pub struct AppState {
    pub svc: Arc<Service>,
    pub wake: scheduler::Wake,
    pub warnings: std::sync::Mutex<Vec<String>>,
}

pub const HIDDEN_ARG: &str = "--hidden";

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| ui::show_main(app)))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_autostart::Builder::new().args([HIDDEN_ARG]).build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = datadir::resolve(app.handle(), "AxNox Mail")?;
            std::fs::create_dir_all(&dir)?;
            let mut warnings = Vec::new();
            let store = match Store::open(&dir.join("mail.db")) {
                Ok(s) => s,
                Err(e) => {
                    warnings.push(format!("메일 캐시를 열지 못해 임시 저장소를 씁니다: {e}"));
                    Store::open_memory().map_err(|e| e.to_string())?
                }
            };
            let svc = Arc::new(Service::new(dir, store, Box::new(KeyringSecrets), Box::new(imap_client::connect)));
            let wake = scheduler::Wake::default();
            app.manage(AppState { svc: svc.clone(), wake: wake.clone(), warnings: std::sync::Mutex::new(warnings) });
            ui::setup_tray(app.handle())?;
            scheduler::start(app.handle().clone(), svc, wake);
            if !std::env::args().any(|a| a == HIDDEN_ARG) {
                ui::show_main(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_accounts,
            commands::add_account,
            commands::update_account,
            commands::remove_account,
            commands::test_connection,
            commands::list_messages,
            commands::get_message,
            commands::set_seen,
            commands::delete_messages,
            commands::check_now,
            commands::list_contacts,
            commands::save_contact,
            commands::delete_contact,
            commands::get_settings,
            commands::save_settings,
            commands::open_webmail,
            commands::open_link,
            commands::take_warnings,
            commands::list_fonts,
        ])
        .build(tauri::generate_context!())
        .expect("error while building AxNox Mail");

    app.run(|_app, event| match event {
        // Closing every window keeps the app in the tray; the tray's 종료 calls exit(0).
        RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        // macOS: clicking the Dock icon brings the window back.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => ui::show_main(_app),
        _ => {}
    });
}
