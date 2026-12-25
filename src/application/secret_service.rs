//! The secrets Sanshain stores but has to send on (san-1078): the LDAP bind
//! password, the OIDC client secret and the webhook secrets.
//!
//! Without `SANSHAIN_SECRET_KEY` they are stored in clear text, as before. With
//! a key they are sealed (`enc:v1:<base64>`), and a check value sealed with the
//! same key tells at start whether the key is the one they were sealed with.
//! A missing or wrong key does not stop the service: what needs a secret stops
//! (directory and OIDC sign-in, webhook deliveries) and the admin page says why.
//!
//! The keyring is process-wide: the start installs it once, and the auth and
//! webhook code read and write through [`seal_secret`] and [`open_secret`]
//! instead of carrying a key through every call.

use crate::domain::models::{AppError, LdapConfig, OidcConfig};
use crate::domain::ports::{SecretCipher, SpecRepository};
use base64::Engine;
use serde::Serialize;
use std::sync::{Arc, RwLock};

/// The prefix of a sealed value; anything else is clear text.
pub const SEALED_PREFIX: &str = "enc:v1:";
/// The setting holding the check value; empty or absent while nothing is sealed.
pub const SECRET_KEY_CHECK_SETTING: &str = "secret_key_check";
const CHECK_TEXT: &str = "sanshain-secret-key-check";

/// Where the stored secrets stand with the configured key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyState {
    /// No key, nothing sealed: clear text, as before 2.24.0.
    Off,
    /// The key is the one the secrets are sealed with.
    Ok,
    /// Secrets are sealed, but no key is configured.
    Missing,
    /// A key is configured, but not the one the secrets are sealed with.
    Wrong,
}

/// The key the secrets are sealed with now, the one they may still be sealed
/// with during a rotation, and how the stored secrets stand.
#[derive(Clone)]
pub struct Keyring {
    current: Option<Arc<dyn SecretCipher>>,
    previous: Option<Arc<dyn SecretCipher>>,
    state: KeyState,
}

impl Keyring {
    pub const fn off() -> Self {
        Self {
            current: None,
            previous: None,
            state: KeyState::Off,
        }
    }

    pub fn new(
        current: Option<Arc<dyn SecretCipher>>,
        previous: Option<Arc<dyn SecretCipher>>,
        state: KeyState,
    ) -> Self {
        Self {
            current,
            previous,
            state,
        }
    }

    /// `plain` as it is stored: sealed with the current key, or clear text
    /// without one.
    pub fn seal(&self, plain: &str) -> Result<String, AppError> {
        match &self.current {
            Some(cipher) => {
                let sealed = cipher
                    .seal(plain.as_bytes())
                    .map_err(|e| AppError::Internal(format!("sealing a secret failed: {e}")))?;
                Ok(format!(
                    "{SEALED_PREFIX}{}",
                    base64::engine::general_purpose::STANDARD.encode(sealed)
                ))
            }
            None => Ok(plain.to_string()),
        }
    }

    /// The plain text of a stored secret; `None` when it is sealed and no
    /// configured key opens it.
    pub fn open(&self, stored: &str) -> Option<String> {
        let Some(body) = stored.strip_prefix(SEALED_PREFIX) else {
            return Some(stored.to_string());
        };
        let sealed = base64::engine::general_purpose::STANDARD
            .decode(body)
            .ok()?;
        [&self.current, &self.previous]
            .into_iter()
            .flatten()
            .find_map(|cipher| cipher.open(&sealed).ok())
            .and_then(|plain| String::from_utf8(plain).ok())
    }

    pub fn state(&self) -> KeyState {
        self.state
    }
}

static KEYRING: RwLock<Keyring> = RwLock::new(Keyring::off());

/// Held by everything that writes a stored secret: the start's reseal, the
/// rotation, and each save of a secret (san-1084). A save during a rotation
/// waits for it instead of being overwritten by the resealed old value. The
/// service runs as exactly one instance, so a lock in memory is enough.
static SECRET_WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Takes the lock every write of a stored secret holds until the write and
/// its [`secret_entered`] are done.
pub async fn lock_secret_writes() -> tokio::sync::MutexGuard<'static, ()> {
    SECRET_WRITES.lock().await
}

