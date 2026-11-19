//! Everything the Tauri commands call: accounts, checking, reading and changing mail.
use crate::config;
use crate::imap_client::MailServer;
use crate::model::*;
use crate::parse::{Body, body_from_raw};
use crate::secret::Secrets;
use crate::store::Store;
use crate::sync::sync_account;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

pub type Connector = Box<dyn Fn(Provider, &str, &str) -> Result<Box<dyn MailServer + Send>> + Send + Sync>;

#[derive(Debug, Clone, Serialize)]
pub struct AccountView {
    #[serde(flatten)]
    pub account: Account,
    pub unread: u32,
    /// "ok" | "auth" | "offline" | "syncing" | "new" (never checked yet)
    pub status: String,
    pub error: Option<String>,
    pub last_check: Option<i64>,
}

#[derive(Debug, Default, Serialize)]
pub struct CheckReport {
    /// (account id, header) for mail that arrived since the previous check.
    pub new: Vec<(String, MsgHeader)>,
}

#[derive(Clone, Default)]
struct Status {
    status: String,
    error: Option<String>,
    last_check: Option<i64>,
}

pub struct Service {
    dir: PathBuf,
    store: Store,
    secrets: Box<dyn Secrets>,
    connect: Connector,
    accounts: Mutex<Vec<Account>>,
    status: Mutex<HashMap<String, Status>>,
    settings: Mutex<Settings>,
}

const NO_PASSWORD: &str = "로그인 실패: 저장된 비밀번호가 없습니다. 설정에서 다시 입력하세요";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// App passwords never contain whitespace; Google displays them in groups ("abcd efgh ijkl mnop"),
/// so every space (incl. NBSP/tab from copy-paste) is dropped.
pub fn clean_password(pw: &str) -> String {
    pw.chars().filter(|c| !c.is_whitespace()).collect()
}

fn status_of(err: &str) -> &'static str {
    if err.starts_with("로그인 실패") { "auth" } else { "offline" }
}

