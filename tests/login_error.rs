use axnox_mail::imap_client::login_error;
use axnox_mail::model::Provider;

#[test]
fn gmail_invalid_credentials_hints_wrong_account() {
    let e = login_error(Provider::Gmail, "b@gmail.com", "[AUTHENTICATIONFAILED] Invalid credentials (Failure)");
    assert!(e.starts_with("로그인 실패"), "status must stay 'auth': {e}");
    assert!(e.contains("b@gmail.com"), "names the account the password must come from: {e}");
    assert!(e.contains("Invalid credentials"), "keeps the server's own words: {e}");
}

#[test]
fn gmail_normal_password_used() {
    let e = login_error(Provider::Gmail, "a@gmail.com", "[ALERT] Application-specific password required: https://support.google.com/accounts/answer/185833 (Failure)");
    assert!(e.starts_with("로그인 실패"));
    assert!(e.contains("일반 비밀번호"), "{e}");
}

#[test]
fn gmail_web_login_required() {
    let e = login_error(Provider::Gmail, "a@gmail.com", "[ALERT] Please log in via your web browser: https://support.google.com/mail/accounts/answer/78754 (Failure)");
    assert!(e.contains("브라우저"), "{e}");
}

#[test]
fn naver_failure_mentions_imap_setting() {
    let e = login_error(Provider::Naver, "me@naver.com", "LOGIN failed");
    assert!(e.starts_with("로그인 실패"));
    assert!(e.contains("IMAP"), "{e}");
    assert!(e.contains("LOGIN failed"));
}

#[test]
fn unknown_message_is_passed_through() {
    let e = login_error(Provider::Gmail, "a@gmail.com", "something new");
    assert!(e.starts_with("로그인 실패") && e.contains("something new"), "{e}");
}
