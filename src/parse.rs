//! MIME → list header / reading-pane body. Never panics on malformed input.
use crate::model::MsgHeader;
use base64::Engine;
use mail_parser::{Message, MessageParser, MessagePart, MimeHeaders};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attach {
    pub name: String,
    pub size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Body {
    pub html: Option<String>,
    pub text: Option<String>,
    pub attachments: Vec<Attach>,
    pub has_remote_images: bool,
}

const SNIPPET_LEN: usize = 120;

pub fn snippet(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(SNIPPET_LEN).collect()
}

fn parse(raw: &[u8]) -> Option<Message<'_>> {
    MessageParser::default().parse(raw)
}

/// An inline part referenced from the HTML by `cid:` is part of the body, not a user attachment.
fn is_inline_image(p: &MessagePart) -> bool {
    p.content_id().is_some() && p.content_type().map(|c| c.ctype().eq_ignore_ascii_case("image")).unwrap_or(false)
}

fn real_attachments<'a>(m: &'a Message<'a>) -> impl Iterator<Item = &'a MessagePart<'a>> {
    m.attachments().filter(|p| !is_inline_image(p))
}

pub fn header_from_raw(uid: u32, seen: bool, raw: &[u8]) -> MsgHeader {
    let mut h = MsgHeader {
        uid,
        from_name: String::new(),
        from_addr: String::new(),
        subject: "(제목 없음)".into(),
        date: 0,
        seen,
        snippet: String::new(),
        has_attach: false,
    };
    let Some(m) = parse(raw) else { return h };
    if let Some(a) = m.from().and_then(|f| f.first()) {
        h.from_addr = a.address().unwrap_or("").trim().to_lowercase();
        h.from_name = a.name().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&h.from_addr).to_string();
    }
    if let Some(s) = m.subject().map(str::trim).filter(|s| !s.is_empty()) {
        h.subject = s.to_string();
    }
    h.date = m.date().map(|d| d.to_timestamp()).unwrap_or(0);
    h.snippet = m.body_text(0).map(|t| snippet(&t)).unwrap_or_default();
    h.has_attach = real_attachments(&m).next().is_some();
    h
}

/// One regex per tag: Rust's regex has no backreferences to match the same closing tag.
static DANGEROUS_BLOCK: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    ["script", "style\\b[^>]*>\\s*@import", "iframe", "object", "embed", "frameset", "applet"]
        .iter()
        .map(|t| {
            let close = t.split('\\').next().unwrap();
            Regex::new(&format!(r"(?is)<{t}\b.*?(</\s*{close}\s*>|\z)")).unwrap()
        })
        .collect()
});
static DANGEROUS_SINGLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<(script|iframe|object|embed|meta|base|link)\b[^>]*>").unwrap());
static EVENT_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)\s+on[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).unwrap());
static JS_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)(href|src)\s*=\s*(["']?)\s*javascript:[^"'\s>]*"#).unwrap());
static CID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)cid:([^"'\s)>]+)"#).unwrap());
static REMOTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)((src|background|poster)\s*=\s*["']?\s*(https?:)?//)|(url\(\s*["']?\s*(https?:)?//)"#).unwrap());

/// Strip scripts/event handlers (the reading pane's sandbox blocks them too; this is belt and braces).
fn sanitize(html: &str) -> String {
    let mut s = html.to_string();
    for re in DANGEROUS_BLOCK.iter() {
        s = re.replace_all(&s, "").into_owned();
    }
    let s = DANGEROUS_SINGLE.replace_all(&s, "");
    let s = EVENT_ATTR.replace_all(&s, "");
    JS_URL.replace_all(&s, "$1=$2#").into_owned()
}

fn inline_cids(html: &str, m: &Message) -> String {
    CID.replace_all(html, |c: &regex::Captures| {
        let want = c[1].trim_matches(|ch| ch == '<' || ch == '>');
        m.attachments()
            .find(|p| p.content_id().map(|id| id.trim_matches(|ch| ch == '<' || ch == '>') == want).unwrap_or(false))
            .map(|p| {
                let ct = p.content_type().map(|c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or("octet-stream"))).unwrap_or("application/octet-stream".into());
                format!("data:{ct};base64,{}", base64::engine::general_purpose::STANDARD.encode(p.contents()))
            })
            .unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}

pub fn body_from_raw(raw: &[u8]) -> Body {
    let empty = Body { html: None, text: None, attachments: vec![], has_remote_images: false };
    let Some(m) = parse(raw) else { return empty };
    // Only a real text/html part counts as HTML; mail-parser would otherwise synthesise HTML from plain text.
    let html = m.html_bodies().find(|p| p.is_text_html()).and_then(|p| p.text_contents()).map(|h| inline_cids(&sanitize(h), &m));
    let text = m.text_bodies().find(|p| p.is_text() && !p.is_text_html()).and_then(|p| p.text_contents()).map(str::to_string);
    let text = text.or_else(|| if html.is_none() { m.body_text(0).map(|t| t.into_owned()) } else { None });
    let attachments = real_attachments(&m)
        .map(|p| Attach { name: p.attachment_name().unwrap_or("첨부파일").to_string(), size: p.len() })
        .collect();
    let has_remote_images = html.as_deref().map(|h| REMOTE.is_match(h)).unwrap_or(false);
    Body { html, text, attachments, has_remote_images }
}
