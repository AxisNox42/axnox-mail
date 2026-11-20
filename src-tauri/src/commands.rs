//! Tauri commands. Network-touching ones run on a blocking worker so the UI never freezes.
use crate::AppState;
use axnox_mail::model::*;
use axnox_mail::parse::Body;
use axnox_mail::service::{AccountView, Service};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

async fn blocking<T: Send + 'static>(svc: Arc<Service>, f: impl FnOnce(&Service) -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(move || f(&svc)).await.map_err(|e| format!("작업 실패: {e}"))?
}

fn changed(app: &AppHandle) {
    let _ = app.emit("mail-updated", ());
}

#[tauri::command]
pub fn list_accounts(st: State<AppState>) -> Vec<AccountView> {
    st.svc.accounts()
}

#[tauri::command]
pub async fn add_account(app: AppHandle, st: State<'_, AppState>, provider: Provider, email: String, password: String, name: String, color: String) -> Result<Account> {
    let a = blocking(st.svc.clone(), move |s| s.add_account(provider, &email, &password, &name, &color)).await?;
    st.wake.ring();
    changed(&app);
    Ok(a)
}

#[tauri::command]
pub async fn update_account(
    app: AppHandle,
    st: State<'_, AppState>,
    id: String,
    name: String,
    color: String,
    notify: bool,
    password: Option<String>,
) -> Result<Account> {
    let had_pw = password.as_deref().map(|p| !p.trim().is_empty()).unwrap_or(false);
    let a = blocking(st.svc.clone(), move |s| s.update_account(&id, &name, &color, notify, password.as_deref())).await?;
    if had_pw {
        st.wake.ring();
    }
    changed(&app);
    Ok(a)
}

#[tauri::command]
pub fn remove_account(app: AppHandle, st: State<AppState>, id: String) -> Result<()> {
    st.svc.remove_account(&id)?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn test_connection(st: State<'_, AppState>, provider: Provider, email: String, password: String) -> Result<()> {
    blocking(st.svc.clone(), move |s| s.test_connection(provider, &email, &password)).await
}

#[tauri::command]
pub fn list_messages(
    st: State<AppState>,
    account_id: Option<String>,
    filter: Filter,
    query: Option<String>,
    from_addr: Option<String>,
    offset: Option<u32>,
) -> Vec<MsgRow> {
    st.svc.store().list(&ListQuery { account_id, filter, query, from_addr, offset: offset.unwrap_or(0), limit: 100 })
}

#[tauri::command]
pub async fn get_message(app: AppHandle, st: State<'_, AppState>, account_id: String, uid: u32) -> Result<Body> {
    // Cached (prefetched) body: show it now, mark it read on the server in the background.
    if let Some(b) = st.svc.cached_body(&account_id, uid) {
        let unseen = st.svc.store().header(&account_id, uid).map(|h| !h.seen).unwrap_or(false);
        if unseen {
            let _ = st.svc.store().set_seen(&account_id, &[uid], true);
            let svc = st.svc.clone();
            let app2 = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if svc.set_seen(&[(account_id.clone(), uid)], true).is_err() {
                    let _ = svc.store().set_seen(&account_id, &[uid], false);
                }
                changed(&app2);
            });
        }
        changed(&app);
        return Ok(b);
    }
    let b = blocking(st.svc.clone(), move |s| s.message(&account_id, uid)).await?;
    changed(&app);
    Ok(b)
}

#[tauri::command]
pub async fn set_seen(app: AppHandle, st: State<'_, AppState>, ids: Vec<(String, u32)>, seen: bool) -> Result<()> {
    let r = blocking(st.svc.clone(), move |s| s.set_seen(&ids, seen)).await;
    changed(&app);
    r
}

#[tauri::command]
pub async fn delete_messages(app: AppHandle, st: State<'_, AppState>, ids: Vec<(String, u32)>) -> Result<()> {
    let r = blocking(st.svc.clone(), move |s| s.delete(&ids)).await;
    changed(&app);
    r
}

#[tauri::command]
pub fn check_now(st: State<AppState>) {
    st.wake.ring();
}

#[tauri::command]
pub fn list_contacts(st: State<AppState>, query: Option<String>) -> Vec<Contact> {
    st.svc.store().contacts(query.as_deref())
}

#[tauri::command]
pub fn save_contact(app: AppHandle, st: State<AppState>, id: Option<i64>, name: String, email: String, memo: String) -> Result<Contact> {
    let c = st.svc.store().save_contact(id, &name, &email, &memo)?;
    changed(&app);
    Ok(c)
}

#[tauri::command]
pub fn delete_contact(app: AppHandle, st: State<AppState>, id: i64) -> Result<()> {
    st.svc.store().delete_contact(id)?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn get_settings(st: State<AppState>) -> Settings {
    st.svc.settings()
}

#[tauri::command]
pub fn save_settings(app: AppHandle, st: State<AppState>, settings: Settings) -> Result<Settings> {
    let auto = app.autolaunch();
    let r = if settings.autostart { auto.enable() } else { auto.disable() };
    if let Err(e) = r {
        // Disabling something that was never enabled is fine.
        if settings.autostart {
            return Err(format!("자동 시작을 설정하지 못했습니다: {e}"));
        }
    }
    let interval_changed = st.svc.settings().interval_min != settings.interval_min;
    st.svc.save_settings(settings)?;
    crate::ui::apply_zoom(&app, st.svc.settings().zoom);
    if interval_changed {
        st.wake.ring();
    }
    Ok(st.svc.settings())
}

/// Installed font families, for the font picker in settings.
#[tauri::command]
pub async fn list_fonts() -> Result<Vec<crate::fonts::FontFamily>> {
    tauri::async_runtime::spawn_blocking(crate::fonts::list).await.map_err(|e| format!("작업 실패: {e}"))?
}

fn webmail_url(a: &Account) -> String {
    match a.provider {
        Provider::Gmail => format!("https://mail.google.com/mail/u/?authuser={}", a.email),
        Provider::Naver => "https://mail.naver.com/".into(),
    }
}

#[tauri::command]
pub fn open_webmail(app: AppHandle, st: State<AppState>, account_id: String) -> Result<()> {
    let a = st.svc.account_list().into_iter().find(|a| a.id == account_id).ok_or("계정을 찾을 수 없습니다")?;
    app.opener().open_url(webmail_url(&a), None::<&str>).map_err(|e| e.to_string())
}

/// Only fixed help links and http(s) links clicked inside a mail body.
#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> Result<()> {
    if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:")) {
        return Err("열 수 없는 주소입니다".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn take_warnings(st: State<AppState>) -> Vec<String> {
    std::mem::take(&mut *st.warnings.lock().unwrap_or_else(|p| p.into_inner()))
}
