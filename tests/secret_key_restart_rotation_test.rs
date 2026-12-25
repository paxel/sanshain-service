//! san-1086: the secret key changed by restart, with SANSHAIN_SECRET_KEY_OLD
//! beside the new key. A file of its own, because the keyring is
//! process-wide; one test, because two would race on it.

use sanshain_service::application::services::{self, KeyState};
use sanshain_service::domain::models::LdapConfig;
use sanshain_service::domain::ports::{SecretCipher, SpecRepository};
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

async fn fresh_repo() -> SqliteSpecRepository {
    let pool = SqlitePoolOptions::new()
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let repo = SqliteSpecRepository::new(pool);
    repo.run_migrations().await.unwrap();
    repo
}

async fn raw_ldap(repo: &SqliteSpecRepository) -> String {
    repo.get_setting("ldap_config").await.unwrap().unwrap()
}

async fn bind_password(repo: &SqliteSpecRepository) -> Option<String> {
    services::get_ldap_config(repo)
        .await
        .unwrap()
        .and_then(|c| c.bind_password)
}

#[tokio::test]
async fn a_restart_with_the_old_key_beside_the_new_one_reseals() {
    let repo = fresh_repo().await;
    services::init_secret_key(&repo, None).await.unwrap();
    services::set_ldap_config(&repo, &ldap("bind-pw"))
        .await
        .unwrap();
    assert_eq!(
        services::init_secret_key(&repo, key("ab")).await.unwrap(),
        KeyState::Ok
    );
    let sealed_ab = raw_ldap(&repo).await;

    // Old and new key: everything is resealed with the new one.
    assert_eq!(
        services::init_secret_key_rotating(&repo, key("cd"), key("ab"))
            .await
            .unwrap(),
        KeyState::Ok
    );
    let sealed_cd = raw_ldap(&repo).await;
    assert_ne!(sealed_cd, sealed_ab);
    assert!(!sealed_cd.contains("bind-pw"));
    assert_eq!(bind_password(&repo).await.as_deref(), Some("bind-pw"));
    // The old key is not kept: what is still sealed with it does not open.
    let stale: serde_json::Value = serde_json::from_str(&sealed_ab).unwrap();
    assert_eq!(
        services::open_secret(stale["bind_password"].as_str().unwrap()),
        None
    );

    // The old key left set: Ok, sealed with the new key as before.
    assert_eq!(
        services::init_secret_key_rotating(&repo, key("cd"), key("ab"))
            .await
            .unwrap(),
        KeyState::Ok
    );
    assert_eq!(bind_password(&repo).await.as_deref(), Some("bind-pw"));
    let sealed_cd = raw_ldap(&repo).await;

    // An old key that fits nothing, beside a new one that fits nothing: Wrong,
    // nothing resealed.
    assert_eq!(
        services::init_secret_key_rotating(&repo, key("ef"), key("ab"))
            .await
            .unwrap(),
        KeyState::Wrong
    );
    assert_eq!(raw_ldap(&repo).await, sealed_cd);
    assert_eq!(bind_password(&repo).await, None);

    // The old key without a new one: always Wrong, even when it fits, and
    // entering a secret again does not change that.
    assert_eq!(
        services::init_secret_key_rotating(&repo, None, key("cd"))
            .await
            .unwrap(),
        KeyState::Wrong
    );
    assert_eq!(bind_password(&repo).await, None);
    services::set_ldap_config(&repo, &ldap("clear-pw"))
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Wrong);

    // Nothing sealed yet: the new key seals everything, the old is not needed.
    let repo = fresh_repo().await;
    services::init_secret_key(&repo, None).await.unwrap();
    services::set_ldap_config(&repo, &ldap("bind-pw"))
        .await
        .unwrap();
    assert_eq!(
        services::init_secret_key_rotating(&repo, key("cd"), key("ab"))
            .await
            .unwrap(),
        KeyState::Ok
    );
    assert!(raw_ldap(&repo).await.contains(services::SEALED_PREFIX));
    assert_eq!(
        services::init_secret_key(&repo, key("cd")).await.unwrap(),
        KeyState::Ok
    );
    assert_eq!(bind_password(&repo).await.as_deref(), Some("bind-pw"));
}
