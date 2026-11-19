use axnox_mail::imap_client::{MailServer, find_trash, login_names};
use axnox_mail::model::Provider;

#[test]
fn naver_login_tries_full_address_then_id() {
    assert_eq!(login_names(Provider::Naver, " me@naver.com "), vec!["me@naver.com", "me"]);
    assert_eq!(login_names(Provider::Gmail, "me@gmail.com"), vec!["me@gmail.com"]);
}
use axnox_mail::model::{MsgHeader, Result};
use axnox_mail::store::Store;
use axnox_mail::sync::sync_account;
use std::collections::BTreeMap;

const DAY: i64 = 86_400;
const NOW: i64 = 1_795_000_000;

fn raw(uid: u32, date: i64) -> Vec<u8> {
    let d = chrono::DateTime::from_timestamp(date, 0).unwrap().to_rfc2822();
    format!("From: Sender <s{uid}@x.com>\r\nSubject: mail {uid}\r\nDate: {d}\r\n\r\nbody {uid}\r\n").into_bytes()
}

#[derive(Default)]
struct FakeServer {
    uidvalidity: u32,
    msgs: BTreeMap<u32, (i64, bool)>,
    trashed: Vec<u32>,
}

impl FakeServer {
    fn with(n: u32, newest: i64) -> Self {
        let mut s = FakeServer { uidvalidity: 1, ..Default::default() };
        for uid in 1..=n {
            s.msgs.insert(uid, (newest - (n - uid) as i64 * 60, false));
        }
        s
    }
}

impl MailServer for FakeServer {
    fn select_inbox(&mut self) -> Result<(u32, u32)> {
        Ok((self.uidvalidity, self.msgs.len() as u32))
    }
    fn search_since(&mut self, since: i64) -> Result<Vec<u32>> {
        Ok(self.msgs.iter().filter(|(_, (d, _))| *d >= since).map(|(u, _)| *u).collect())
    }
    fn fetch_headers(&mut self, uids: &[u32]) -> Result<Vec<(u32, bool, Vec<u8>)>> {
        Ok(uids.iter().filter_map(|u| self.msgs.get(u).map(|(d, s)| (*u, *s, raw(*u, *d)))).collect())
    }
    fn fetch_flags(&mut self, uids: &[u32]) -> Result<Vec<(u32, bool)>> {
        Ok(uids.iter().filter_map(|u| self.msgs.get(u).map(|(_, s)| (*u, *s))).collect())
    }
    fn fetch_body(&mut self, uid: u32) -> Result<Vec<u8>> {
        self.msgs.get(&uid).map(|(d, _)| raw(uid, *d)).ok_or("없음".into())
    }
    fn set_seen(&mut self, uids: &[u32], seen: bool) -> Result<()> {
        for u in uids {
            if let Some(m) = self.msgs.get_mut(u) {
                m.1 = seen;
            }
        }
        Ok(())
    }
    fn move_to_trash(&mut self, uids: &[u32]) -> Result<()> {
        for u in uids {
            self.msgs.remove(u);
            self.trashed.push(*u);
        }
        Ok(())
    }
    fn logout(&mut self) {}
}

#[test]
fn first_sync_limits_to_300_recent_and_reports_no_new() {
    let mut srv = FakeServer::with(350, NOW);
    let st = Store::open_memory().unwrap();
    let out = sync_account(&mut srv, &st, "a", NOW).unwrap();
    assert!(out.first_sync);
    assert!(out.new.is_empty());
    let uids = st.uids("a");
    assert_eq!(uids.len(), 300);
    assert_eq!(uids[0], 51);
    assert_eq!(*uids.last().unwrap(), 350);
    assert_eq!(st.header("a", 350).unwrap().subject, "mail 350");
}

#[test]
fn incremental_reports_only_new() {
    let mut srv = FakeServer::with(5, NOW);
    let st = Store::open_memory().unwrap();
    sync_account(&mut srv, &st, "a", NOW).unwrap();
    srv.msgs.insert(6, (NOW + 10, false));
    srv.msgs.insert(7, (NOW + 20, false));
    let out = sync_account(&mut srv, &st, "a", NOW + 30).unwrap();
    assert!(!out.first_sync);
    let new: Vec<u32> = out.new.iter().map(|h: &MsgHeader| h.uid).collect();
    assert_eq!(new, vec![6, 7]);
    assert_eq!(st.uids("a").len(), 7);
    let again = sync_account(&mut srv, &st, "a", NOW + 40).unwrap();
    assert!(again.new.is_empty());
}

