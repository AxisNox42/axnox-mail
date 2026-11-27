//! Installed font families (DirectWrite on Windows, Core Text on macOS), for the font picker. `name` is what CSS uses (English
//! family name); `label` is the Korean name when the font has one (맑은 고딕), so search finds either.
use serde::Serialize;

#[derive(Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FontFamily {
    pub label: String,
    pub name: String,
}

#[cfg(windows)]
pub fn list() -> Result<Vec<FontFamily>, String> {
    use windows::Win32::Graphics::DirectWrite::*;
    use windows::core::{BOOL, HSTRING};

    let err = |e: windows::core::Error| format!("글꼴 목록을 읽지 못했습니다: {e}");
    let mut out = Vec::new();
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(err)?;
        let mut coll = None;
        factory.GetSystemFontCollection(&mut coll, false).map_err(err)?;
        let coll = coll.ok_or("글꼴 목록을 읽지 못했습니다")?;
        for i in 0..coll.GetFontFamilyCount() {
            let Ok(fam) = coll.GetFontFamily(i) else { continue };
            let Ok(names) = fam.GetFamilyNames() else { continue };
            let at = |idx: u32| -> Option<String> {
                let len = names.GetStringLength(idx).ok()? as usize;
                let mut buf = vec![0u16; len + 1];
                names.GetString(idx, &mut buf).ok()?;
                Some(String::from_utf16_lossy(&buf[..len]))
            };
            let get = |locale: &str| -> Option<String> {
                let (mut idx, mut exists) = (0u32, BOOL(0));
                names.FindLocaleName(&HSTRING::from(locale), &mut idx, &mut exists).ok()?;
                if exists.as_bool() { at(idx) } else { None }
            };
            let Some(name) = get("en-us").or_else(|| at(0)).filter(|n| !n.is_empty()) else { continue };
            if name.starts_with('@') {
                continue; // vertical-writing duplicates
            }
            let label = get("ko-kr").unwrap_or_else(|| name.clone());
            out.push(FontFamily { label, name });
        }
    }
    out.sort();
    out.dedup_by(|a, b| a.name == b.name);
    Ok(out)
}

/// macOS: Core Text family names. Names starting with "." are hidden system fonts.
#[cfg(target_os = "macos")]
pub fn list() -> Result<Vec<FontFamily>, String> {
    let names = core_text::font_manager::copy_available_font_family_names();
    let mut out: Vec<FontFamily> = names
        .iter()
        .map(|n| n.to_string())
        .filter(|n| !n.is_empty() && !n.starts_with('.'))
        .map(|name| FontFamily { label: name.clone(), name })
        .collect();
    out.sort();
    out.dedup_by(|a, b| a.name == b.name);
    Ok(out)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn list() -> Result<Vec<FontFamily>, String> {
    Ok(Vec::new())
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn lists_installed_fonts_with_korean_names() {
        let fonts = super::list().unwrap();
        assert!(fonts.len() > 20, "only {} fonts", fonts.len());
        let malgun = fonts.iter().find(|f| f.name == "Malgun Gothic").expect("Malgun Gothic ships with Windows");
        assert_eq!(malgun.label, "맑은 고딕");
        assert!(fonts.iter().all(|f| !f.name.starts_with('@') && !f.name.is_empty()));
        println!("{} fonts, e.g. {:?}", fonts.len(), fonts.iter().take(5).map(|f| &f.label).collect::<Vec<_>>());
    }
}
