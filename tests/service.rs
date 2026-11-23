use axnox_mail::imap_client::MailServer;
use axnox_mail::model::*;
use axnox_mail::secret::Secrets;
use axnox_mail::service::{Connector, Service, notify_filter};
use axnox_mail::store::Store;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const NOW: i64 = 1_795_000_000;

/// Shared mailboxes keyed by email: (uidvalidity, uid -> (seen, raw)).
type Boxes = Arc<Mutex<HashMap<String, BTreeMap<u32, (bool, Vec<u8>)>>>>;

fn raw(from: &str, subject: &str) -> Vec<u8> {
    let d = chrono::DateTime::from_timestamp(NOW, 0).unwrap().to_rfc2822();
    format!("From: {from}\r\nSubject: {subject}\r\nDate: {d}\r\n\r\nbody").into_bytes()
}

struct Fake {
    email: String,
    boxes: Boxes,
    /// Bumping the shared generation "drops" every open connection (like an idle server timeout).
    generation: Arc<AtomicUsize>,
    my_gen: usize,
}

impl Fake {
    fn alive(&self) -> Result<()> {
        if self.generation.load(Ordering::SeqCst) == self.my_gen { Ok(()) } else { Err("연결 실패: 서버가 연결을 끊었습니다".into()) }
    }
}

impl MailServer for Fake {
    fn select_inbox(&mut self) -> Result<(u32, u32)> {
        self.alive()?;
        Ok((1, 0))
    }
    fn search_since(&mut self, _: i64) -> Result<Vec<u32>> {
        self.alive()?;
        Ok(self.boxes.lock().unwrap()[&self.email].keys().copied().collect())
    }
    fn fetch_headers(&mut self, uids: &[u32]) -> Result<Vec<(u32, bool, Vec<u8>)>> {
        self.alive()?;
        let b = self.boxes.lock().unwrap();
        Ok(uids.iter().filter_map(|u| b[&self.email].get(u).map(|(s, r)| (*u, *s, r.clone()))).collect())
    }
    fn fetch_flags(&mut self, uids: &[u32]) -> Result<Vec<(u32, bool)>> {
        self.alive()?;
        let b = self.boxes.lock().unwrap();
        Ok(uids.iter().filter_map(|u| b[&self.email].get(u).map(|(s, _)| (*u, *s))).collect())
    }
    fn fetch_body(&mut self, uid: u32) -> Result<Vec<u8>> {
        self.alive()?;
        Ok(self.boxes.lock().unwrap()[&self.email][&uid].1.clone())
    }
    fn set_seen(&mut self, uids: &[u32], seen: bool) -> Result<()> {
        self.alive()?;
        let mut b = self.boxes.lock().unwrap();
        for u in uids {
            b.get_mut(&self.email).unwrap().get_mut(u).unwrap().0 = seen;
        }
        Ok(())
    }
    fn move_to_trash(&mut self, uids: &[u32]) -> Result<()> {
        self.alive()?;
        let mut b = self.boxes.lock().unwrap();
        for u in uids {
            b.get_mut(&self.email).unwrap().remove(u);
        }
        Ok(())
    }
    fn logout(&mut self) {}
}

#[derive(Default, Clone)]
struct MemSecrets(Arc<Mutex<HashMap<String, String>>>);
impl Secrets for MemSecrets {
    fn get(&self, id: &str) -> Option<String> {
        self.0.lock().unwrap().get(id).cloned()
    }
    fn set(&self, id: &str, pw: &str) -> Result<()> {
        self.0.lock().unwrap().insert(id.into(), pw.into());
        Ok(())
    }
    fn delete(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
    }
}

struct Env {
    svc: Service,
    boxes: Boxes,
    secrets: MemSecrets,
    connects: Arc<AtomicUsize>,
    generation: Arc<AtomicUsize>,
    _dir: tempfile::TempDir,
}

/// Password "ok" logs in; anything else fails like a wrong app password.
fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let boxes: Boxes = Default::default();
    let b2 = boxes.clone();
    let connects = Arc::new(AtomicUsize::new(0));
    let generation = Arc::new(AtomicUsize::new(0));
    let (c2, g2) = (connects.clone(), generation.clone());
    let connect: Connector = Box::new(move |_p, email: &str, pw: &str| {
        if pw != "ok" {
            return Err("로그인 실패: 앱 비밀번호를 확인하세요".into());
        }
        c2.fetch_add(1, Ordering::SeqCst);
        b2.lock().unwrap().entry(email.to_string()).or_default();
        let my_gen = g2.load(Ordering::SeqCst);
        Ok(Box::new(Fake { email: email.to_string(), boxes: b2.clone(), generation: g2.clone(), my_gen }) as Box<dyn MailServer + Send>)
    });
    let secrets = MemSecrets::default();
    let svc = Service::new(dir.path().to_path_buf(), Store::open_memory().unwrap(), Box::new(secrets.clone()), connect);
    Env { svc, boxes, secrets, connects, generation, _dir: dir }
}