fn keyring() -> Keyring {
    KEYRING
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Makes `ring` the keyring of the process.
pub fn install_keyring(ring: Keyring) {
    *KEYRING
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = ring;
}

/// `plain` as it is stored, by the keyring of the process.
///
/// A value that is still sealed (kept because no key opened it) is stored as
/// it is, so a save during a key outage never destroys it.
pub fn seal_secret(plain: &str) -> Result<String, AppError> {
    if is_sealed(plain) {
        return Ok(plain.to_string());
    }
    keyring().seal(plain)
}

/// Whether `value` is a sealed secret no configured key opened.
pub fn is_sealed(value: &str) -> bool {
    value.starts_with(SEALED_PREFIX)
}

/// Refuses a secret a caller submitted that looks sealed. Only a value read
/// from storage may pass through sealed: a ciphertext copied from a backup and
/// sent with another server's address would be opened and handed to it.
pub fn refuse_submitted_sealed(submitted: Option<&str>) -> Result<(), AppError> {
    if submitted.is_some_and(is_sealed) {
        return Err(AppError::BadRequest(format!(
            "A secret may not start with '{SEALED_PREFIX}': enter it in clear text."
        )));
    }
    Ok(())
}

/// A stored secret in clear text, by the keyring of the process; `None` when
/// its key is missing or wrong.
pub fn open_secret(stored: &str) -> Option<String> {
    keyring().open(stored)
}

/// Where the stored secrets stand, for the admin page's banner.
pub fn secret_key_state() -> KeyState {
    keyring().state()
}

/// Reads the check value and installs the keyring for `cipher` (the key of
/// `SANSHAIN_SECRET_KEY`, or none). A key seen for the first time seals every
/// stored secret; a known key seals what was stored in clear text meanwhile.
pub async fn init_secret_key(
    repo: &impl SpecRepository,
    cipher: Option<Arc<dyn SecretCipher>>,
) -> Result<KeyState, AppError> {
    init_secret_key_rotating(repo, cipher, None).await
}

/// [`init_secret_key`] with `old`, the key of `SANSHAIN_SECRET_KEY_OLD`
/// (san-1086): when the check value opens with it, the start reseals every
/// stored secret from `old` to `cipher`, the rotation by restart. An old key
/// without a new one is always Wrong: it is there to reseal, not to run on.
pub async fn init_secret_key_rotating(
    repo: &impl SpecRepository,
    cipher: Option<Arc<dyn SecretCipher>>,
    old: Option<Arc<dyn SecretCipher>>,
) -> Result<KeyState, AppError> {
    let _writes = lock_secret_writes().await;
    let check = repo
        .get_setting(SECRET_KEY_CHECK_SETTING)
        .await?
        .filter(|c| !c.is_empty());
    let Some(new) = cipher else {
        let state = match (&old, &check) {
            (Some(_), _) => KeyState::Wrong,
            (None, None) => KeyState::Off,
            (None, Some(_)) => KeyState::Missing,
        };
        install_keyring(Keyring::new(None, None, state));
        match state {
            KeyState::Wrong => tracing::warn!(
                "SANSHAIN_SECRET_KEY_OLD is set without SANSHAIN_SECRET_KEY: set the new key beside it; until then directory and OIDC sign-in and webhook deliveries stop"
            ),
            KeyState::Missing => tracing::warn!(
                "Stored secrets are sealed, but SANSHAIN_SECRET_KEY is not set: directory and OIDC sign-in and webhook deliveries stop until it is"
            ),
            KeyState::Off | KeyState::Ok => {}
        }
        return Ok(state);
    };
    let opens_check = |key: &Arc<dyn SecretCipher>, check: &str| {
        Keyring::new(Some(key.clone()), None, KeyState::Ok)
            .open(check)
            .as_deref()
            == Some(CHECK_TEXT)
    };
    // The state, and the key the stored secrets may still be sealed with
    // while this start reseals them with the new one.
    let (state, previous) = match &check {
        // No check value, but values sealed before it was cleared must open,
        // or the key is not theirs (san-1084).
        None => {
            if old.is_some() {
                tracing::warn!(
                    "SANSHAIN_SECRET_KEY_OLD was not needed: no check value is stored, the stored secrets are sealed with SANSHAIN_SECRET_KEY now"
                );
            }
            let ring = Keyring::new(Some(new.clone()), old.clone(), KeyState::Ok);
            if all_secrets_open(repo, &ring).await? {
                (KeyState::Ok, old)
            } else {
                (KeyState::Wrong, None)
            }
        }
        Some(check) if opens_check(&new, check) => {
            if old.is_some() {
                tracing::warn!(
                    "SANSHAIN_SECRET_KEY_OLD can be removed: the stored secrets are sealed with SANSHAIN_SECRET_KEY"
                );
            }
            (KeyState::Ok, None)
        }
        Some(check) if old.as_ref().is_some_and(|o| opens_check(o, check)) => {
            tracing::info!(
                "Resealing the stored secrets from SANSHAIN_SECRET_KEY_OLD to SANSHAIN_SECRET_KEY"
            );
            (KeyState::Ok, old)
        }
        Some(_) => (KeyState::Wrong, None),
    };
    // A secret entered again under another key while the state was Wrong
    // stays unreadable: the key is not the one of every secret (san-1084).
    let state = if state == KeyState::Ok
        && !all_secrets_open(
            repo,
            &Keyring::new(Some(new.clone()), previous.clone(), KeyState::Ok),
        )
        .await?
    {
        KeyState::Wrong
    } else {
        state
    };
    if state == KeyState::Ok {
        let ring = Keyring::new(Some(new.clone()), previous, KeyState::Ok);
        install_keyring(ring.clone());
        reseal_all(repo, &ring).await?;
        repo.set_setting(SECRET_KEY_CHECK_SETTING, &ring.seal(CHECK_TEXT)?)
            .await?;
    }
    install_keyring(Keyring::new(Some(new), None, state));
    if state == KeyState::Wrong {
        tracing::warn!(
            "SANSHAIN_SECRET_KEY (and SANSHAIN_SECRET_KEY_OLD, if set) is not the key the stored secrets are sealed with: directory and OIDC sign-in and webhook deliveries stop until it is, or the secrets are entered again"
        );
    }
    Ok(state)
}

/// After an admin entered a secret again, with [`lock_secret_writes`] held.
/// Only once every stored secret opens with the configured key (san-1084)
/// does the state change: with a key, it becomes the one the check value
/// names; without one, the instance is back to clear text. Until then the
/// banner and the old check value stay.
pub async fn secret_entered(repo: &impl SpecRepository) -> Result<(), AppError> {
    let ring = keyring();
    if matches!(ring.state(), KeyState::Wrong | KeyState::Missing)
        && !all_secrets_open(repo, &ring).await?
    {
        return Ok(());
    }
    let state = match ring.state() {
        // An old key without a new one (san-1086) stays Wrong until the new
        // key is set: there is no key to seal with.
        KeyState::Wrong if ring.current.is_none() => KeyState::Wrong,
        KeyState::Wrong => {
            repo.set_setting(SECRET_KEY_CHECK_SETTING, &ring.seal(CHECK_TEXT)?)
                .await?;
            KeyState::Ok
        }
        KeyState::Missing => {
            repo.set_setting(SECRET_KEY_CHECK_SETTING, "").await?;
            KeyState::Off
        }
        same @ (KeyState::Off | KeyState::Ok) => same,
    };
    if state != ring.state() {
        install_keyring(Keyring::new(ring.current, ring.previous, state));
    }
    Ok(())
}

/// Live rotation (san-1079): checks `old` against the check value, then seals
/// every stored secret with `new` in the running service. While it runs, both
/// keys open what is stored, so sign-in and deliveries go on. The operator has
/// put `new` into the secret; a restart reads it from there.
pub async fn rotate_secret_key(
    repo: &impl SpecRepository,
    old: Arc<dyn SecretCipher>,
    new: Arc<dyn SecretCipher>,
) -> Result<(), AppError> {
    let Some(check) = repo
        .get_setting(SECRET_KEY_CHECK_SETTING)
        .await?
        .filter(|c| !c.is_empty())
    else {
        return Err(AppError::Conflict(
            "No secret is sealed yet: set SANSHAIN_SECRET_KEY and restart, the start seals them."
                .to_string(),
        ));
    };
    let _writes = lock_secret_writes().await;
    let old_ring = Keyring::new(Some(old.clone()), None, KeyState::Ok);
    if old_ring.open(&check).as_deref() != Some(CHECK_TEXT) {
        return Err(AppError::BadRequest(
            "The old key is not the key the stored secrets are sealed with.".to_string(),
        ));
    }
    let rotating = Keyring::new(Some(new.clone()), Some(old), KeyState::Ok);
    install_keyring(rotating.clone());
    reseal_all(repo, &rotating).await?;
    repo.set_setting(SECRET_KEY_CHECK_SETTING, &rotating.seal(CHECK_TEXT)?)
        .await?;
    install_keyring(Keyring::new(Some(new), None, KeyState::Ok));
    Ok(())
}

/// Whether every stored secret opens with `ring`: clear text always does.
async fn all_secrets_open(repo: &impl SpecRepository, ring: &Keyring) -> Result<bool, AppError> {
    for (setting, field) in SECRET_SETTINGS {
        if let Some(stored) = setting_secret(repo, setting, field).await?
            && ring.open(&stored).is_none()
        {
            return Ok(false);
        }
    }
    Ok(repo
        .list_webhooks(None)
        .await?
        .iter()
        .all(|hook| ring.open(&hook.secret).is_some()))
}

/// The settings holding a secret, and its field in their JSON.
const SECRET_SETTINGS: [(&str, &str); 2] = [
    ("ldap_config", "bind_password"),
    ("oidc_config", "client_secret"),
];

/// The secret stored in `field` of the JSON setting `setting`, if any.
async fn setting_secret(
    repo: &impl SpecRepository,
    setting: &str,
    field: &str,
) -> Result<Option<String>, AppError> {
    let Some(json) = repo.get_setting(setting).await? else {
        return Ok(None);
    };
    Ok(serde_json::from_str::<serde_json::Value>(&json)
        .ok()
        .and_then(|value| value.get(field)?.as_str().map(str::to_string)))
}

/// Seals every stored secret with `ring`'s current key, opening it with
/// either of its keys first. A value neither opens is left as it is.
pub(crate) async fn reseal_all(repo: &impl SpecRepository, ring: &Keyring) -> Result<(), AppError> {
    let reseal = |stored: &str| -> Result<Option<String>, AppError> {
        match ring.open(stored) {
            Some(plain) => Ok(Some(ring.seal(&plain)?)),
            None => Ok(None),
        }
    };
    for (setting, field) in SECRET_SETTINGS {
        let Some(json) = repo.get_setting(setting).await? else {
            continue;
        };
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&json) else {
            continue;
        };
        let Some(stored) = value
            .get(field)
            .and_then(|v| v.as_str())
            .map(str::to_string)
        else {
            continue;
        };
        if let Some(sealed) = reseal(&stored)?
            && let Some(slot) = value.get_mut(field)
        {
            *slot = serde_json::Value::String(sealed);
            repo.set_setting(setting, &value.to_string()).await?;
        }
    }
    for hook in repo.list_webhooks(None).await? {
        if let Some(sealed) = reseal(&hook.secret)? {
            repo.rotate_webhook_secret(hook.id, &sealed, &hook.secret_hint)
                .await?;
        }
    }
    Ok(())
}

