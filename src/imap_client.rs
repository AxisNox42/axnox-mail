//! The IMAP boundary. `MailServer` is what sync/service use; `connect` returns the real
//! TLS implementation, tests use an in-memory fake.
use crate::model::{Provider, Result};
use imap::types::{Flag, NameAttribute};
use native_tls::{TlsConnector, TlsStream};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub trait MailServer {
    /// (uidvalidity, exists)
    fn select_inbox(&mut self) -> Result<(u32, u32)>;
    /// UIDs of INBOX mail whose internal date is on/after `since_unix`'s day.
    fn search_since(&mut self, since_unix: i64) -> Result<Vec<u32>>;
    /// (uid, seen, raw header + first part of the text)
    fn fetch_headers(&mut self, uids: &[u32]) -> Result<Vec<(u32, bool, Vec<u8>)>>;
    /// Only UIDs still on the server are returned.
    fn fetch_flags(&mut self, uids: &[u32]) -> Result<Vec<(u32, bool)>>;
    fn fetch_body(&mut self, uid: u32) -> Result<Vec<u8>>;
    fn set_seen(&mut self, uids: &[u32], seen: bool) -> Result<()>;
    fn move_to_trash(&mut self, uids: &[u32]) -> Result<()>;
    fn logout(&mut self);
}

/// Servers send non-ASCII names in modified UTF-7 (휴지통 = `&1zTJwNG1-`); both spellings are listed.
const TRASH_NAMES: [&str; 6] = ["[Gmail]/&1zTJwNG1-", "[Gmail]/휴지통", "[Gmail]/Trash", "Deleted Messages", "&1zTJwNG1-", "휴지통"];

/// `\Trash` special-use attribute wins; otherwise the first known name (in `TRASH_NAMES` order).
pub fn find_trash(folders: &[(String, Vec<String>)]) -> Option<String> {
    if let Some((n, _)) = folders.iter().find(|(_, a)| a.iter().any(|x| x.eq_ignore_ascii_case("\\Trash"))) {
        return Some(n.clone());
    }
    TRASH_NAMES.iter().find_map(|t| folders.iter().find(|(n, _)| n == t).map(|(n, _)| n.clone()))
}

fn uid_set(uids: &[u32]) -> String {
    uids.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",")
}

const CHUNK: usize = 100;
const TIMEOUT: Duration = Duration::from_secs(30);

type Session = imap::Session<TlsStream<TcpStream>>;

pub struct ImapServer {
    s: Session,
}

fn net(e: impl std::fmt::Display) -> String {
    format!("연결 실패: {e}")
}

/// Login names to try in order. Naver's IMAP login is the Naver ID; the full address is tried first
/// and the bare ID second, so either form typed by the user works.
pub fn login_names(provider: Provider, email: &str) -> Vec<String> {
    let email = email.trim().to_string();
    match (provider, email.split_once('@')) {
        (Provider::Naver, Some((id, _))) => vec![email.clone(), id.to_string()],
        _ => vec![email],
    }
}

/// Turns the server's refusal text into a Korean explanation, keeping the server's words at the end.
/// Always starts with "로그인 실패" so the account shows the login-failed state.
pub fn login_error(provider: Provider, email: &str, server: &str) -> String {
    let s = server.to_lowercase();
    let hint = match provider {
        Provider::Gmail if s.contains("application-specific password required") => {
            "앱 비밀번호가 아니라 일반 비밀번호가 입력됐습니다. Google 계정 → 앱 비밀번호에서 16자리 비밀번호를 만들어 넣으세요".to_string()
        }
        Provider::Gmail if s.contains("web browser") || s.contains("webalert") || s.contains("web login") => {
            "Google이 보안 확인을 요구합니다. 브라우저에서 이 계정으로 Gmail에 로그인해 확인한 뒤 다시 시도하세요".to_string()
        }
        Provider::Gmail if s.contains("authenticationfailed") || s.contains("invalid credentials") => format!(
            "앱 비밀번호가 맞지 않습니다. 비밀번호를 {email} 계정에서 만들었는지 확인하세요 (브라우저에 다른 Google 계정으로 로그인된 채 만들면 그 계정용 비밀번호가 됩니다). Google 비밀번호를 바꾸면 기존 앱 비밀번호는 모두 취소됩니다"
        ),
        Provider::Gmail => "Gmail이 로그인을 거부했습니다".to_string(),
        Provider::Naver => "네이버 메일 환경설정에서 IMAP/SMTP 사용이 켜져 있는지, 2단계 인증을 쓰면 애플리케이션 비밀번호를 넣었는지 확인하세요".to_string(),
    };
    format!("로그인 실패: {hint} (서버 응답: {})", server.trim())
}