fn put(e: &Env, email: &str, uid: u32, from: &str, subject: &str) {
    e.boxes.lock().unwrap().entry(email.into()).or_default().insert(uid, (false, raw(from, subject)));
}

fn q(acct: Option<&str>) -> ListQuery {
    ListQuery { account_id: acct.map(String::from), filter: Filter::All, query: None, from_addr: None, offset: 0, limit: 100 }
}

#[test]
fn add_requires_successful_login() {
    let e = env();
    let err = e.svc.add_account(Provider::Gmail, "a@gmail.com", "bad", "회사", "#a0b4ff").unwrap_err();
    assert!(err.contains("로그인 실패"));
    assert!(e.svc.accounts().is_empty());
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "회사", "#a0b4ff").unwrap();
    assert_eq!(e.secrets.get(&a.id).as_deref(), Some("ok"));
    assert_eq!(e.svc.accounts().len(), 1);
    assert!(e.svc.test_connection(Provider::Naver, "b@naver.com", "ok").is_ok());
}

#[test]
fn app_password_spaces_are_removed() {
    // Google shows app passwords as "abcd efgh ijkl mnop"; pasted spaces must not break login.
    let e = env();
    assert!(e.svc.test_connection(Provider::Gmail, "a@gmail.com", " o k ").is_ok());
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "o\u{a0}k\t", "", "").unwrap();
    assert_eq!(e.secrets.get(&a.id).as_deref(), Some("ok"));
    e.svc.update_account(&a.id, "", "", true, Some("o k")).unwrap();
    assert_eq!(e.secrets.get(&a.id).as_deref(), Some("ok"));
}

#[test]
fn duplicate_email_rejected() {
    let e = env();
    e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    let err = e.svc.add_account(Provider::Gmail, "A@Gmail.com", "ok", "", "").unwrap_err();
    assert_eq!(err, "이미 추가된 계정입니다");
}

#[test]
fn remove_deletes_cache_and_secret_keeps_contacts() {
    let e = env();
    put(&e, "a@gmail.com", 1, "kim@naver.com", "hi");
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    e.svc.check_all(NOW);
    assert_eq!(e.svc.store().list(&q(None)).len(), 1);
    e.svc.store().save_contact(None, "김", "kim@naver.com", "").unwrap();
    e.svc.remove_account(&a.id).unwrap();
    assert!(e.svc.accounts().is_empty());
    assert!(e.svc.store().list(&q(None)).is_empty());
    assert!(e.secrets.get(&a.id).is_none());
    assert_eq!(e.svc.store().contacts(None).len(), 1);
}

#[test]
fn check_all_marks_auth_failure_per_account() {
    let e = env();
    put(&e, "a@gmail.com", 1, "x@y.com", "first");
    put(&e, "b@naver.com", 1, "x@y.com", "first-b");
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    let b = e.svc.add_account(Provider::Naver, "b@naver.com", "ok", "", "").unwrap();
    let first = e.svc.check_all(NOW);
    assert!(first.new.is_empty(), "first sync never notifies");
    // A's password is revoked (its open connection is dropped, so it must log in again); B gets new mail.
    e.secrets.set(&a.id, "revoked").unwrap();
    e.generation.fetch_add(1, Ordering::SeqCst);
    put(&e, "b@naver.com", 2, "x@y.com", "second-b");
    let r = e.svc.check_all(NOW);
    assert_eq!(r.new.len(), 1);
    assert_eq!(r.new[0].0, b.id);
    let views = e.svc.accounts();
    let va = views.iter().find(|v| v.account.id == a.id).unwrap();
    let vb = views.iter().find(|v| v.account.id == b.id).unwrap();
    assert_eq!(va.status, "auth");
    assert!(va.error.as_deref().unwrap().contains("로그인 실패"));
    assert_eq!(vb.status, "ok");
    assert_eq!(vb.unread, 2);
    assert_eq!(va.unread, 1, "cache still shown for failed account");
    assert!(vb.last_check.is_some());
}

#[test]
fn missing_password_reports_auth_status() {
    let e = env();
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    e.secrets.delete(&a.id);
    e.svc.check_all(NOW);
    assert_eq!(e.svc.accounts()[0].status, "auth");
}

