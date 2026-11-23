//! Plain data types shared by the core and the Tauri shell.
use serde::{Deserialize, Serialize};

/// Error text shown to the user as-is (Korean).
pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Gmail,
    Naver,
}

impl Provider {
    pub fn host(self) -> &'static str {
        match self {
            Provider::Gmail => "imap.gmail.com",
            Provider::Naver => "imap.naver.com",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Provider::Gmail => "Gmail",
            Provider::Naver => "네이버",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub provider: Provider,
    pub email: String,
    pub name: String,
    pub color: String,
    #[serde(default = "yes")]
    pub notify: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub interval_min: u32,
    pub notify: bool,
    pub notify_contacts_only: bool,
    pub autostart: bool,
    /// Load remote images in every mail without asking (off = blocked until "이미지 표시").
    pub show_images: bool,
    /// App colours: "dark" (default), "light", or "system" (follow Windows). Anything else reads as dark.
    #[serde(deserialize_with = "theme_or_dark")]
    pub theme: String,
    /// Font family for the app ("" = built-in default). Plain family name, never CSS.
    pub font: String,
    /// Whole-window zoom in percent, one of `ZOOMS`.
    pub zoom: u32,
    /// Fields this version doesn't know (written by a newer or older build). Kept and written back
    /// unchanged, so running an older build never wipes settings it can't show.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

pub const ZOOMS: [u32; 7] = [80, 90, 100, 110, 125, 150, 175];

/// Keeps a font family name safe to put inside a CSS string: drops quotes, backslashes, `;{}<>`
/// and control characters, trims, caps the length. Unusable input becomes "" (default font).
pub fn clean_font(name: &str) -> String {
    let s: String = name.chars().filter(|c| !c.is_control() && !"\"'`;{}<>\\".contains(*c)).take(80).collect();
    s.trim().to_string()
}

pub const THEMES: [&str; 3] = ["dark", "light", "system"];

fn theme_or_dark<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    let s = Option::<String>::deserialize(d)?.unwrap_or_default();
    Ok(if THEMES.contains(&s.as_str()) { s } else { "dark".into() })
}

impl Default for Settings {
    fn default() -> Self {
        Settings { interval_min: 3, notify: true, notify_contacts_only: false, autostart: false, show_images: false, theme: "dark".into(), font: String::new(), zoom: 100, extra: Default::default() }
    }
}

pub const INTERVALS: [u32; 5] = [1, 3, 5, 10, 30];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MsgHeader {
    pub uid: u32,
    pub from_name: String,
    pub from_addr: String,
    pub subject: String,
    /// Unix seconds.
    pub date: i64,
    pub seen: bool,
    pub snippet: String,
    pub has_attach: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MsgRow {
    pub account_id: String,
    #[serde(flatten)]
    pub header: MsgHeader,
    pub starred_contact: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub memo: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    All,
    Unread,
    Contacts,
}

#[derive(Debug, Clone)]
pub struct ListQuery {
    pub account_id: Option<String>,
    pub filter: Filter,
    pub query: Option<String>,
    pub from_addr: Option<String>,
    pub offset: u32,
    pub limit: u32,
}