#[test]
fn uidvalidity_change_resets_cache() {
    let mut srv = FakeServer::with(5, NOW);
    let st = Store::open_memory().unwrap();
    sync_account(&mut srv, &st, "a", NOW).unwrap();
    srv.uidvalidity = 2;
    srv.msgs = BTreeMap::from([(100, (NOW, false)), (101, (NOW, true))]);
    let out = sync_account(&mut srv, &st, "a", NOW).unwrap();
    assert!(out.first_sync);
    assert!(out.new.is_empty());
    assert_eq!(st.uids("a"), vec![100, 101]);
    assert_eq!(st.sync_state("a").unwrap().0, 2);
}

#[test]
fn flags_and_expunges_follow_server() {
    let mut srv = FakeServer::with(3, NOW);
    let st = Store::open_memory().unwrap();
    sync_account(&mut srv, &st, "a", NOW).unwrap();
    srv.msgs.get_mut(&1).unwrap().1 = true;
    srv.msgs.remove(&2);
    sync_account(&mut srv, &st, "a", NOW).unwrap();
    assert_eq!(st.uids("a"), vec![1, 3]);
    assert!(st.header("a", 1).unwrap().seen);
    assert!(!st.header("a", 3).unwrap().seen);
}

#[test]
fn prunes_older_than_30_days() {
    let mut srv = FakeServer::with(2, NOW);
    srv.msgs.insert(0, (NOW - 40 * DAY, false));
    let st = Store::open_memory().unwrap();
    sync_account(&mut srv, &st, "a", NOW).unwrap();
    assert_eq!(st.uids("a"), vec![1, 2], "old mail not fetched");
    // Time passes: mail 1 and 2 fall out of the window.
    sync_account(&mut srv, &st, "a", NOW + 31 * DAY).unwrap();
    assert!(st.uids("a").is_empty());
}

#[test]
fn missing_date_header_uses_sync_time() {
    struct NoDate(FakeServer);
    impl MailServer for NoDate {
        fn select_inbox(&mut self) -> Result<(u32, u32)> { self.0.select_inbox() }
        fn search_since(&mut self, s: i64) -> Result<Vec<u32>> { self.0.search_since(s) }
        fn fetch_headers(&mut self, u: &[u32]) -> Result<Vec<(u32, bool, Vec<u8>)>> {
            Ok(u.iter().map(|u| (*u, false, b"From: a@b.com\r\nSubject: x\r\n\r\nb".to_vec())).collect())
        }
        fn fetch_flags(&mut self, u: &[u32]) -> Result<Vec<(u32, bool)>> { self.0.fetch_flags(u) }
        fn fetch_body(&mut self, u: u32) -> Result<Vec<u8>> { self.0.fetch_body(u) }
        fn set_seen(&mut self, u: &[u32], s: bool) -> Result<()> { self.0.set_seen(u, s) }
        fn move_to_trash(&mut self, u: &[u32]) -> Result<()> { self.0.move_to_trash(u) }
        fn logout(&mut self) {}
    }
    let mut srv = NoDate(FakeServer::with(1, NOW));
    let st = Store::open_memory().unwrap();
    sync_account(&mut srv, &st, "a", NOW).unwrap();
    assert_eq!(st.header("a", 1).unwrap().date, NOW);
}

#[test]
fn find_trash_prefers_special_use_then_names() {
    let f = |v: &[(&str, &[&str])]| -> Vec<(String, Vec<String>)> {
        v.iter().map(|(n, a)| (n.to_string(), a.iter().map(|s| s.to_string()).collect())).collect()
    };
    assert_eq!(find_trash(&f(&[("INBOX", &[]), ("[Gmail]/휴지통", &[]), ("Bin", &["\\Trash"])])).as_deref(), Some("Bin"));
    assert_eq!(find_trash(&f(&[("INBOX", &[]), ("[Gmail]/휴지통", &["\\HasNoChildren"])])).as_deref(), Some("[Gmail]/휴지통"));
    assert_eq!(find_trash(&f(&[("Deleted Messages", &[])])).as_deref(), Some("Deleted Messages"));
    assert_eq!(find_trash(&f(&[("INBOX", &[])])), None);
    // IMAP sends non-ASCII folder names in modified UTF-7: 휴지통 = &1zTJwNG1-
    assert_eq!(find_trash(&f(&[("INBOX", &[]), ("[Gmail]/&1zTJwNG1-", &[])])).as_deref(), Some("[Gmail]/&1zTJwNG1-"));
}
