//! san-1084: the secret-key state stays true while secrets are re-entered or
//! rotated. A file of its own, because the keyring is process-wide; one test,
//! because two would race on it.

use sanshain_service::application::services::{self, KeyState};
use sanshain_service::application::{webhook_delivery, webhook_service};
use sanshain_service::domain::models::{LdapConfig, WebhookFormat, WebhookScope};
use sanshain_service::domain::ports::{NewWebhook, SecretCipher, SpecRepository};
use sanshain_service::infrastructure::secret_cipher::AesGcmCipher;
use sanshain_service::infrastructure::sqlite_repository::SqliteSpecRepository;
use sqlx::sqlite::SqlitePoolOptions;
use std::sync::Arc;
use std::time::Duration;

fn key(byte: &str) -> Arc<dyn SecretCipher> {
    Arc::new(AesGcmCipher::from_key_text(&byte.repeat(32)).unwrap())
}

fn ldap(password: &str) -> LdapConfig {
    serde_json::from_value(serde_json::json!({
        "server_url": "ldap://dir", "bind_dn": "cn=svc", "bind_password": password, "base_dn": "dc=x"
    }))
    .unwrap()
}

async fn fresh_repo() -> SqliteSpecRepository {
    let pool = SqlitePoolOptions::new()
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let repo = SqliteSpecRepository::new(pool);
    repo.run_migrations().await.unwrap();
    repo
}

async fn add_hook(repo: &SqliteSpecRepository, secret: &str) -> i64 {
    repo.create_webhook(NewWebhook {
        scope: &WebhookScope::Global,
        url: "https://hooks.example/x",
        format: WebhookFormat::Json,
        event_types: &[],
        producer_glob: None,
        secret,
        secret_hint: "abcd1234",
        allow_list_exempt: true,
        created_by: "root",
        created_at: "2026-01-01T00:00:00Z",
    })
    .await
    .unwrap()
}

async fn check_value(repo: &SqliteSpecRepository) -> Option<String> {
    repo.get_setting(services::SECRET_KEY_CHECK_SETTING)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_key_state_follows_every_stored_secret() {
    // A key with no check value, but secrets sealed with another key: Wrong,
    // and nothing is resealed or written.
    let repo = fresh_repo().await;
    services::init_secret_key(&repo, None).await.unwrap();
    services::set_ldap_config(&repo, &ldap("bind-pw"))
        .await
        .unwrap();
    services::init_secret_key(&repo, Some(key("ab")))
        .await
        .unwrap();
    repo.set_setting(services::SECRET_KEY_CHECK_SETTING, "")
        .await
        .unwrap();
    let sealed_ab = repo.get_setting("ldap_config").await.unwrap();
    assert_eq!(
        services::init_secret_key(&repo, Some(key("cd")))
            .await
            .unwrap(),
        KeyState::Wrong
    );
    assert_eq!(repo.get_setting("ldap_config").await.unwrap(), sealed_ab);
    assert_eq!(check_value(&repo).await.as_deref(), Some(""));
    // The key they are sealed with is Ok again and writes the check value.
    assert_eq!(
        services::init_secret_key(&repo, Some(key("ab")))
            .await
            .unwrap(),
        KeyState::Ok
    );
    assert!(
        check_value(&repo)
            .await
            .unwrap()
            .starts_with(services::SEALED_PREFIX)
    );

    // A secret entered again under a wrong key: the right key's restart is
    // Wrong, although the check value opens with it.
    let early = add_hook(&repo, &services::seal_secret("whsec_early").unwrap()).await;
    assert_eq!(
        services::init_secret_key(&repo, Some(key("ef")))
            .await
            .unwrap(),
        KeyState::Wrong
    );
    services::set_ldap_config(&repo, &ldap("under-ef"))
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Wrong);
    let check_ab = check_value(&repo).await;
    assert_eq!(
        services::init_secret_key(&repo, Some(key("ab")))
            .await
            .unwrap(),
        KeyState::Wrong
    );
    assert_eq!(check_value(&repo).await, check_ab);
    // Entered again under the right key, it is Ok.
    services::set_ldap_config(&repo, &ldap("bind-pw"))
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Ok);
    repo.delete_webhook(early).await.unwrap();

    // The key gone: one secret entered again in clear text keeps Missing; the
    // last one brings the instance back to clear text.
    let hook = add_hook(&repo, "whsec_plain").await;
    services::init_secret_key(&repo, Some(key("ab")))
        .await
        .unwrap();
    assert_eq!(
        services::init_secret_key(&repo, None).await.unwrap(),
        KeyState::Missing
    );
    services::set_ldap_config(&repo, &ldap("clear-pw"))
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Missing);
    assert!(
        check_value(&repo)
            .await
            .unwrap()
            .starts_with(services::SEALED_PREFIX)
    );
    let rotated = webhook_service::rotate_webhook_secret(&repo, &WebhookScope::Global, hook)
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Off);
    assert_eq!(check_value(&repo).await.as_deref(), Some(""));
    assert_eq!(
        repo.get_webhook(hook).await.unwrap().unwrap().secret,
        rotated.secret
    );

    // A delivery claimed before a rotation holds a copy sealed with the old
    // key: the stored secret is read once more.
    let repo = fresh_repo().await;
    services::init_secret_key(&repo, Some(key("ab")))
        .await
        .unwrap();
    let hook = add_hook(&repo, &services::seal_secret("whsec_x").unwrap()).await;
    services::set_ldap_config(&repo, &ldap("bind-pw"))
        .await
        .unwrap();
    services::init_secret_key(&repo, Some(key("ab")))
        .await
        .unwrap();
    let claimed = repo.get_webhook(hook).await.unwrap().unwrap();
    services::rotate_secret_key(&repo, key("ab"), key("cd"))
        .await
        .unwrap();
    assert_eq!(services::open_secret(&claimed.secret), None);
    assert_eq!(
        webhook_delivery::hook_secret(&repo, &claimed)
            .await
            .as_deref(),
        Some("whsec_x")
    );
    // A hook that is gone has no secret.
    let mut gone = claimed.clone();
    gone.id = 9999;
    assert_eq!(webhook_delivery::hook_secret(&repo, &gone).await, None);

    // A secret save waits while the lock of a rotation is held, then goes
    // through.
    let guard = services::lock_secret_writes().await;
    let during = ldap("during-rotation");
    let save = services::set_ldap_config(&repo, &during);
    tokio::pin!(save);
    assert!(
        tokio::time::timeout(Duration::from_millis(50), &mut save)
            .await
            .is_err()
    );
    drop(guard);
    save.await.unwrap();
    assert_eq!(
        services::get_ldap_config(&repo)
            .await
            .unwrap()
            .unwrap()
            .bind_password
            .as_deref(),
        Some("during-rotation")
    );
}
