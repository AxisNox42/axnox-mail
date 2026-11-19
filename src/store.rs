//! SQLite cache of inbox headers/bodies, per-account sync state, and saved contacts.
use crate::model::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub struct Store {
    conn: Mutex<Connection>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS messages(
  account_id TEXT NOT NULL, uid INTEGER NOT NULL,
  from_name TEXT NOT NULL, from_addr TEXT NOT NULL, subject TEXT NOT NULL,
  date INTEGER NOT NULL, seen INTEGER NOT NULL, snippet TEXT NOT NULL, has_attach INTEGER NOT NULL,
  body TEXT,
  PRIMARY KEY(account_id, uid));
CREATE INDEX IF NOT EXISTS messages_date ON messages(date DESC);
CREATE TABLE IF NOT EXISTS sync_state(account_id TEXT PRIMARY KEY, uidvalidity INTEGER NOT NULL, max_uid INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS contacts(
  id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
  email TEXT NOT NULL UNIQUE COLLATE NOCASE, memo TEXT NOT NULL, created_at INTEGER NOT NULL);
";

fn e(err: rusqlite::Error) -> String {
    format!("저장소 오류: {err}")
}

fn valid_email(s: &str) -> bool {
    let mut parts = s.split('@');
    matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(d), None) if !a.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.') && !s.contains(char::is_whitespace))
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        Self::init(Connection::open(path).map_err(e)?)
    }

    pub fn open_memory() -> Result<Store> {
        Self::init(Connection::open_in_memory().map_err(e)?)
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.execute_batch(SCHEMA).map_err(e)?;
        Ok(Store { conn: Mutex::new(conn) })
    }

    fn c(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn sync_state(&self, acct: &str) -> Option<(u32, u32)> {
        self.c()
            .query_row("SELECT uidvalidity, max_uid FROM sync_state WHERE account_id=?1", [acct], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .ok()
            .flatten()
    }

    pub fn reset_account(&self, acct: &str, uidvalidity: u32) -> Result<()> {
        let c = self.c();
        c.execute("DELETE FROM messages WHERE account_id=?1", [acct]).map_err(e)?;
        c.execute(
            "INSERT INTO sync_state(account_id, uidvalidity, max_uid) VALUES(?1, ?2, 0)
             ON CONFLICT(account_id) DO UPDATE SET uidvalidity=excluded.uidvalidity, max_uid=0",
            params![acct, uidvalidity],
        )
        .map_err(e)?;
        Ok(())
    }

    pub fn upsert_headers(&self, acct: &str, hs: &[MsgHeader]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction().map_err(e)?;
        for h in hs {
            tx.execute(
                "INSERT INTO messages(account_id, uid, from_name, from_addr, subject, date, seen, snippet, has_attach)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(account_id, uid) DO UPDATE SET from_name=excluded.from_name, from_addr=excluded.from_addr,
                   subject=excluded.subject, date=excluded.date, seen=excluded.seen, snippet=excluded.snippet, has_attach=excluded.has_attach",
                params![acct, h.uid, h.from_name, h.from_addr.to_lowercase(), h.subject, h.date, h.seen, h.snippet, h.has_attach],
            )
            .map_err(e)?;
        }
        if let Some(max) = hs.iter().map(|h| h.uid).max() {
            tx.execute(
                "INSERT INTO sync_state(account_id, uidvalidity, max_uid) VALUES(?1, 0, ?2)
                 ON CONFLICT(account_id) DO UPDATE SET max_uid=MAX(max_uid, excluded.max_uid)",
                params![acct, max],
            )
            .map_err(e)?;
        }
        tx.commit().map_err(e)
    }

    pub fn uids(&self, acct: &str) -> Vec<u32> {
        let c = self.c();
        let mut st = c.prepare("SELECT uid FROM messages WHERE account_id=?1 ORDER BY uid").unwrap();
        st.query_map([acct], |r| r.get(0)).unwrap().filter_map(|x| x.ok()).collect()
    }

    pub fn apply_flags(&self, acct: &str, seen: &[(u32, bool)]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction().map_err(e)?;
        for (uid, s) in seen {
            tx.execute("UPDATE messages SET seen=?3 WHERE account_id=?1 AND uid=?2", params![acct, uid, s]).map_err(e)?;
        }
        tx.commit().map_err(e)
    }

    pub fn set_seen(&self, acct: &str, uids: &[u32], seen: bool) -> Result<()> {
        let pairs: Vec<_> = uids.iter().map(|u| (*u, seen)).collect();
        self.apply_flags(acct, &pairs)
    }

    pub fn remove(&self, acct: &str, uids: &[u32]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction().map_err(e)?;
        for uid in uids {
            tx.execute("DELETE FROM messages WHERE account_id=?1 AND uid=?2", params![acct, uid]).map_err(e)?;
        }
        tx.commit().map_err(e)
    }

    pub fn prune_before(&self, acct: &str, cutoff: i64) -> Result<()> {
        self.c().execute("DELETE FROM messages WHERE account_id=?1 AND date<?2", params![acct, cutoff]).map_err(e)?;
        Ok(())
    }

    pub fn list(&self, q: &ListQuery) -> Vec<MsgRow> {
        let mut sql = String::from(
            "SELECT m.account_id, m.uid, m.from_name, m.from_addr, m.subject, m.date, m.seen, m.snippet, m.has_attach,
                    EXISTS(SELECT 1 FROM contacts c WHERE c.email = m.from_addr)
             FROM messages m WHERE 1=1",
        );
        let mut args: Vec<String> = Vec::new();
        if let Some(a) = &q.account_id {
            args.push(a.clone());
            sql += &format!(" AND m.account_id=?{}", args.len());
        }
        match q.filter {
            Filter::All => {}
            Filter::Unread => sql += " AND m.seen=0",
            Filter::Contacts => sql += " AND EXISTS(SELECT 1 FROM contacts c WHERE c.email = m.from_addr)",
        }
        if let Some(f) = &q.from_addr {
            args.push(f.to_lowercase());
            sql += &format!(" AND m.from_addr=?{}", args.len());
        }
        if let Some(text) = q.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(format!("%{}%", text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
            let n = args.len();
            sql += &format!(" AND (m.subject LIKE ?{n} ESCAPE '\\' OR m.from_name LIKE ?{n} ESCAPE '\\' OR m.from_addr LIKE ?{n} ESCAPE '\\')");
        }
        sql += &format!(" ORDER BY m.date DESC, m.uid DESC LIMIT {} OFFSET {}", q.limit, q.offset);
        let c = self.c();
        let mut st = match c.prepare(&sql) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        st.query_map(rusqlite::params_from_iter(args.iter()), |r| {
            Ok(MsgRow {
                account_id: r.get(0)?,
                header: MsgHeader {
                    uid: r.get(1)?,
                    from_name: r.get(2)?,
                    from_addr: r.get(3)?,
                    subject: r.get(4)?,
                    date: r.get(5)?,
                    seen: r.get(6)?,
                    snippet: r.get(7)?,
                    has_attach: r.get(8)?,
                },
                starred_contact: r.get(9)?,
            })
        })
        .map(|it| it.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
    }

    pub fn unread_counts(&self) -> HashMap<String, u32> {
        let c = self.c();
        let mut st = c.prepare("SELECT account_id, COUNT(*) FROM messages WHERE seen=0 GROUP BY account_id").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().filter_map(|x| x.ok()).collect()
    }

    pub fn header(&self, acct: &str, uid: u32) -> Option<MsgHeader> {
        let q = ListQuery { account_id: Some(acct.into()), filter: Filter::All, query: None, from_addr: None, offset: 0, limit: u32::MAX };
        // Small inbox (<= 300 rows per account); a direct lookup keeps one row mapper.
        self.list(&q).into_iter().find(|r| r.header.uid == uid).map(|r| r.header)
    }

    pub fn body(&self, acct: &str, uid: u32) -> Option<String> {
        self.c()
            .query_row("SELECT body FROM messages WHERE account_id=?1 AND uid=?2", params![acct, uid], |r| r.get::<_, Option<String>>(0))
            .optional()
            .ok()
            .flatten()
            .flatten()
    }

    /// Newest mail whose body is not cached yet, skipping mail with attachments (large downloads).
    pub fn uids_without_body(&self, acct: &str, limit: u32) -> Vec<u32> {
        let c = self.c();
        let mut st = c
            .prepare("SELECT uid FROM messages WHERE account_id=?1 AND body IS NULL AND has_attach=0 ORDER BY date DESC, uid DESC LIMIT ?2")
            .unwrap();
        st.query_map(params![acct, limit], |r| r.get(0)).unwrap().filter_map(|x| x.ok()).collect()
    }

    pub fn set_body(&self, acct: &str, uid: u32, json: &str) -> Result<()> {
        self.c().execute("UPDATE messages SET body=?3 WHERE account_id=?1 AND uid=?2", params![acct, uid, json]).map_err(e)?;
        Ok(())
    }

    pub fn delete_account(&self, acct: &str) -> Result<()> {
        let c = self.c();
        c.execute("DELETE FROM messages WHERE account_id=?1", [acct]).map_err(e)?;
        c.execute("DELETE FROM sync_state WHERE account_id=?1", [acct]).map_err(e)?;
        Ok(())
    }

    pub fn contacts(&self, q: Option<&str>) -> Vec<Contact> {
        let c = self.c();
        let pat = format!("%{}%", q.unwrap_or("").trim());
        let mut st = c
            .prepare("SELECT id, name, email, memo, created_at FROM contacts WHERE name LIKE ?1 OR email LIKE ?1 OR memo LIKE ?1 ORDER BY name COLLATE NOCASE")
            .unwrap();
        st.query_map([pat], |r| Ok(Contact { id: r.get(0)?, name: r.get(1)?, email: r.get(2)?, memo: r.get(3)?, created_at: r.get(4)? }))
            .unwrap()
            .filter_map(|x| x.ok())
            .collect()
    }

    /// Insert or update. The email is normalised to lowercase; saving an address that already
    /// exists (any case) updates that contact instead of creating a duplicate.
    pub fn save_contact(&self, id: Option<i64>, name: &str, email: &str, memo: &str) -> Result<Contact> {
        let email = email.trim().to_lowercase();
        if !valid_email(&email) {
            return Err("이메일 주소 형식이 올바르지 않습니다".into());
        }
        let name = if name.trim().is_empty() { email.split('@').next().unwrap_or("").to_string() } else { name.trim().to_string() };
        let now = chrono::Utc::now().timestamp();
        let c = self.c();
        let existing: Option<i64> = c.query_row("SELECT id FROM contacts WHERE email=?1", [&email], |r| r.get(0)).optional().map_err(e)?;
        let target = match (id, existing) {
            (Some(i), Some(x)) if i != x => return Err("같은 이메일의 연락처가 이미 있습니다".into()),
            (Some(i), _) => Some(i),
            (None, x) => x,
        };
        let id = match target {
            Some(i) => {
                c.execute("UPDATE contacts SET name=?2, email=?3, memo=?4 WHERE id=?1", params![i, name, email, memo]).map_err(e)?;
                i
            }
            None => {
                c.execute("INSERT INTO contacts(name, email, memo, created_at) VALUES(?1,?2,?3,?4)", params![name, email, memo, now]).map_err(e)?;
                c.last_insert_rowid()
            }
        };
        c.query_row("SELECT id, name, email, memo, created_at FROM contacts WHERE id=?1", [id], |r| {
            Ok(Contact { id: r.get(0)?, name: r.get(1)?, email: r.get(2)?, memo: r.get(3)?, created_at: r.get(4)? })
        })
        .map_err(e)
    }

    pub fn delete_contact(&self, id: i64) -> Result<()> {
        self.c().execute("DELETE FROM contacts WHERE id=?1", [id]).map_err(e)?;
        Ok(())
    }
}
