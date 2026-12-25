//! san-1078: the stored secrets sealed with SANSHAIN_SECRET_KEY, through the
//! process keyring. A file of its own, because the keyring is process-wide.

use sanshain_service::application::services::{self, KeyState};
use sanshain_service::application::webhook_service;
use sanshain_service::domain::models::{LdapConfig, OidcConfig, WebhookFormat, WebhookScope};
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
    let oidc: OidcConfig = serde_json::from_value(serde_json::json!({
        "issuer_url": "https://idp.example", "client_id": "sanshain", "client_secret": "oidc-cs",
        "redirect_url": "https://sanshain.example/auth/oidc/callback"
    }))
    .unwrap();
    services::set_oidc_config(&repo, &oidc).await.unwrap();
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
    // A sealed value is never taken from a caller: copied from a backup and
    // sent with another directory's address, it would be opened and handed to
    // that directory at the next sign-in.
    let stolen: serde_json::Value = serde_json::from_str(&raw_ldap().await).unwrap();
    let stolen = stolen["bind_password"].as_str().unwrap().to_string();
    let before_theft = raw_ldap().await;
    let mut elsewhere = ldap(&stolen);
    elsewhere.server_url = "ldap://attacker.example".to_string();
    let refused = services::ldap_config_with_stored_password(&repo, elsewhere).await;
    assert!(
        matches!(&refused, Err(services::AppError::BadRequest(m)) if m.contains("enc:v1:")),
        "{refused:?}"
    );
    assert_eq!(raw_ldap().await, before_theft);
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
    // Directory sign-in stops: no configuration to bind with.
    assert!(services::get_ldap_config(&repo).await.unwrap().is_none());

    // A save that keeps the stored password (masked, unchanged) during the
    // outage keeps the sealed value: putting the key back still recovers it.
    let sealed_before = raw_ldap().await;
    let kept = services::ldap_config_with_stored_password(&repo, ldap("****"))
        .await
        .unwrap();
    services::set_ldap_config(&repo, &kept).await.unwrap();
    let after: serde_json::Value = serde_json::from_str(&raw_ldap().await).unwrap();
    let before: serde_json::Value = serde_json::from_str(&sealed_before).unwrap();
    assert_eq!(after["bind_password"], before["bind_password"]);
    assert_eq!(services::secret_key_state(), KeyState::Missing);
    // The same for the OIDC client secret kept by a save without a new one.
    let raw_oidc = repo.get_setting("oidc_config").await.unwrap().unwrap();
    assert!(services::get_oidc_config(&repo).await.unwrap().is_none());
    let kept = services::get_oidc_config_as_stored(&repo)
        .await
        .unwrap()
        .unwrap();
    services::set_oidc_config(&repo, &kept).await.unwrap();
    assert_eq!(
        repo.get_setting("oidc_config").await.unwrap().unwrap(),
        raw_oidc
    );
    assert_eq!(services::secret_key_state(), KeyState::Missing);
    // The admin page still sees that a password is stored.
    assert!(
        services::get_ldap_config_as_stored(&repo)
            .await
            .unwrap()
            .unwrap()
            .bind_password
            .is_some()
    );
    // Back with the right key, it opens again.
    assert_eq!(
        services::init_secret_key(&repo, key("ab")).await.unwrap(),
        KeyState::Ok
    );
    assert_eq!(
        services::get_ldap_config(&repo)
            .await
            .unwrap()
            .unwrap()
            .bind_password
            .as_deref(),
        Some("bind-pw")
    );

    // Another key: wrong, until every secret is entered again under it
    // (san-1084). One re-entered secret is not enough.
    assert_eq!(
        services::init_secret_key(&repo, key("cd")).await.unwrap(),
        KeyState::Wrong
    );
    let check_ab = repo.get_setting("secret_key_check").await.unwrap();
    assert!(services::get_ldap_config(&repo).await.unwrap().is_none());
    services::set_ldap_config(&repo, &ldap("new-pw"))
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Wrong);
    assert_eq!(
        repo.get_setting("secret_key_check").await.unwrap(),
        check_ab
    );
    assert_eq!(
        services::get_ldap_config(&repo)
            .await
            .unwrap()
            .unwrap()
            .bind_password
            .as_deref(),
        Some("new-pw")
    );
    let mut new_oidc = oidc.clone();
    new_oidc.client_secret = Some("new-cs".to_string());
    services::set_oidc_config(&repo, &new_oidc).await.unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Wrong);
    // The webhook secret is still under the old key, unreadable on its own.
    let stored_hook = repo.get_webhook(hook).await.unwrap().unwrap();
    assert_eq!(services::open_secret(&stored_hook.secret), None);
    // Its rotation is the last one: now every secret opens with the new key.
    let rotated = webhook_service::rotate_webhook_secret(&repo, &WebhookScope::Global, hook)
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Ok);
    assert_ne!(
        repo.get_setting("secret_key_check").await.unwrap(),
        check_ab
    );
    let stored_hook = repo.get_webhook(hook).await.unwrap().unwrap();
    assert_eq!(
        services::open_secret(&stored_hook.secret).as_deref(),
        Some(rotated.secret.as_str())
    );
    // The next start with the new key finds it is the right one now, and the
    // old key no longer is.
    assert_eq!(
        services::init_secret_key(&repo, key("cd")).await.unwrap(),
        KeyState::Ok
    );
    assert_eq!(
        services::init_secret_key(&repo, key("ab")).await.unwrap(),
        KeyState::Wrong
    );
}
