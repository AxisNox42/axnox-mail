use axnox_mail::config;
use axnox_mail::model::*;
use axnox_mail::store::Store;

fn h(uid: u32, from: &str, subject: &str, date: i64, seen: bool) -> MsgHeader {
    MsgHeader {
        uid,
        from_name: from.split('@').next().unwrap().to_string(),
        from_addr: from.to_string(),
        subject: subject.to_string(),
        date,
        seen,
        snippet: String::new(),
        has_attach: false,
    }
}

fn q(account: Option<&str>, filter: Filter) -> ListQuery {
    ListQuery { account_id: account.map(String::from), filter, query: None, from_addr: None, offset: 0, limit: 100 }
}

#[test]
fn upsert_and_list_newest_first() {
    let s = Store::open_memory().unwrap();
    s.upsert_headers("a", &[h(1, "x@g.com", "old", 100, true), h(2, "y@g.com", "new", 200, false)]).unwrap();
    s.upsert_headers("b", &[h(1, "z@n.com", "mid", 150, false)]).unwrap();
    let all = s.list(&q(None, Filter::All));
    let subj: Vec<_> = all.iter().map(|r| r.header.subject.as_str()).collect();
    assert_eq!(subj, ["new", "mid", "old"]);
    assert_eq!(all[1].account_id, "b");
    let only_a = s.list(&q(Some("a"), Filter::All));
    assert_eq!(only_a.len(), 2);
    assert_eq!(s.unread_counts().get("a"), Some(&1));
    assert_eq!(s.unread_counts().get("b"), Some(&1));
}

#[test]
fn unread_filter() {
    let s = Store::open_memory().unwrap();
    s.upsert_headers("a", &[h(1, "x@g.com", "r", 100, true), h(2, "y@g.com", "u", 200, false)]).unwrap();
    let r = s.list(&q(None, Filter::Unread));
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].header.subject, "u");
    s.set_seen("a", &[2], true).unwrap();
    assert!(s.list(&q(None, Filter::Unread)).is_empty());
}

#[test]
fn contacts_filter_and_star() {
    let s = Store::open_memory().unwrap();
    s.upsert_headers("a", &[h(1, "kim@naver.com", "k", 100, false), h(2, "ad@shop.com", "ad", 200, false)]).unwrap();
    s.save_contact(None, "김철수", "kim@naver.com", "").unwrap();
    let r = s.list(&q(None, Filter::Contacts));
    assert_eq!(r.len(), 1);
    assert!(r[0].starred_contact);
    let all = s.list(&q(None, Filter::All));
    assert!(!all.iter().find(|r| r.header.uid == 2).unwrap().starred_contact);
}

#[test]
fn contact_email_is_case_insensitive() {
    let s = Store::open_memory().unwrap();
    s.upsert_headers("a", &[h(1, "Kim@Naver.com", "k", 100, false)]).unwrap();
    s.save_contact(None, "Kim", "Kim@Naver.com", "").unwrap();
    let c = s.save_contact(None, "김철수", "kim@naver.com", "동료").unwrap();
    let all = s.contacts(None);
    assert_eq!(all.len(), 1);
    assert_eq!(c.name, "김철수");
    assert_eq!(all[0].email, "kim@naver.com");
    assert!(s.list(&q(None, Filter::All))[0].starred_contact);
    let mut fq = q(None, Filter::All);
    fq.from_addr = Some("KIM@naver.com".into());
    assert_eq!(s.list(&fq).len(), 1);
}

#[test]
fn contact_rejects_invalid_email_and_deletes() {
    let s = Store::open_memory().unwrap();
    assert!(s.save_contact(None, "x", "not-an-email", "").is_err());
    let c = s.save_contact(None, "x", "x@y.com", "").unwrap();
    s.delete_contact(c.id).unwrap();
    assert!(s.contacts(None).is_empty());
}

#[test]
fn search_matches_subject_and_sender() {
    let s = Store::open_memory().unwrap();
    s.upsert_headers("a", &[h(1, "kim@naver.com", "회의 일정", 100, false), h(2, "ad@shop.com", "배송 안내", 200, false)]).unwrap();
    let mut sq = q(None, Filter::All);
    sq.query = Some("회의".into());
    assert_eq!(s.list(&sq).len(), 1);
    sq.query = Some("shop".into());
    assert_eq!(s.list(&sq)[0].header.uid, 2);
}

#[test]
fn reset_account_clears_messages() {
    let s = Store::open_memory().unwrap();
    s.reset_account("a", 7).unwrap();
    s.upsert_headers("a", &[h(5, "x@g.com", "s", 100, false)]).unwrap();
    assert_eq!(s.sync_state("a"), Some((7, 5)));
    s.reset_account("a", 9).unwrap();
    assert!(s.uids("a").is_empty());
    assert_eq!(s.sync_state("a"), Some((9, 0)));
}

#[test]
fn prune_before_removes_old() {
    let s = Store::open_memory().unwrap();
    s.upsert_headers("a", &[h(1, "x@g.com", "old", 100, false), h(2, "x@g.com", "new", 500, false)]).unwrap();
    s.prune_before("a", 300).unwrap();
    assert_eq!(s.uids("a"), vec![2]);
}

#[test]
fn flags_remove_body_and_delete_account() {
    let s = Store::open_memory().unwrap();
    s.upsert_headers("a", &[h(1, "x@g.com", "s", 100, false), h(2, "x@g.com", "t", 100, false)]).unwrap();
    s.apply_flags("a", &[(1, true)]).unwrap();
    assert!(s.header("a", 1).unwrap().seen);
    s.set_body("a", 2, "{}").unwrap();
    assert_eq!(s.body("a", 2).as_deref(), Some("{}"));
    s.remove("a", &[2]).unwrap();
    assert_eq!(s.uids("a"), vec![1]);
    s.save_contact(None, "x", "x@g.com", "").unwrap();
    s.delete_account("a").unwrap();
    assert!(s.uids("a").is_empty());
    assert_eq!(s.sync_state("a"), None);
    assert_eq!(s.contacts(None).len(), 1);
}

#[test]
fn config_roundtrip_and_corrupt_file_defaults() {
    let d = tempfile::tempdir().unwrap();
    assert!(config::load_accounts(d.path()).is_empty());
    let s = config::load_settings(d.path());
    assert_eq!(s.interval_min, 3);
    assert!(s.notify && !s.notify_contacts_only && !s.autostart);
    let a = Account { id: "1".into(), provider: Provider::Naver, email: "a@naver.com".into(), name: "네이버".into(), color: "#a0b4ff".into(), notify: true };
    config::save_accounts(d.path(), &[a.clone()]).unwrap();
    assert_eq!(config::load_accounts(d.path()), vec![a]);
    let raw = std::fs::read_to_string(d.path().join("accounts.json")).unwrap();
    assert!(!raw.contains("password"));
    std::fs::write(d.path().join("settings.json"), "{broken").unwrap();
    assert_eq!(config::load_settings(d.path()).interval_min, 3);
    assert_eq!(Provider::Gmail.host(), "imap.gmail.com");
    assert_eq!(Provider::Naver.host(), "imap.naver.com");
}