/// A stored secret opened, or kept sealed when no configured key opens it.
fn open_or_keep(stored: &str) -> String {
    open_secret(stored).unwrap_or_else(|| stored.to_string())
}

/// The LDAP configuration with its bind password opened; one no key opens
/// stays sealed (see [`is_sealed`]).
pub(crate) fn open_ldap(mut config: LdapConfig) -> LdapConfig {
    config.bind_password = config.bind_password.as_deref().map(open_or_keep);
    config
}

/// The LDAP configuration as it is stored, its bind password sealed.
pub(crate) fn seal_ldap(config: &LdapConfig) -> Result<LdapConfig, AppError> {
    let mut sealed = config.clone();
    sealed.bind_password = config
        .bind_password
        .as_deref()
        .map(seal_secret)
        .transpose()?;
    Ok(sealed)
}

/// The OIDC configuration with its client secret opened; one no key opens
/// stays sealed.
pub(crate) fn open_oidc(mut config: OidcConfig) -> OidcConfig {
    config.client_secret = config.client_secret.as_deref().map(open_or_keep);
    config
}

/// The OIDC configuration as it is stored, its client secret sealed.
pub(crate) fn seal_oidc(config: &OidcConfig) -> Result<OidcConfig, AppError> {
    let mut sealed = config.clone();
    sealed.client_secret = config
        .client_secret
        .as_deref()
        .map(seal_secret)
        .transpose()?;
    Ok(sealed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_submitted_sealed_secret_is_refused() {
        assert!(refuse_submitted_sealed(None).is_ok());
        assert!(refuse_submitted_sealed(Some("plain")).is_ok());
        let err = refuse_submitted_sealed(Some("enc:v1:AAAA"));
        assert!(matches!(err, Err(AppError::BadRequest(m)) if m.contains("enc:v1:")));
    }

    /// A stand-in cipher: XOR with one byte, tagged with it, so another key
    /// cannot open it. Enough to test the keyring without infrastructure.
    struct Xor(u8);
    impl SecretCipher for Xor {
        fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
            let mut out = vec![self.0];
            out.extend(plain.iter().map(|b| b ^ self.0));
            Ok(out)
        }
        fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
            match sealed.split_first() {
                Some((tag, body)) if *tag == self.0 => {
                    Ok(body.iter().map(|b| b ^ self.0).collect())
                }
                _ => Err("other key".into()),
            }
        }
    }

    fn key(k: u8) -> Option<Arc<dyn SecretCipher>> {
        Some(Arc::new(Xor(k)))
    }

    #[test]
    fn without_a_key_secrets_stay_clear_text() {
        let ring = Keyring::off();
        assert_eq!(ring.seal("pw").unwrap(), "pw");
        assert_eq!(ring.open("pw").as_deref(), Some("pw"));
        assert_eq!(ring.state(), KeyState::Off);
    }

    #[test]
    fn a_sealed_secret_opens_with_its_key_or_the_previous_one() {
        let ring = Keyring::new(key(7), None, KeyState::Ok);
        let sealed = ring.seal("pw").unwrap();
        assert!(sealed.starts_with(SEALED_PREFIX) && !sealed.contains("pw"));
        assert_eq!(ring.open(&sealed).as_deref(), Some("pw"));
        // Clear text written before the key still reads.
        assert_eq!(ring.open("old").as_deref(), Some("old"));
        assert_eq!(Keyring::new(key(9), None, KeyState::Ok).open(&sealed), None);
        assert_eq!(Keyring::off().open(&sealed), None);
        let rotating = Keyring::new(key(9), key(7), KeyState::Ok);
        assert_eq!(rotating.open(&sealed).as_deref(), Some("pw"));
        assert_eq!(rotating.open("enc:v1:not base64!"), None);
    }

    #[test]
    fn ldap_and_oidc_secrets_are_sealed_and_opened_in_place() {
        let config: LdapConfig = serde_json::from_value(serde_json::json!({
            "server_url": "ldap://x", "bind_dn": "cn=x", "bind_password": "pw", "base_dn": "dc=x"
        }))
        .unwrap();
        let sealed = seal_ldap(&config).unwrap();
        // The process keyring is off in unit tests: clear text both ways.
        assert_eq!(sealed.bind_password.as_deref(), Some("pw"));
        assert_eq!(open_ldap(sealed).bind_password.as_deref(), Some("pw"));
        let oidc: OidcConfig = serde_json::from_value(serde_json::json!({
            "issuer_url": "https://idp", "client_id": "c", "client_secret": "cs",
            "redirect_url": "https://x/auth/oidc/callback"
        }))
        .unwrap();
        assert_eq!(
            open_oidc(seal_oidc(&oidc).unwrap())
                .client_secret
                .as_deref(),
            Some("cs")
        );
    }

    #[tokio::test]
    async fn reseal_seals_clear_secrets_and_leaves_unreadable_ones() {
        let repo = crate::application::mock_repo::MockRepo::new();
        repo.set_setting("ldap_config", r#"{"bind_password":"pw","url":"ldap://x"}"#)
            .await
            .unwrap();
        repo.set_setting("oidc_config", r#"{"client_secret":"enc:v1:AAAA"}"#)
            .await
            .unwrap();
        let ring = Keyring::new(key(7), None, KeyState::Ok);
        reseal_all(&repo, &ring).await.unwrap();
        let ldap: serde_json::Value =
            serde_json::from_str(&repo.get_setting("ldap_config").await.unwrap().unwrap()).unwrap();
        let stored = ldap["bind_password"].as_str().unwrap();
        assert!(stored.starts_with(SEALED_PREFIX));
        assert_eq!(ring.open(stored).as_deref(), Some("pw"));
        assert_eq!(ldap["url"], "ldap://x");
        assert_eq!(
            repo.get_setting("oidc_config").await.unwrap().as_deref(),
            Some(r#"{"client_secret":"enc:v1:AAAA"}"#)
        );
    }
}
