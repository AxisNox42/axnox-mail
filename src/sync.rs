//! One INBOX sync pass for one account against the local cache.
use crate::imap_client::MailServer;
use crate::model::{MsgHeader, Result};
use crate::parse::header_from_raw;
use crate::store::Store;

pub const WINDOW_SECS: i64 = 30 * 86_400;
pub const FIRST_SYNC_MAX: usize = 300;

#[derive(Debug, Default)]
pub struct SyncOutcome {
    /// Mail that arrived since the previous sync (empty on a first sync).
    pub new: Vec<MsgHeader>,
    pub first_sync: bool,
}

pub fn sync_account(srv: &mut dyn MailServer, store: &Store, acct: &str, now: i64) -> Result<SyncOutcome> {
    let cutoff = now - WINDOW_SECS;
    let (validity, _) = srv.select_inbox()?;
    let first_sync = match store.sync_state(acct) {
        Some((v, _)) if v == validity => false,
        _ => {
            store.reset_account(acct, validity)?;
            true
        }
    };
    let max_uid = store.sync_state(acct).map(|(_, m)| m).unwrap_or(0);

    let mut candidates = srv.search_since(cutoff)?;
    candidates.sort_unstable();
    if !first_sync {
        candidates.retain(|u| *u > max_uid);
    }
    // Newest first wins when there is more than we keep.
    if candidates.len() > FIRST_SYNC_MAX {
        candidates.drain(..candidates.len() - FIRST_SYNC_MAX);
    }
    let cached_before = store.uids(acct);

    let fetched = if candidates.is_empty() { Vec::new() } else { srv.fetch_headers(&candidates)? };
    let headers: Vec<MsgHeader> = fetched
        .into_iter()
        .map(|(uid, seen, raw)| {
            let mut h = header_from_raw(uid, seen, &raw);
            if h.date == 0 {
                h.date = now;
            }
            h
        })
        .collect();
    store.upsert_headers(acct, &headers)?;

    if !cached_before.is_empty() {
        let flags = srv.fetch_flags(&cached_before)?;
        let alive: std::collections::HashSet<u32> = flags.iter().map(|(u, _)| *u).collect();
        let gone: Vec<u32> = cached_before.iter().copied().filter(|u| !alive.contains(u)).collect();
        store.remove(acct, &gone)?;
        store.apply_flags(acct, &flags)?;
    }
    store.prune_before(acct, cutoff)?;

    let new = if first_sync { Vec::new() } else { headers.into_iter().filter(|h| h.date >= cutoff).collect() };
    Ok(SyncOutcome { new, first_sync })
}
