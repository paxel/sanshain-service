//! san-1078: the stored secrets sealed with SANSHAIN_SECRET_KEY, through the
//! process keyring. A file of its own, because the keyring is process-wide.

use sanshain_service::application::services::{self, KeyState};
use sanshain_service::domain::models::{LdapConfig, WebhookFormat, WebhookScope};
use sanshain_service::domain::ports::{NewWebhook, SecretCipher, SpecRepository};
use sanshain_service::infrastructure::secret_cipher::AesGcmCipher;
use sanshain_service::infrastructure::sqlite_repository::SqliteSpecRepository;
use sqlx::sqlite::SqlitePoolOptions;
use std::sync::Arc;

fn key(byte: &str) -> Option<Arc<dyn SecretCipher>> {
    Some(Arc::new(
        AesGcmCipher::from_key_text(&byte.repeat(32)).unwrap(),
    ))
}

fn ldap(password: &str) -> LdapConfig {
    serde_json::from_value(serde_json::json!({
        "server_url": "ldap://dir", "bind_dn": "cn=svc", "bind_password": password, "base_dn": "dc=x"
    }))
    .unwrap()
}

#[tokio::test]
async fn secrets_are_sealed_with_the_key_and_wait_for_the_right_one() {
    let pool = SqlitePoolOptions::new()
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let repo = SqliteSpecRepository::new(pool);
    repo.run_migrations().await.unwrap();

    // Before any key: clear text, as before 2.24.0.
    assert_eq!(
        services::init_secret_key(&repo, None).await.unwrap(),
        KeyState::Off
    );
    services::set_ldap_config(&repo, &ldap("bind-pw"))
        .await
        .unwrap();
    let hook = repo
        .create_webhook(NewWebhook {
            scope: &WebhookScope::Global,
            url: "https://hooks.example/x",
            format: WebhookFormat::Json,
            event_types: &[],
            producer_glob: None,
            secret: "whsec_plain",
            secret_hint: "abcd1234",
            allow_list_exempt: true,
            created_by: "root",
            created_at: "2026-01-01T00:00:00Z",
        })
        .await
        .unwrap();
    let raw_ldap = || async { repo.get_setting("ldap_config").await.unwrap().unwrap() };
    assert!(raw_ldap().await.contains("bind-pw"));

    // The first start with a key seals everything that is stored.
    assert_eq!(
        services::init_secret_key(&repo, key("ab")).await.unwrap(),
        KeyState::Ok
    );
    assert!(!raw_ldap().await.contains("bind-pw"));
    assert!(raw_ldap().await.contains(services::SEALED_PREFIX));
    let stored_hook = repo.get_webhook(hook).await.unwrap().unwrap();
    assert!(stored_hook.secret.starts_with(services::SEALED_PREFIX));
    assert_eq!(stored_hook.secret_hint, "abcd1234");
    assert_eq!(
        services::open_secret(&stored_hook.secret).as_deref(),
        Some("whsec_plain")
    );
    let read = services::get_ldap_config(&repo).await.unwrap().unwrap();
    assert_eq!(read.bind_password.as_deref(), Some("bind-pw"));
    // A restart with the same key changes nothing.
    assert_eq!(
        services::init_secret_key(&repo, key("ab")).await.unwrap(),
        KeyState::Ok
    );

    // The key is gone: the service runs, the secrets cannot be read.
    assert_eq!(
        services::init_secret_key(&repo, None).await.unwrap(),
        KeyState::Missing
    );
    assert_eq!(services::secret_key_state(), KeyState::Missing);
    let read = services::get_ldap_config(&repo).await.unwrap().unwrap();
    assert_eq!(read.bind_password, None);
    assert_eq!(read.server_url, "ldap://dir");

    // Another key: wrong, until a secret is entered again under it.
    assert_eq!(
        services::init_secret_key(&repo, key("cd")).await.unwrap(),
        KeyState::Wrong
    );
    assert_eq!(
        services::get_ldap_config(&repo)
            .await
            .unwrap()
            .unwrap()
            .bind_password,
        None
    );
    services::set_ldap_config(&repo, &ldap("new-pw"))
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Ok);
    assert_eq!(
        services::get_ldap_config(&repo)
            .await
            .unwrap()
            .unwrap()
            .bind_password
            .as_deref(),
        Some("new-pw")
    );
    // The webhook secret is still under the old key, unreadable on its own.
    let stored_hook = repo.get_webhook(hook).await.unwrap().unwrap();
    assert_eq!(services::open_secret(&stored_hook.secret), None);
    // The next start with the new key finds it is the right one now.
    assert_eq!(
        services::init_secret_key(&repo, key("cd")).await.unwrap(),
        KeyState::Ok
    );
}
