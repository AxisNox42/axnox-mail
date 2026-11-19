use axnox_mail::parse::*;

const UTF8_B: &str = "From: =?UTF-8?B?6rmA7LKg7IiY?= <kim@naver.com>\r\nSubject: =?UTF-8?B?7ZqM7J2YIOydvOyglQ==?=\r\nDate: Wed, 18 Nov 2026 14:20:00 +0900\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n안녕하세요\r\n   내일   회의\r\n입니다.\r\n";

const EUC_KR: &str = "From: =?EUC-KR?B?x9GxuQ==?= <news@daum.net>\r\nSubject: =?EUC-KR?B?x9GxuQ==?=\r\nDate: Wed, 18 Nov 2026 10:00:00 +0900\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nbody\r\n";

const NO_NAME: &str = "From: alerts@shop.com\r\nSubject: hi\r\nDate: Wed, 18 Nov 2026 10:00:00 +0000\r\n\r\nx\r\n";

const MULTI: &str = "From: A <a@b.com>\r\nSubject: multi\r\nDate: Wed, 18 Nov 2026 10:00:00 +0000\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"XX\"\r\n\r\n--XX\r\nContent-Type: multipart/alternative; boundary=\"YY\"\r\n\r\n--YY\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nplain version\r\n--YY\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p onclick=\"evil()\">html <b>version</b></p><script>alert(1)</script><img src=\"https://track.example/p.gif\"><img src=\"cid:logo1\">\r\n--YY--\r\n--XX\r\nContent-Type: image/png\r\nContent-ID: <logo1>\r\nContent-Disposition: inline\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n--XX\r\nContent-Type: application/pdf; name=\"보고서.pdf\"\r\nContent-Disposition: attachment; filename=\"report.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjQKJcfsj6IK\r\n--XX--\r\n";

#[test]
fn decodes_utf8_b_subject() {
    let h = header_from_raw(3, false, UTF8_B.as_bytes());
    assert_eq!(h.uid, 3);
    assert_eq!(h.subject, "회의 일정");
    assert_eq!(h.from_name, "김철수");
    assert_eq!(h.from_addr, "kim@naver.com");
    // 2026-11-18 14:20 +09:00 = 05:20 UTC
    assert_eq!(h.date, chrono::DateTime::parse_from_rfc3339("2026-11-18T14:20:00+09:00").unwrap().timestamp());
    assert!(!h.seen);
}

#[test]
fn decodes_euc_kr_subject() {
    let h = header_from_raw(1, true, EUC_KR.as_bytes());
    assert_eq!(h.subject, "한국");
    assert_eq!(h.from_name, "한국");
}

#[test]
fn from_name_falls_back_to_address() {
    let h = header_from_raw(1, true, NO_NAME.as_bytes());
    assert_eq!(h.from_name, "alerts@shop.com");
    assert_eq!(h.from_addr, "alerts@shop.com");
}

#[test]
fn missing_subject_gets_placeholder_and_garbage_does_not_panic() {
    let h = header_from_raw(9, false, b"From: a@b.com\r\n\r\nx");
    assert_eq!(h.subject, "(제목 없음)");
    let g = header_from_raw(10, false, &[0xff, 0x00, 0x13]);
    assert_eq!(g.uid, 10);
    let b = body_from_raw(&[0xff, 0x00]);
    assert!(b.html.is_none());
}

#[test]
fn multipart_prefers_html_keeps_text() {
    let b = body_from_raw(MULTI.as_bytes());
    assert!(b.html.as_deref().unwrap().contains("<b>version</b>"));
    assert!(b.text.as_deref().unwrap().contains("plain version"));
    let h = header_from_raw(1, false, MULTI.as_bytes());
    assert!(h.has_attach);
    assert!(h.snippet.contains("plain version"));
}

#[test]
fn lists_attachment_names_and_sizes() {
    let b = body_from_raw(MULTI.as_bytes());
    assert_eq!(b.attachments.len(), 1, "inline cid image is not an attachment");
    assert_eq!(b.attachments[0].name, "report.pdf");
    assert!(b.attachments[0].size > 0);
}

#[test]
fn html_body_blocks_remote_images() {
    let b = body_from_raw(MULTI.as_bytes());
    let html = b.html.unwrap();
    assert!(!html.contains("<script"));
    assert!(!html.contains("alert(1)"));
    assert!(!html.to_lowercase().contains("onclick"));
    assert!(html.contains("src=\"data:image/png;base64,"), "cid image inlined: {html}");
    assert!(b.has_remote_images);
    let plain = body_from_raw(UTF8_B.as_bytes());
    assert!(!plain.has_remote_images);
    assert!(plain.html.is_none());
}

#[test]
fn snippet_collapses_whitespace_and_truncates() {
    assert_eq!(snippet("안녕하세요\r\n   내일   회의\r\n입니다."), "안녕하세요 내일 회의 입니다.");
    let long = "가".repeat(300);
    assert_eq!(snippet(&long).chars().count(), 120);
}
