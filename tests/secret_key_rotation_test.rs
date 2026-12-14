//! san-1079: the secret key changed live. A file of its own, because the
//! keyring is process-wide.

use sanshain_service::application::services::{self, KeyState};
use sanshain_service::domain::models::{AppError, LdapConfig};
use sanshain_service::domain::ports::{SecretCipher, SpecRepository};
use sanshain_service::infrastructure::secret_cipher::AesGcmCipher;
use sanshain_service::infrastructure::sqlite_repository::SqliteSpecRepository;
use sqlx::sqlite::SqlitePoolOptions;
use std::sync::Arc;

fn key(byte: &str) -> Arc<dyn SecretCipher> {
    Arc::new(AesGcmCipher::from_key_text(&byte.repeat(32)).unwrap())
}

#[tokio::test]
async fn a_rotation_reseals_live_and_needs_the_old_key() {
    let pool = SqlitePoolOptions::new()
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let repo = SqliteSpecRepository::new(pool);
    repo.run_migrations().await.unwrap();

    // Nothing sealed yet: there is nothing to rotate.
    services::init_secret_key(&repo, None).await.unwrap();
    let refused = services::rotate_secret_key(&repo, key("ab"), key("cd")).await;
    assert!(matches!(refused, Err(AppError::Conflict(_))), "{refused:?}");

    let config: LdapConfig = serde_json::from_value(serde_json::json!({
        "server_url": "ldap://dir", "bind_dn": "cn=svc", "bind_password": "bind-pw", "base_dn": "dc=x"
    }))
    .unwrap();
    services::set_ldap_config(&repo, &config).await.unwrap();
    services::init_secret_key(&repo, Some(key("ab")))
        .await
        .unwrap();
    let sealed_old = repo.get_setting("ldap_config").await.unwrap().unwrap();

    // A wrong old key changes nothing.
    let refused = services::rotate_secret_key(&repo, key("ef"), key("cd")).await;
    assert!(
        matches!(refused, Err(AppError::BadRequest(_))),
        "{refused:?}"
    );
    assert_eq!(
        repo.get_setting("ldap_config").await.unwrap().unwrap(),
        sealed_old
    );

    services::rotate_secret_key(&repo, key("ab"), key("cd"))
        .await
        .unwrap();
    assert_eq!(services::secret_key_state(), KeyState::Ok);
    let sealed_new = repo.get_setting("ldap_config").await.unwrap().unwrap();
    assert_ne!(sealed_new, sealed_old);
    assert!(!sealed_new.contains("bind-pw"));
    assert_eq!(
        services::get_ldap_config(&repo)
            .await
            .unwrap()
            .unwrap()
            .bind_password
            .as_deref(),
        Some("bind-pw")
    );

    // The restart reads the new key from the secret.
    assert_eq!(
        services::init_secret_key(&repo, Some(key("cd")))
            .await
            .unwrap(),
        KeyState::Ok
    );
    // A restart with the old key left in the secret shows the wrong-key state.
    assert_eq!(
        services::init_secret_key(&repo, Some(key("ab")))
            .await
            .unwrap(),
        KeyState::Wrong
    );
}