#[test]
fn message_marks_seen_on_server_and_cache() {
    let e = env();
    put(&e, "a@gmail.com", 1, "x@y.com", "hello");
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    e.svc.check_all(NOW);
    let body = e.svc.message(&a.id, 1).unwrap();
    assert!(body.text.unwrap().contains("body"));
    assert!(e.svc.store().header(&a.id, 1).unwrap().seen);
    assert!(e.boxes.lock().unwrap()["a@gmail.com"][&1].0);
    e.svc.set_seen(&[(a.id.clone(), 1)], false).unwrap();
    assert!(!e.boxes.lock().unwrap()["a@gmail.com"][&1].0);
    e.svc.delete(&[(a.id.clone(), 1)]).unwrap();
    assert!(e.boxes.lock().unwrap()["a@gmail.com"].is_empty());
    assert!(e.svc.store().uids(&a.id).is_empty());
}

#[test]
fn update_account_changes_name_and_password() {
    let e = env();
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "old", "#fff").unwrap();
    assert!(e.svc.update_account(&a.id, "new", "#000", false, Some("bad")).is_err());
    let u = e.svc.update_account(&a.id, "new", "#000", false, None).unwrap();
    assert_eq!((u.name.as_str(), u.notify), ("new", false));
    assert_eq!(e.svc.accounts()[0].account.name, "new");
}

#[test]
fn notify_filter_respects_account_global_and_contacts_only() {
    let e = env();
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    let b = e.svc.add_account(Provider::Naver, "b@naver.com", "ok", "", "").unwrap();
    e.svc.check_all(NOW);
    put(&e, "a@gmail.com", 1, "kim@naver.com", "a1");
    put(&e, "b@naver.com", 1, "ad@shop.com", "b1");
    let r = e.svc.check_all(NOW);
    assert_eq!(r.new.len(), 2);
    let mut accts: Vec<Account> = e.svc.accounts().into_iter().map(|v| v.account).collect();
    let mut s = Settings::default();
    assert_eq!(notify_filter(&r, &accts, &s, e.svc.store()).len(), 2);
    accts.iter_mut().find(|x| x.id == b.id).unwrap().notify = false;
    let only = notify_filter(&r, &accts, &s, e.svc.store());
    assert_eq!(only.len(), 1);
    assert_eq!(only[0].0, a.id);
    accts.iter_mut().for_each(|x| x.notify = true);
    s.notify_contacts_only = true;
    assert!(notify_filter(&r, &accts, &s, e.svc.store()).is_empty());
    e.svc.store().save_contact(None, "김", "KIM@naver.com", "").unwrap();
    assert_eq!(notify_filter(&r, &accts, &s, e.svc.store()).len(), 1);
    s.notify = false;
    assert!(notify_filter(&r, &accts, &s, e.svc.store()).is_empty());
}

fn put_attach(e: &Env, email: &str, uid: u32) {
    let d = chrono::DateTime::from_timestamp(NOW, 0).unwrap().to_rfc2822();
    let raw = format!("From: a@b.com\r\nSubject: att\r\nDate: {d}\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=X\r\n\r\n--X\r\nContent-Type: text/plain\r\n\r\nhi\r\n--X\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=a.pdf\r\n\r\nPDF\r\n--X--\r\n");
    e.boxes.lock().unwrap().entry(email.into()).or_default().insert(uid, (false, raw.into_bytes()));
}

#[test]
fn sessions_are_reused_across_operations() {
    let e = env();
    put(&e, "a@gmail.com", 1, "x@y.com", "one");
    put(&e, "a@gmail.com", 2, "x@y.com", "two");
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    let after_add = e.connects.load(Ordering::SeqCst);
    e.svc.check_all(NOW);
    e.svc.check_all(NOW);
    e.svc.message(&a.id, 1).unwrap();
    e.svc.set_seen(&[(a.id.clone(), 2)], true).unwrap();
    e.svc.delete(&[(a.id.clone(), 2)]).unwrap();
    assert_eq!(e.connects.load(Ordering::SeqCst) - after_add, 1, "one login serves every later operation");
}

#[test]
fn dropped_session_reconnects_once() {
    let e = env();
    put(&e, "a@gmail.com", 1, "x@y.com", "one");
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    e.svc.check_all(NOW);
    e.generation.fetch_add(1, Ordering::SeqCst); // server closed the idle connection
    let body = e.svc.message(&a.id, 1).unwrap();
    assert!(body.text.unwrap().contains("body"));
    put(&e, "a@gmail.com", 2, "x@y.com", "two");
    e.generation.fetch_add(1, Ordering::SeqCst);
    let r = e.svc.check_all(NOW);
    assert_eq!(r.new.len(), 1);
    assert_eq!(e.svc.accounts()[0].status, "ok");
}