pub fn connect(provider: Provider, email: &str, password: &str) -> Result<Box<dyn MailServer + Send>> {
    let mut last = String::new();
    for user in login_names(provider, email) {
        match connect_as(provider, &user, password) {
            Ok(s) => return Ok(s),
            Err(e) if e.starts_with("로그인 실패") => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

fn connect_as(provider: Provider, user: &str, password: &str) -> Result<Box<dyn MailServer + Send>> {
    let host = provider.host();
    let addr = (host, 993).to_socket_addrs().map_err(net)?.next().ok_or_else(|| net("주소를 찾을 수 없습니다"))?;
    let tcp = TcpStream::connect_timeout(&addr, TIMEOUT).map_err(net)?;
    tcp.set_read_timeout(Some(TIMEOUT)).map_err(net)?;
    tcp.set_write_timeout(Some(TIMEOUT)).map_err(net)?;
    let tls = TlsConnector::new().map_err(net)?.connect(host, tcp).map_err(net)?;
    let mut client = imap::Client::new(tls);
    client.read_greeting().map_err(net)?;
    let s = client.login(user, password.trim()).map_err(|(e, _)| match e {
        imap::Error::No(msg) | imap::Error::Bad(msg) => login_error(provider, user, &msg),
        other => net(other),
    })?;
    Ok(Box::new(ImapServer { s }))
}

impl ImapServer {
    fn trash(&mut self) -> Result<String> {
        let names = self.s.list(Some(""), Some("*")).map_err(net)?;
        let folders: Vec<(String, Vec<String>)> = names
            .iter()
            .map(|n| {
                let attrs = n
                    .attributes()
                    .iter()
                    .filter_map(|a| match a {
                        NameAttribute::Custom(c) => Some(c.to_string()),
                        _ => None,
                    })
                    .collect();
                (n.name().to_string(), attrs)
            })
            .collect();
        find_trash(&folders).ok_or_else(|| "휴지통 폴더를 찾지 못했습니다".to_string())
    }
}

impl MailServer for ImapServer {
    fn select_inbox(&mut self) -> Result<(u32, u32)> {
        let mb = self.s.select("INBOX").map_err(net)?;
        Ok((mb.uid_validity.unwrap_or(0), mb.exists))
    }

    fn search_since(&mut self, since_unix: i64) -> Result<Vec<u32>> {
        let d = chrono::DateTime::from_timestamp(since_unix, 0).unwrap_or_default().format("%d-%b-%Y");
        let mut v: Vec<u32> = self.s.uid_search(format!("SINCE {d}")).map_err(net)?.into_iter().collect();
        v.sort_unstable();
        Ok(v)
    }

    fn fetch_headers(&mut self, uids: &[u32]) -> Result<Vec<(u32, bool, Vec<u8>)>> {
        let mut out = Vec::new();
        for chunk in uids.chunks(CHUNK) {
            let fs = self.s.uid_fetch(uid_set(chunk), "(UID FLAGS BODY.PEEK[HEADER] BODY.PEEK[TEXT]<0.4096>)").map_err(net)?;
            for f in fs.iter() {
                let Some(uid) = f.uid else { continue };
                let mut raw = f.header().unwrap_or_default().to_vec();
                raw.extend_from_slice(f.text().unwrap_or_default());
                out.push((uid, f.flags().contains(&Flag::Seen), raw));
            }
        }
        Ok(out)
    }

    fn fetch_flags(&mut self, uids: &[u32]) -> Result<Vec<(u32, bool)>> {
        let mut out = Vec::new();
        for chunk in uids.chunks(CHUNK * 3) {
            let fs = self.s.uid_fetch(uid_set(chunk), "(UID FLAGS)").map_err(net)?;
            out.extend(fs.iter().filter_map(|f| f.uid.map(|u| (u, f.flags().contains(&Flag::Seen)))));
        }
        // A UID FETCH of a set like "5" may return the highest UID when 5 is gone; keep only asked ones.
        out.retain(|(u, _)| uids.contains(u));
        Ok(out)
    }

    fn fetch_body(&mut self, uid: u32) -> Result<Vec<u8>> {
        let fs = self.s.uid_fetch(uid.to_string(), "(UID BODY.PEEK[])").map_err(net)?;
        fs.iter()
            .find(|f| f.uid == Some(uid))
            .and_then(|f| f.body())
            .map(|b| b.to_vec())
            .ok_or_else(|| "메일이 서버에 없습니다 (다른 곳에서 삭제됨)".to_string())
    }

    fn set_seen(&mut self, uids: &[u32], seen: bool) -> Result<()> {
        let op = if seen { "+FLAGS.SILENT (\\Seen)" } else { "-FLAGS.SILENT (\\Seen)" };
        self.s.uid_store(uid_set(uids), op).map_err(net)?;
        Ok(())
    }

    fn move_to_trash(&mut self, uids: &[u32]) -> Result<()> {
        let trash = self.trash()?;
        let set = uid_set(uids);
        let caps = self.s.capabilities().map_err(net)?;
        let (has_move, has_uidplus) = (caps.has_str("MOVE"), caps.has_str("UIDPLUS"));
        drop(caps);
        if has_move {
            self.s.uid_mv(&set, &trash).map_err(net)?;
        } else {
            self.s.uid_copy(&set, &trash).map_err(net)?;
            self.s.uid_store(&set, "+FLAGS.SILENT (\\Deleted)").map_err(net)?;
            if has_uidplus {
                self.s.uid_expunge(&set).map_err(net)?;
            } else {
                self.s.expunge().map_err(net)?;
            }
        }
        Ok(())
    }

    fn logout(&mut self) {
        let _ = self.s.logout();
    }
}
