//! App passwords live only in the Windows Credential Manager (service `axnox-mail`, user = account id).
use crate::model::Result;

pub trait Secrets: Send + Sync {
    fn get(&self, id: &str) -> Option<String>;
    fn set(&self, id: &str, pw: &str) -> Result<()>;
    fn delete(&self, id: &str);
}

pub const SERVICE: &str = "axnox-mail";

pub struct KeyringSecrets;

impl Secrets for KeyringSecrets {
    fn get(&self, id: &str) -> Option<String> {
        keyring::Entry::new(SERVICE, id).ok()?.get_password().ok()
    }
    fn set(&self, id: &str, pw: &str) -> Result<()> {
        keyring::Entry::new(SERVICE, id)
            .and_then(|e| e.set_password(pw))
            .map_err(|e| format!("비밀번호를 자격 증명 관리자에 저장하지 못했습니다: {e}"))
    }
    fn delete(&self, id: &str) {
        if let Ok(e) = keyring::Entry::new(SERVICE, id) {
            let _ = e.delete_credential();
        }
    }
}
