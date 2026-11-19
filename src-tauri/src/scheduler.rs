//! Background check loop: once at start, then every `interval_min`. `Wake::ring` checks now.
use crate::{toast, ui};
use axnox_mail::service::{Service, notify_filter};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const PREFETCH_PER_ACCOUNT: u32 = 30;

#[derive(Clone, Default)]
pub struct Wake(Arc<(Mutex<bool>, Condvar)>);

impl Wake {
    pub fn ring(&self) {
        let (m, cv) = &*self.0;
        *m.lock().unwrap_or_else(|p| p.into_inner()) = true;
        cv.notify_all();
    }

    /// Sleeps up to `d`, returning early when rung.
    fn wait(&self, d: Duration) {
        let (m, cv) = &*self.0;
        let g = m.lock().unwrap_or_else(|p| p.into_inner());
        let (mut g, _) = cv.wait_timeout_while(g, d, |rung| !*rung).unwrap_or_else(|p| p.into_inner());
        *g = false;
    }
}

pub fn start(app: AppHandle, svc: Arc<Service>, wake: Wake) {
    std::thread::spawn(move || loop {
        let now = chrono::Utc::now().timestamp();
        let _ = app.emit("check-started", ());
        let report = svc.check_all_with(now, &|v| {
            let _ = app.emit("sync-status", v);
        });
        let _ = app.emit("mail-updated", ());
        ui::set_tray_unread(&app, svc.store().unread_counts().values().sum());

        let toasts = notify_filter(&report, &svc.account_list(), &svc.settings(), svc.store());
        if !toasts.is_empty() && !ui::main_focused(&app) {
            toast::show(&app, &toasts, &svc.account_list());
        }
        // Pre-download recent bodies (pooled connections are still open) so mail opens instantly.
        svc.prefetch_bodies(PREFETCH_PER_ACCOUNT);
        let minutes = svc.settings().interval_min.max(1) as u64;
        wake.wait(Duration::from_secs(minutes * 60));
    });
}