#[test]
fn prefetch_fills_recent_bodies_skipping_attachments() {
    let e = env();
    put(&e, "a@gmail.com", 1, "x@y.com", "one");
    put(&e, "a@gmail.com", 2, "x@y.com", "two");
    put_attach(&e, "a@gmail.com", 3);
    let a = e.svc.add_account(Provider::Gmail, "a@gmail.com", "ok", "", "").unwrap();
    e.svc.check_all(NOW);
    assert_eq!(e.svc.prefetch_bodies(10), 2);
    assert!(e.svc.cached_body(&a.id, 1).is_some());
    assert!(e.svc.cached_body(&a.id, 2).is_some());
    assert!(e.svc.cached_body(&a.id, 3).is_none(), "mail with attachments opens on demand");
    assert!(!e.svc.store().header(&a.id, 1).unwrap().seen, "prefetch must not mark mail read");
    assert!(!e.boxes.lock().unwrap()["a@gmail.com"][&1].0);
    assert_eq!(e.svc.prefetch_bodies(10), 0, "nothing left to fetch");
}

#[test]
fn show_images_setting_defaults_off_and_persists() {
    let e = env();
    assert!(!e.svc.settings().show_images);
    let mut s = e.svc.settings();
    s.show_images = true;
    e.svc.save_settings(s).unwrap();
    assert!(e.svc.settings().show_images);
}

#[test]
fn theme_defaults_dark_and_rejects_unknown() {
    let e = env();
    assert_eq!(e.svc.settings().theme, "dark");
    let mut s = e.svc.settings();
    s.theme = "light".into();
    e.svc.save_settings(s.clone()).unwrap();
    assert_eq!(e.svc.settings().theme, "light");
    s.theme = "purple".into();
    e.svc.save_settings(s).unwrap();
    assert_eq!(e.svc.settings().theme, "dark");
}

#[test]
fn old_settings_file_without_theme_still_loads() {
    let s: axnox_mail::model::Settings = serde_json::from_str(r#"{"interval_min":5,"notify":false}"#).unwrap();
    assert_eq!((s.interval_min, s.theme.as_str()), (5, "dark"));
    let s: axnox_mail::model::Settings = serde_json::from_str(r#"{"theme":"neon"}"#).unwrap();
    assert_eq!(s.theme, "dark");
}

#[test]
fn font_and_zoom_are_sanitised() {
    let e = env();
    let s0 = e.svc.settings();
    assert_eq!((s0.font.as_str(), s0.zoom), ("", 100));
    let mut s = s0.clone();
    s.font = "  Malgun Gothic\";}body{color:red  ".into();
    s.zoom = 125;
    e.svc.save_settings(s.clone()).unwrap();
    assert_eq!(e.svc.settings().font, "Malgun Gothicbodycolor:red");
    assert_eq!(e.svc.settings().zoom, 125);
    s.zoom = 333;
    e.svc.save_settings(s).unwrap();
    assert_eq!(e.svc.settings().zoom, 100);
}

#[test]
fn unknown_settings_fields_survive_a_save() {
    // A newer build wrote "future_option"; this build must write it back untouched.
    let mut s: axnox_mail::model::Settings =
        serde_json::from_str(r#"{"theme":"light","font":"Noto Sans KR","future_option":{"a":1}}"#).unwrap();
    s.notify = false;
    let out: serde_json::Value = serde_json::to_value(&s).unwrap();
    assert_eq!(out["future_option"]["a"], 1);
    assert_eq!(out["font"], "Noto Sans KR");
    assert_eq!(out["theme"], "light");
}

#[test]
fn broken_settings_file_falls_back_to_backup_and_is_kept() {
    let dir = std::env::temp_dir().join(format!("axnox-mail-cfg-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = axnox_mail::model::Settings::default();
    s.font = "Noto Sans KR".into();
    axnox_mail::config::save_settings(&dir, &s).unwrap();
    s.zoom = 125;
    axnox_mail::config::save_settings(&dir, &s).unwrap(); // previous file becomes .bak
    std::fs::write(dir.join("settings.json"), b"{ broken").unwrap();

    let loaded = axnox_mail::config::load_settings(&dir);
    assert_eq!(loaded.font, "Noto Sans KR", "read from settings.json.bak");
    let kept = std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains("corrupt"));
    assert!(kept, "broken file is kept, not deleted");
    let _ = std::fs::remove_dir_all(&dir);
}