impl Service {
    pub fn new(dir: PathBuf, store: Store, secrets: Box<dyn Secrets>, connect: Connector) -> Service {
        let accounts = config::load_accounts(&dir);
        let settings = config::load_settings(&dir);
        Service { dir, store, secrets, connect, accounts: Mutex::new(accounts), status: Mutex::new(HashMap::new()), settings: Mutex::new(settings) }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn save_settings(&self, mut s: Settings) -> Result<()> {
        if !INTERVALS.contains(&s.interval_min) {
            s.interval_min = Settings::default().interval_min;
        }
        config::save_settings(&self.dir, &s).map_err(|e| format!("설정을 저장하지 못했습니다: {e}"))?;
        *lock(&self.settings) = s;
        Ok(())
    }

    pub fn account_list(&self) -> Vec<Account> {
        lock(&self.accounts).clone()
    }

    fn view(&self, a: &Account, unread: &HashMap<String, u32>) -> AccountView {
        let st = lock(&self.status).get(&a.id).cloned().unwrap_or_default();
        AccountView {
            account: a.clone(),
            unread: unread.get(&a.id).copied().unwrap_or(0),
            status: if st.status.is_empty() { "new".into() } else { st.status },
            error: st.error,
            last_check: st.last_check,
        }
    }

    pub fn accounts(&self) -> Vec<AccountView> {
        let unread = self.store.unread_counts();
        self.account_list().iter().map(|a| self.view(a, &unread)).collect()
    }

    fn save_accounts(&self, list: &[Account]) -> Result<()> {
        config::save_accounts(&self.dir, list).map_err(|e| format!("계정 정보를 저장하지 못했습니다: {e}"))
    }

    pub fn test_connection(&self, p: Provider, email: &str, pw: &str) -> Result<()> {
        let mut s = (self.connect)(p, email.trim(), &clean_password(pw))?;
        let r = s.select_inbox().map(|_| ());
        s.logout();
        r
    }

    pub fn add_account(&self, p: Provider, email: &str, pw: &str, name: &str, color: &str) -> Result<Account> {
        let email = email.trim().to_lowercase();
        if !email.contains('@') {
            return Err("이메일 주소를 입력하세요".into());
        }
        let pw = clean_password(pw);
        if pw.is_empty() {
            return Err("앱 비밀번호를 입력하세요".into());
        }
        if self.account_list().iter().any(|a| a.email == email) {
            return Err("이미 추가된 계정입니다".into());
        }
        self.test_connection(p, &email, &pw)?;
        let a = Account {
            id: uuid::Uuid::new_v4().to_string(),
            provider: p,
            name: if name.trim().is_empty() { format!("{} · {}", p.label(), email.split('@').next().unwrap_or("")) } else { name.trim().into() },
            color: if color.trim().is_empty() { "#a0b4ff".into() } else { color.trim().into() },
            email,
            notify: true,
        };
        self.secrets.set(&a.id, &pw)?;
        let mut list = lock(&self.accounts);
        list.push(a.clone());
        if let Err(e) = self.save_accounts(&list) {
            list.pop();
            self.secrets.delete(&a.id);
            return Err(e);
        }
        Ok(a)
    }

    pub fn update_account(&self, id: &str, name: &str, color: &str, notify: bool, pw: Option<&str>) -> Result<Account> {
        let cur = self.account_list().into_iter().find(|a| a.id == id).ok_or("계정을 찾을 수 없습니다")?;
        if let Some(pw) = pw.map(clean_password).filter(|p| !p.is_empty()) {
            self.test_connection(cur.provider, &cur.email, &pw)?;
            self.secrets.set(id, &pw)?;
            lock(&self.status).remove(id);
        }
        let mut list = lock(&self.accounts);
        let a = list.iter_mut().find(|a| a.id == id).ok_or("계정을 찾을 수 없습니다")?;
        if !name.trim().is_empty() {
            a.name = name.trim().into();
        }
        if !color.trim().is_empty() {
            a.color = color.trim().into();
        }
        a.notify = notify;
        let out = a.clone();
        self.save_accounts(&list)?;
        Ok(out)
    }

    pub fn remove_account(&self, id: &str) -> Result<()> {
        let mut list = lock(&self.accounts);
        let before = list.len();
        list.retain(|a| a.id != id);
        if list.len() == before {
            return Err("계정을 찾을 수 없습니다".into());
        }
        self.save_accounts(&list)?;
        drop(list);
        self.store.delete_account(id)?;
        self.secrets.delete(id);
        lock(&self.status).remove(id);
        Ok(())
    }

    fn open(&self, a: &Account) -> Result<Box<dyn MailServer + Send>> {
        let pw = self.secrets.get(&a.id).ok_or(NO_PASSWORD)?;
        let mut s = (self.connect)(a.provider, &a.email, &pw)?;
        s.select_inbox()?;
        Ok(s)
    }

    fn set_status(&self, id: &str, status: &str, error: Option<String>, now: Option<i64>) {
        let mut m = lock(&self.status);
        let e = m.entry(id.to_string()).or_default();
        e.status = status.into();
        e.error = error;
        if now.is_some() {
            e.last_check = now;
        }
    }

    pub fn check_all(&self, now: i64) -> CheckReport {
        self.check_all_with(now, &mut |_| {})
    }

    /// Checks every account independently; one failure never stops the others.
    /// `progress` is called with each account's view as its state changes.
    pub fn check_all_with(&self, now: i64, progress: &mut dyn FnMut(&AccountView)) -> CheckReport {
        let mut report = CheckReport::default();
        for a in self.account_list() {
            self.set_status(&a.id, "syncing", None, None);
            progress(&self.view(&a, &self.store.unread_counts()));
            let result = self.open(&a).and_then(|mut s| {
                let r = sync_account(s.as_mut(), &self.store, &a.id, now);
                s.logout();
                r
            });
            // The account may have been removed while we were talking to the server.
            if !self.account_list().iter().any(|x| x.id == a.id) {
                let _ = self.store.delete_account(&a.id);
                continue;
            }
            match result {
                Ok(out) => {
                    self.set_status(&a.id, "ok", None, Some(now));
                    report.new.extend(out.new.into_iter().map(|h| (a.id.clone(), h)));
                }
                Err(e) => self.set_status(&a.id, status_of(&e), Some(e), Some(now)),
            }
            progress(&self.view(&a, &self.store.unread_counts()));
        }
        report
    }

    fn account(&self, id: &str) -> Result<Account> {
        self.account_list().into_iter().find(|a| a.id == id).ok_or_else(|| "계정을 찾을 수 없습니다".into())
    }

    /// Body from cache or server; marks the mail read (server first, then cache).
    pub fn message(&self, acct: &str, uid: u32) -> Result<Body> {
        let a = self.account(acct)?;
        let seen = self.store.header(acct, uid).map(|h| h.seen).unwrap_or(false);
        let cached = self.store.body(acct, uid).and_then(|j| serde_json::from_str::<Body>(&j).ok());
        if let (Some(b), true) = (&cached, seen) {
            return Ok(b.clone());
        }
        let mut s = self.open(&a)?;
        let body = match cached {
            Some(b) => b,
            None => {
                let raw = s.fetch_body(uid);
                let raw = match raw {
                    Ok(r) => r,
                    Err(e) => {
                        s.logout();
                        return Err(e);
                    }
                };
                let b = body_from_raw(&raw);
                self.store.set_body(acct, uid, &serde_json::to_string(&b).unwrap_or_default())?;
                b
            }
        };
        if !seen && s.set_seen(&[uid], true).is_ok() {
            self.store.set_seen(acct, &[uid], true)?;
        }
        s.logout();
        Ok(body)
    }

    fn by_account(ids: &[(String, u32)]) -> HashMap<&str, Vec<u32>> {
        let mut m: HashMap<&str, Vec<u32>> = HashMap::new();
        for (a, u) in ids {
            m.entry(a.as_str()).or_default().push(*u);
        }
        m
    }

    pub fn set_seen(&self, ids: &[(String, u32)], seen: bool) -> Result<()> {
        for (acct, uids) in Self::by_account(ids) {
            let a = self.account(acct)?;
            let mut s = self.open(&a)?;
            let r = s.set_seen(&uids, seen);
            s.logout();
            r?;
            self.store.set_seen(acct, &uids, seen)?;
        }
        Ok(())
    }

    pub fn delete(&self, ids: &[(String, u32)]) -> Result<()> {
        for (acct, uids) in Self::by_account(ids) {
            let a = self.account(acct)?;
            let mut s = self.open(&a)?;
            let r = s.move_to_trash(&uids);
            s.logout();
            r?;
            self.store.remove(acct, &uids)?;
        }
        Ok(())
    }
}

/// Which new mails deserve a toast: global switch, per-account switch, "contacts only" option.
pub fn notify_filter(report: &CheckReport, accounts: &[Account], s: &Settings, store: &Store) -> Vec<(String, MsgHeader)> {
    if !s.notify {
        return Vec::new();
    }
    let on: HashSet<&str> = accounts.iter().filter(|a| a.notify).map(|a| a.id.as_str()).collect();
    let contacts: HashSet<String> = if s.notify_contacts_only { store.contacts(None).into_iter().map(|c| c.email.to_lowercase()).collect() } else { HashSet::new() };
    report
        .new
        .iter()
        .filter(|(a, h)| on.contains(a.as_str()) && (!s.notify_contacts_only || contacts.contains(&h.from_addr.to_lowercase())))
        .cloned()
        .collect()
}
