
use super::*;
use crate::application::mock_repo::MockRepo;

fn saved_ldap_config() -> LdapConfig {
    LdapConfig {
        server_url: "ldaps://dc01.example.test:636".into(),
        bind_dn: "cn=svc,dc=example,dc=test".into(),
        bind_password: Some("secret".into()),
        base_dn: "dc=example,dc=test".into(),
        user_filter: "(uid={username})".into(),
        group_filter: String::new(),
        admin_group: String::new(),
        use_tls: false,
        username_attribute: String::new(),
    }
}

fn masked(config: LdapConfig) -> LdapConfig {
    LdapConfig {
        bind_password: Some(LdapConfig::MASKED_PASSWORD.into()),
        ..config
    }
}

#[tokio::test]
async fn an_unchanged_form_tests_with_the_stored_password() {
    let repo = MockRepo::new();
    set_ldap_config(&repo, &saved_ldap_config()).await.unwrap();

    let tested = ldap_config_with_stored_password(&repo, masked(saved_ldap_config()))
        .await
        .unwrap();

    assert_eq!(tested, saved_ldap_config());
}

#[tokio::test]
async fn a_changed_form_needs_the_password_typed_again() {
    let repo = MockRepo::new();
    set_ldap_config(&repo, &saved_ldap_config()).await.unwrap();
    let moved = LdapConfig {
        server_url: "ldaps://attacker.test:636".into(),
        ..masked(saved_ldap_config())
    };

    let refused = ldap_config_with_stored_password(&repo, moved)
        .await
        .unwrap_err();

    assert!(matches!(refused, AppError::BadRequest(message)
            if message == "The settings differ from the saved ones: enter the bind password again."));
}

#[tokio::test]
async fn a_masked_password_without_a_saved_configuration_is_refused() {
    let repo = MockRepo::new();

    let refused = ldap_config_with_stored_password(&repo, masked(saved_ldap_config()))
        .await
        .unwrap_err();

    assert!(matches!(refused, AppError::BadRequest(message)
            if message == "No bind password is saved yet: enter it."));
}

#[tokio::test]
async fn a_typed_password_is_tested_as_typed() {
    let repo = MockRepo::new();
    set_ldap_config(&repo, &saved_ldap_config()).await.unwrap();
    let typed = LdapConfig {
        server_url: "ldaps://dc02.example.test:636".into(),
        bind_password: Some("typed".into()),
        ..saved_ldap_config()
    };

    let tested = ldap_config_with_stored_password(&repo, typed.clone())
        .await
        .unwrap();

    assert_eq!(tested, typed);
}

/// A root set that reserves no username used by these tests.
fn no_root_users() -> crate::domain::permissions::RootUsers {
    crate::domain::permissions::RootUsers::resolve(Some("__unused-root__"), None)
}

#[tokio::test]
async fn test_create_api_token_format_and_entropy() {
    let repo = MockRepo::new();
    let (id, token) = create_api_token(&repo, 1, "ci", 30, ApiTokenScope::Full)
        .await
        .unwrap();
    assert!(!id.is_empty());
    assert!(token.starts_with("san_"));
    let suffix = &token["san_".len()..];
    assert_eq!(suffix.len(), 64);
    assert_eq!(hex::decode(suffix).unwrap().len(), 32);

    let (_, second_token) = create_api_token(&repo, 1, "ci-2", 30, ApiTokenScope::Full)
        .await
        .unwrap();
    assert_ne!(token, second_token);
}

#[tokio::test]
async fn create_api_token_stores_the_requested_scope() {
    let repo = MockRepo::new();
    let user = repo.create_user("owner", "h", true).await.unwrap();
    create_api_token(&repo, user.id, "ai", 30, ApiTokenScope::ReadOnly)
        .await
        .unwrap();
    create_api_token(&repo, user.id, "ci", 30, ApiTokenScope::Full)
        .await
        .unwrap();
    let listed = list_api_tokens(&repo, user.id).await.unwrap();
    let scope_of = |name: &str| listed.iter().find(|t| t.name == name).unwrap().scope;
    assert_eq!(scope_of("ai"), ApiTokenScope::ReadOnly);
    assert_eq!(scope_of("ci"), ApiTokenScope::Full);
}

#[tokio::test]
async fn validate_api_token_resolves_identity_and_scope() {
    let repo = MockRepo::new();
    let user = repo.create_user("owner", "h", true).await.unwrap();
    let (id, raw) = create_api_token(&repo, user.id, "ai", 30, ApiTokenScope::ReadOnly)
        .await
        .unwrap();
    let identity = validate_api_token(&repo, &raw).await.unwrap().unwrap();
    assert_eq!(identity.token_id, id);
    assert_eq!(identity.scope, ApiTokenScope::ReadOnly);
    assert_eq!(identity.user.username, "owner");
    assert!(
        validate_api_token(&repo, "san_nope")
            .await
            .unwrap()
            .is_none()
    );
}

// Spec: last_used_at is written on use, at most once a minute per token.
#[tokio::test]
async fn validate_api_token_stamps_last_used_once_per_minute() {
    let repo = MockRepo::new();
    let user = repo.create_user("owner", "h", true).await.unwrap();
    let (_, raw) = create_api_token(&repo, user.id, "ci", 30, ApiTokenScope::Full)
        .await
        .unwrap();

    let first = validate_api_token(&repo, &raw).await.unwrap().unwrap();
    assert_eq!(first.last_used_at, None, "the stamp lands after validation");
    let stamped = list_api_tokens(&repo, user.id).await.unwrap()[0]
        .last_used_at
        .clone()
        .expect("first use stamps last_used_at");

    let second = validate_api_token(&repo, &raw).await.unwrap().unwrap();
    assert_eq!(second.last_used_at.as_deref(), Some(stamped.as_str()));
    let after_second = list_api_tokens(&repo, user.id).await.unwrap()[0]
        .last_used_at
        .clone();
    assert_eq!(
        after_second.as_deref(),
        Some(stamped.as_str()),
        "a use within the minute must not write again"
    );
}

#[test]
fn last_used_stamp_is_due_when_missing_old_or_unreadable() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-10-16T12:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    assert!(last_used_stamp_due(None, now));
    assert!(last_used_stamp_due(Some("garbage"), now));
    assert!(last_used_stamp_due(Some("2026-10-16T11:59:00Z"), now));
    assert!(last_used_stamp_due(Some("2026-10-16 11:58:30"), now));
    assert!(!last_used_stamp_due(Some("2026-10-16T11:59:01Z"), now));
    assert!(!last_used_stamp_due(Some("2026-10-16 11:59:30"), now));
}

struct StubOidc;
impl crate::domain::ports::OidcFlow for StubOidc {
    async fn authorize_url(
        &self,
        _config: &OidcConfig,
    ) -> Result<crate::domain::ports::OidcAuthorizeUrl, AppError> {
        Ok(crate::domain::ports::OidcAuthorizeUrl {
            url: "https://idp.example/authorize".to_string(),
            state: "st".to_string(),
            nonce: "no".to_string(),
            pkce_verifier: "pk".to_string(),
        })
    }

    async fn exchange_and_verify(
        &self,
        _config: &OidcConfig,
        code: String,
        pkce_verifier: String,
        expected_nonce: String,
    ) -> Result<crate::domain::ports::OidcClaims, AppError> {
        if code == "good" && pkce_verifier == "pk" && expected_nonce == "no" {
            Ok(crate::domain::ports::OidcClaims {
                username: "alice".to_string(),
                name: Some("Alice Liddell".to_string()),
                email: None,
                groups: Vec::new(),
            })
        } else {
            Err(AppError::Unauthorized)
        }
    }
}

async fn repo_with_oidc_config() -> MockRepo {
    let repo = MockRepo::new();
    repo.set_setting(
            "oidc_config",
            r#"{"issuer_url":"https://idp.example","client_id":"c","redirect_url":"https://app.example/auth/oidc/callback"}"#,
        )
        .await
        .unwrap();
    repo.set_setting("auth_mode", "oidc").await.unwrap();
    repo
}

#[test]
fn oidc_flow_state_roundtrips_and_rejects_malformed() {
    let flow = OidcFlowState {
        state: "st".to_string(),
        nonce: "no".to_string(),
        pkce_verifier: "pk".to_string(),
    };
    let decoded = OidcFlowState::decode(&flow.encode()).unwrap();
    assert_eq!(decoded.state, "st");
    assert_eq!(decoded.nonce, "no");
    assert_eq!(decoded.pkce_verifier, "pk");

    assert!(OidcFlowState::decode("").is_none());
    assert!(OidcFlowState::decode("st|no").is_none());
    assert!(OidcFlowState::decode("|no|pk").is_none());
    assert!(OidcFlowState::decode("st||pk").is_none());
    assert!(OidcFlowState::decode("st|no|").is_none());
}

#[tokio::test]
async fn oidc_begin_answers_url_and_flow_state() {
    let repo = repo_with_oidc_config().await;
    let (url, flow) = oidc_begin(&repo, &StubOidc).await.unwrap();
    assert_eq!(url, "https://idp.example/authorize");
    assert_eq!(flow.state, "st");
    assert_eq!(flow.nonce, "no");
    assert_eq!(flow.pkce_verifier, "pk");
}

#[tokio::test]
async fn oidc_is_refused_while_it_is_not_the_sign_in_source() {
    let repo = repo_with_oidc_config().await;
    repo.set_setting("auth_mode", "local").await.unwrap();
    assert!(matches!(
        oidc_begin(&repo, &StubOidc).await,
        Err(AppError::ForbiddenWithReason(_))
    ));
    let flow = OidcFlowState {
        state: "st".to_string(),
        nonce: "no".to_string(),
        pkce_verifier: "pk".to_string(),
    };
    let result = oidc_complete(
        &repo,
        &no_root_users(),
        &StubOidc,
        "good".to_string(),
        "st",
        flow,
    )
    .await;
    assert!(matches!(result, Err(AppError::ForbiddenWithReason(_))));
    assert!(repo.find_user("alice").await.unwrap().is_none());
}

/// Off remembers OIDC: an administrator signs in through it, anyone else
/// is refused without an account being created for them.
#[tokio::test]
async fn during_off_oidc_admits_only_administrators() {
    let repo = repo_with_oidc_config().await;
    crate::application::sign_in_service::switch_auth_mode(&repo, AuthMode::Disabled)
        .await
        .unwrap();
    let flow = || OidcFlowState {
        state: "st".to_string(),
        nonce: "no".to_string(),
        pkce_verifier: "pk".to_string(),
    };
    let result = oidc_complete(
        &repo,
        &no_root_users(),
        &StubOidc,
        "good".to_string(),
        "st",
        flow(),
    )
    .await;
    assert!(
        matches!(result, Err(AppError::ForbiddenWithReason(ref m)) if m.contains("maintenance"))
    );
    assert!(
        repo.find_user("alice").await.unwrap().is_none(),
        "no shadow account"
    );

    let alice = repo.create_user("alice", "x", true).await.unwrap();
    repo.grant_user_role(alice.id, Role::Admin.as_str())
        .await
        .unwrap();
    let session = oidc_complete(
        &repo,
        &no_root_users(),
        &StubOidc,
        "good".to_string(),
        "st",
        flow(),
    )
    .await
    .unwrap();
    assert_eq!(session.user_id, alice.id);
}

#[tokio::test]
async fn oidc_begin_without_config_is_a_bad_request() {
    let repo = MockRepo::new();
    repo.set_setting("auth_mode", "oidc").await.unwrap();
    assert!(matches!(
        oidc_begin(&repo, &StubOidc).await,
        Err(AppError::BadRequest(_))
    ));
}

#[tokio::test]
async fn the_account_kind_is_the_last_sign_in_and_service_accounts_are_known_at_once() {
    let repo = MockRepo::new();
    let alice = repo.create_user("alice", "hash", true).await.unwrap();
    let bob = repo.create_user("bob", "hash", true).await.unwrap();
    let jenkins = repo
        .create_user("jenkins", SERVICE_ACCOUNT_PASSWORD_HASH, true)
        .await
        .unwrap();

    let session = repo.create_session(alice.id, "2099-01-01").await.unwrap();
    record_sign_in(&repo, &session, SignInMethod::Ldap)
        .await
        .unwrap();
    let users = vec![alice.clone(), bob.clone(), jenkins.clone()];
    let kinds = account_kinds(&repo, &users).await.unwrap();
    assert_eq!(kinds[&alice.id], AccountKind::Ldap);
    assert_eq!(kinds[&bob.id], AccountKind::Unknown);
    assert_eq!(kinds[&jenkins.id], AccountKind::Service);
    assert_eq!(
        repo.session_sign_in(&session.token).await.unwrap(),
        Some(SignInMethod::Ldap)
    );

    // The tag follows the latest sign-in.
    let session = repo.create_session(alice.id, "2099-01-01").await.unwrap();
    record_sign_in(&repo, &session, SignInMethod::Local)
        .await
        .unwrap();
    assert_eq!(
        account_kinds(&repo, &users).await.unwrap()[&alice.id],
        AccountKind::Local
    );
}

#[test]
fn the_gravatar_key_is_the_sha256_of_the_normalised_address() {
    // Gravatar's own documented example.
    assert_eq!(
        gravatar_key(" MyEmailAddress@example.com "),
        "84059b07d4be67b806386c0aad8070a23f18836bbaae342275dc0a83414c32ee"
    );
}

#[tokio::test]
async fn gravatar_keys_are_only_handed_out_while_gravatar_is_on() {
    let repo = MockRepo::new();
    let alice = repo.create_user("alice", "hash", true).await.unwrap();
    refresh_provider_identity(&repo, alice.id, None, Some("alice@example.com"))
        .await
        .unwrap();
    assert!(
        !get_gravatar_enabled(&repo).await.unwrap(),
        "off by default"
    );
    assert!(gravatar_keys(&repo).await.unwrap().is_empty());
    set_gravatar_enabled(&repo, true).await.unwrap();
    assert_eq!(
        gravatar_keys(&repo).await.unwrap().get(&alice.id),
        Some(&gravatar_key("alice@example.com"))
    );
}

#[tokio::test]
async fn the_account_view_names_the_sign_in_and_hides_the_picture_key_while_gravatar_is_off() {
    let repo = MockRepo::new();
    let alice = repo.create_user("alice", "hash", true).await.unwrap();
    let session = repo.create_session(alice.id, "2099-01-01").await.unwrap();
    record_sign_in(&repo, &session, SignInMethod::Ldap)
        .await
        .unwrap();
    refresh_provider_identity(&repo, alice.id, Some("Alice"), Some("alice@example.com"))
        .await
        .unwrap();

    let view = account_view(&repo, alice.id, Some(&session.token))
        .await
        .unwrap();
    assert_eq!(
        view,
        AccountView {
            sign_in: Some(SignInMethod::Ldap),
            display_name: Some("Alice".to_string()),
            display_name_editable: false,
            gravatar_hash: None,
            own_gravatar: false,
            gravatar_enabled: false,
        }
    );
    set_gravatar_enabled(&repo, true).await.unwrap();
    let view = account_view(&repo, alice.id, None).await.unwrap();
    assert_eq!(view.sign_in, None, "no session, no sign-in method");
    assert_eq!(view.gravatar_hash, Some(gravatar_key("alice@example.com")));
}

#[tokio::test]
async fn an_own_picture_address_wins_over_the_providers_and_survives_sign_in() {
    let repo = MockRepo::new();
    let alice = repo.create_user("alice", "hash", true).await.unwrap();
    refresh_provider_identity(&repo, alice.id, None, Some("alice@corp.example"))
        .await
        .unwrap();
    assert!(
        matches!(
            set_own_gravatar_email(&repo, &alice, "alice@home.example").await,
            Err(AppError::BadRequest(_))
        ),
        "refused while Gravatar pictures are off"
    );
    set_gravatar_enabled(&repo, true).await.unwrap();
    assert!(matches!(
        set_own_gravatar_email(&repo, &alice, "not an address").await,
        Err(AppError::BadRequest(_))
    ));

    assert!(
        set_own_gravatar_email(&repo, &alice, " Alice@Home.example ")
            .await
            .unwrap()
    );
    let own = gravatar_key("alice@home.example");
    let view = account_view(&repo, alice.id, None).await.unwrap();
    assert_eq!(view.gravatar_hash.as_deref(), Some(own.as_str()));
    assert!(view.own_gravatar);
    // The next sign-in refreshes the provider's key, not the own one.
    refresh_provider_identity(&repo, alice.id, None, Some("alice@corp.example"))
        .await
        .unwrap();
    assert_eq!(gravatar_keys(&repo).await.unwrap()[&alice.id], own);
    let profile = user_profile(&repo, alice.id).await.unwrap();
    assert_ne!(profile.avatar_hash.as_deref(), Some(own.as_str()));

    // Blank goes back to the provider's address.
    assert!(!set_own_gravatar_email(&repo, &alice, " ").await.unwrap());
    assert_eq!(
        gravatar_keys(&repo).await.unwrap()[&alice.id],
        gravatar_key("alice@corp.example")
    );
    assert!(
        !account_view(&repo, alice.id, None)
            .await
            .unwrap()
            .own_gravatar
    );
}

#[tokio::test]
async fn what_the_provider_no_longer_says_is_cleared_at_the_next_sign_in() {
    let repo = MockRepo::new();
    let alice = repo.create_user("alice", "hash", true).await.unwrap();
    refresh_provider_identity(
        &repo,
        alice.id,
        Some(" Alice Liddell "),
        Some("alice@example.com"),
    )
    .await
    .unwrap();
    let profile = user_profile(&repo, alice.id).await.unwrap();
    assert_eq!(profile.display_name.as_deref(), Some("Alice Liddell"));
    assert_eq!(profile.avatar_hash, Some(gravatar_key("alice@example.com")));

    refresh_provider_identity(&repo, alice.id, Some("  "), None)
        .await
        .unwrap();
    let profile = user_profile(&repo, alice.id).await.unwrap();
    assert_eq!(profile.display_name, None);
    assert_eq!(profile.avatar_hash, None);
}

#[tokio::test]
async fn local_users_name_themselves_and_admins_name_service_accounts() {
    let repo = MockRepo::new();
    let alice = repo.create_user("alice", "hash", true).await.unwrap();
    let jenkins = repo
        .create_user("jenkins", SERVICE_ACCOUNT_PASSWORD_HASH, true)
        .await
        .unwrap();
    assert_eq!(
        set_own_display_name(&repo, &alice, "  Alice Liddell ")
            .await
            .unwrap()
            .as_deref(),
        Some("Alice Liddell")
    );
    assert_eq!(
        set_own_display_name(&repo, &alice, " ").await.unwrap(),
        None,
        "blank clears it"
    );
    assert!(matches!(
        set_own_display_name(&repo, &alice, &"x".repeat(MAX_DISPLAY_NAME_CHARS + 1)).await,
        Err(AppError::BadRequest(_))
    ));
    assert!(matches!(
        set_service_account_display_name(&repo, alice.id, "Alice").await,
        Err(AppError::BadRequest(_))
    ));
    assert!(matches!(
        set_service_account_display_name(&repo, 9999, "Ghost").await,
        Err(AppError::NotFound(_))
    ));
    assert_eq!(
        set_service_account_display_name(&repo, jenkins.id, "Penguin CI build")
            .await
            .unwrap(),
        ("jenkins".to_string(), Some("Penguin CI build".to_string()))
    );
    assert_eq!(
        display_names(&repo)
            .await
            .unwrap()
            .get(&jenkins.id)
            .map(String::as_str),
        Some("Penguin CI build")
    );

    let entry = |username: &str| AuditLogEntry {
        id: 0,
        timestamp: String::new(),
        username: username.to_string(),
        action: "X".to_string(),
        details: String::new(),
        service: None,
        version: None,
        action_type: None,
        diff: None,
        stream: None,
    };
    let views = with_display_names(&repo, vec![entry("jenkins"), entry("gone")])
        .await
        .unwrap();
    assert_eq!(views[0].display_name.as_deref(), Some("Penguin CI build"));
    assert_eq!(views[1].display_name, None);
}

#[tokio::test]
async fn oidc_complete_mints_a_session_for_the_verified_identity() {
    let repo = repo_with_oidc_config().await;
    let flow = OidcFlowState {
        state: "st".to_string(),
        nonce: "no".to_string(),
        pkce_verifier: "pk".to_string(),
    };
    let session = oidc_complete(
        &repo,
        &no_root_users(),
        &StubOidc,
        "good".to_string(),
        "st",
        flow,
    )
    .await
    .unwrap();
    assert!(!session.token.is_empty());
    let alice = repo.find_user("alice").await.unwrap().unwrap();
    assert_eq!(
        user_profile(&repo, alice.id)
            .await
            .unwrap()
            .display_name
            .as_deref(),
        Some("Alice Liddell"),
        "the provider's name claim"
    );
    assert_eq!(
        repo.session_sign_in(&session.token).await.unwrap(),
        Some(SignInMethod::Oidc)
    );
}

#[tokio::test]
async fn oidc_complete_refuses_a_state_mismatch() {
    let repo = repo_with_oidc_config().await;
    let flow = OidcFlowState {
        state: "st".to_string(),
        nonce: "no".to_string(),
        pkce_verifier: "pk".to_string(),
    };
    let result = oidc_complete(
        &repo,
        &no_root_users(),
        &StubOidc,
        "good".to_string(),
        "forged",
        flow,
    )
    .await;
    assert!(matches!(result, Err(AppError::Unauthorized)));
    assert!(repo.find_user("alice").await.unwrap().is_none());
}

#[test]
fn test_hash_and_verify_password() {
    let hash = hash_password("secret123").unwrap();
    assert!(verify_password("secret123", &hash).unwrap());
    assert!(!verify_password("wrong", &hash).unwrap());
}

// Stored hashes outlive the argon2 crate version that wrote them: this one
// was made by argon2 0.5.3, so users can still sign in after an upgrade.
#[test]
fn verifies_a_hash_written_by_an_older_argon2() {
    let hash = "$argon2id$v=19$m=19456,t=2,p=1$c2Fuc2hhaW5zYWx0MDU$r6vcRDZePuZFWIMJ1VJv/jf0qUs11fNBRJnr1aqR67s";
    assert!(verify_password("correct horse", hash).unwrap());
    assert!(!verify_password("wrong", hash).unwrap());
}

// New hashes keep the PHC format and the parameters the old ones carry.
#[test]
fn hashes_with_the_same_argon2id_parameters() {
    let hash = hash_password("secret123").unwrap();
    assert!(
        hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
        "{hash}"
    );
}

// The blocking-pool wrappers must behave exactly like the sync functions:
// same acceptance, same rejection, hashes interchangeable between the two.
#[tokio::test]
async fn test_hash_and_verify_password_async() {
    let hash = hash_password_async("secret123").await.unwrap();
    assert!(verify_password_async("secret123", &hash).await.unwrap());
    assert!(!verify_password_async("wrong", &hash).await.unwrap());
    assert!(verify_password("secret123", &hash).unwrap());
    let sync_hash = hash_password("secret123").unwrap();
    assert!(
        verify_password_async("secret123", &sync_hash)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn test_ensure_initial_admin_creates_user() {
    let repo = MockRepo::new();
    ensure_initial_admin(
        &repo,
        "http://127.0.0.1:3000/admin.html",
        &std::env::temp_dir().join("sanshain-auth_service-1816-initial-admin-password"),
    )
    .await
    .unwrap();
    let users = repo.list_users().await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].username, "root");
    let roles = repo
        .list_user_roles(users[0].id)
        .await
        .expect("roles readable");
    assert_eq!(
        roles,
        vec!["admin".to_string()],
        "the bootstrap account's authority is an explicit grant now"
    );
}

#[tokio::test]
async fn test_ensure_initial_admin_skips_when_users_exist() {
    let repo = MockRepo::new();
    repo.create_user("existing", "hash", true).await.unwrap();
    ensure_initial_admin(
        &repo,
        "http://127.0.0.1:3000/admin.html",
        &std::env::temp_dir().join("sanshain-auth_service-1837-initial-admin-password"),
    )
    .await
    .unwrap();
    let users = repo.list_users().await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].username, "existing");
}

#[tokio::test]
async fn test_login_success() {
    let repo = MockRepo::new();
    let hash = hash_password("pass").unwrap();
    repo.create_user("alice", &hash, true).await.unwrap();
    let (session, user) = login(&repo, "alice", "pass").await.unwrap();
    assert!(!session.token.is_empty());
    assert_eq!(user.username, "alice");
}

#[tokio::test]
async fn test_login_wrong_password() {
    let repo = MockRepo::new();
    let hash = hash_password("pass").unwrap();
    repo.create_user("alice", &hash, true).await.unwrap();
    let err = login(&repo, "alice", "wrong").await.unwrap_err();
    assert!(matches!(err, AppError::Unauthorized));
}

#[tokio::test]
async fn test_login_unapproved_user() {
    let repo = MockRepo::new();
    let hash = hash_password("pass").unwrap();
    repo.create_user("bob", &hash, false).await.unwrap();
    let err = login(&repo, "bob", "pass").await.unwrap_err();
    assert!(matches!(err, AppError::Forbidden));
}

#[tokio::test]
async fn test_register_user_success() {
    let repo = MockRepo::new();
    repo.set_setting("auth_mode", "local").await.unwrap();
    repo.set_setting("registration_enabled", "true")
        .await
        .unwrap();
    register_user(&repo, &no_root_users(), "newuser", "pass123")
        .await
        .unwrap();
    let user = repo.find_user("newuser").await.unwrap().unwrap();
    assert_eq!(user.username, "newuser");
}

/// A root username holds every permission by pure name match, so an
/// unclaimed one must never be claimable through open registration.
#[tokio::test]
async fn register_rejects_a_reserved_root_username() {
    let repo = MockRepo::new();
    repo.set_setting("auth_mode", "local").await.unwrap();
    repo.set_setting("registration_enabled", "true")
        .await
        .unwrap();
    let root_users = crate::domain::permissions::RootUsers::resolve(Some("ops-root"), None);
    let err = register_user(&repo, &root_users, "ops-root", "pass123")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::Conflict(_)));
    assert!(repo.find_user("ops-root").await.unwrap().is_none());
}

/// Startup claims unclaimed root names with locked accounts, and leaves
/// accounts that already exist alone.
#[tokio::test]
async fn claim_root_usernames_creates_locked_accounts_once() {
    let repo = MockRepo::new();
    let existing_hash = hash_password("kept").unwrap();
    repo.create_user("alice", &existing_hash, true)
        .await
        .unwrap();
    let root_users = crate::domain::permissions::RootUsers::resolve(Some("alice, ops-root"), None);

    claim_root_usernames(&repo, &root_users).await.unwrap();

    let claimed = repo.find_user("ops-root").await.unwrap().unwrap();
    assert!(claimed.approved);
    let alice = repo.find_user("alice").await.unwrap().unwrap();
    assert_eq!(
        alice.password_hash, existing_hash,
        "an already-claimed name must not be touched"
    );

    // Idempotent across restarts: the claimed account is not recreated.
    let claimed_hash = claimed.password_hash.clone();
    claim_root_usernames(&repo, &root_users).await.unwrap();
    let claimed_again = repo.find_user("ops-root").await.unwrap().unwrap();
    assert_eq!(claimed_again.password_hash, claimed_hash);
}

#[tokio::test]
async fn test_register_user_duplicate() {
    let repo = MockRepo::new();
    repo.set_setting("auth_mode", "local").await.unwrap();
    repo.set_setting("registration_enabled", "true")
        .await
        .unwrap();
    register_user(&repo, &no_root_users(), "dup", "pass")
        .await
        .unwrap();
    let err = register_user(&repo, &no_root_users(), "dup", "pass")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::Conflict(_)));
}

#[tokio::test]
async fn test_change_password() {
    let repo = MockRepo::new();
    let hash = hash_password("old").unwrap();
    let user = repo.create_user("u", &hash, true).await.unwrap();
    change_password(
        &repo,
        &user,
        None,
        "old",
        "new",
        std::path::Path::new("/nonexistent/initial-admin-password"),
    )
    .await
    .unwrap();
    login(&repo, "u", "new").await.unwrap();
}
/// A directory that accepts every bind must still not let an empty
/// password through the provider path.
struct AcceptingProvider;

impl AuthProvider for AcceptingProvider {
    async fn authenticate(
        &self,
        username: &str,
        _password: &str,
    ) -> Result<AuthenticatedUser, crate::domain::ports::AuthProviderError> {
        Ok(AuthenticatedUser {
            username: username.to_string(),
            ..Default::default()
        })
    }

    async fn test_connection(&self) -> Result<(), crate::domain::ports::AuthProviderError> {
        Ok(())
    }
}

/// What the claim log line promises: the first directory login under a
/// claimed root name signs in as the placeholder row, which becomes that
/// user's shadow account; the random local password stays unusable.
#[tokio::test]
async fn directory_login_signs_in_as_the_claimed_root_placeholder() {
    let repo = MockRepo::new();
    let root_users = crate::domain::permissions::RootUsers::resolve(Some("ops-root"), None);
    claim_root_usernames(&repo, &root_users).await.unwrap();
    let placeholder = repo.find_user("ops-root").await.unwrap().unwrap();

    let session = login_with_provider(&repo, &AcceptingProvider, "ops-root", "dir-pass")
        .await
        .unwrap();

    assert_eq!(session.user_id, placeholder.id);
    assert_eq!(repo.user_count().await.unwrap(), 1, "no second account");
    let err = login(&repo, "ops-root", "dir-pass").await.unwrap_err();
    assert!(
        matches!(err, AppError::Unauthorized),
        "the directory password is not a local one"
    );
}
#[test]
fn initial_admin_url_prefers_the_public_base_url() {
    assert_eq!(
        initial_admin_url(Some("https://sanshain.corp"), "0.0.0.0:3000"),
        "https://sanshain.corp/admin.html"
    );
    assert_eq!(
        initial_admin_url(Some("https://sanshain.corp/"), "0.0.0.0:3000"),
        "https://sanshain.corp/admin.html"
    );
    assert_eq!(
        initial_admin_url(None, "127.0.0.1:3000"),
        "http://127.0.0.1:3000/admin.html"
    );
}

#[tokio::test]
async fn dev_user_never_signs_in_and_an_old_one_is_locked() {
    let repo = MockRepo::new();
    let dev = ensure_dev_user(&repo).await.unwrap();
    assert!(dev.is_service_account());
    assert!(matches!(
        login(&repo, "dev_user", "dev_user_internal").await,
        Err(AppError::Unauthorized)
    ));

    // One created before 2.10, with the password from the source.
    let repo = MockRepo::new();
    let old = repo
        .create_user(
            "dev_user",
            &hash_password("dev_user_internal").unwrap(),
            true,
        )
        .await
        .unwrap();
    assert!(login(&repo, "dev_user", "dev_user_internal").await.is_ok());
    assert!(lock_dev_user(&repo).await.unwrap());
    assert!(!lock_dev_user(&repo).await.unwrap(), "only once");
    assert!(matches!(
        login(&repo, "dev_user", "dev_user_internal").await,
        Err(AppError::Unauthorized)
    ));
    assert_eq!(
        ensure_dev_user(&repo).await.unwrap().id,
        old.id,
        "same account"
    );
}

#[test]
fn initial_auth_mode_defaults_to_off_and_gates_dev() {
    assert_eq!(initial_auth_mode(None, false), Ok(AuthMode::Disabled));
    assert_eq!(initial_auth_mode(Some("  "), false), Ok(AuthMode::Disabled));
    assert_eq!(initial_auth_mode(Some("local"), false), Ok(AuthMode::Local));
    assert_eq!(initial_auth_mode(Some("ldap"), false), Ok(AuthMode::Ldap));
    assert_eq!(initial_auth_mode(Some("dev"), true), Ok(AuthMode::Dev));
    assert!(
        initial_auth_mode(Some("dev"), false)
            .unwrap_err()
            .contains("ALLOW_INSECURE_DEV_MODE")
    );
    assert!(
        initial_auth_mode(Some("kerberos"), true)
            .unwrap_err()
            .contains("kerberos")
    );
}

#[test]
fn initial_admin_password_treats_empty_as_unset() {
    assert_eq!(
        initial_admin_password(Some("configured".to_string())),
        InitialAdminPassword::Configured("configured".to_string())
    );
    for unset in [None, Some(String::new()), Some("   ".to_string())] {
        let InitialAdminPassword::Generated(password) = initial_admin_password(unset) else {
            panic!("an unset password is generated");
        };
        assert_eq!(password.len(), 16, "a random password, not the empty one");
        assert!(password.chars().all(|c| c.is_ascii_alphanumeric()));
    }
}

/// The first start's message never carries the password: a configured one
/// would land in the collected logs next to the Secret that holds it, a
/// generated one is handed over through the file.
#[test]
fn initial_setup_message_never_shows_the_password() {
    let file = std::path::Path::new("/data/initial-admin-password");
    let url = "https://sanshain.example/admin.html";
    let configured = initial_setup_message(
        "root",
        &InitialAdminPassword::Configured("s3cret-from-secret".to_string()),
        file,
        url,
    );
    assert_eq!(
        configured,
        "[INITIAL SETUP] Admin user created. Username: root; the password is INITIAL_ADMIN_PASSWORD\n\
             [INITIAL SETUP] Change this password immediately at https://sanshain.example/admin.html"
    );
    let generated = initial_setup_message(
        "root",
        &InitialAdminPassword::Generated("Gen3ratedPassw0rd".to_string()),
        file,
        url,
    );
    assert_eq!(
        generated,
        "[INITIAL SETUP] Admin user created. Username: root; the generated password is in \
             /data/initial-admin-password (deleted after the first password change)\n\
             [INITIAL SETUP] Change this password immediately at https://sanshain.example/admin.html"
    );
}

fn fresh_password_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sanshain-{name}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("initial-admin-password")
}

#[tokio::test]
async fn a_generated_password_is_written_to_the_file_only_the_owner_reads() {
    if std::env::var_os("INITIAL_ADMIN_PASSWORD").is_some() {
        return; // configured: nothing is generated
    }
    let repo = MockRepo::new();
    let file = fresh_password_file("generated");
    ensure_initial_admin(&repo, "http://127.0.0.1:3000/admin.html", &file)
        .await
        .unwrap();
    let content = std::fs::read_to_string(&file).unwrap();
    let password = content.strip_suffix('\n').unwrap();
    assert_eq!(password.len(), 16);
    login(&repo, "root", password).await.unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[tokio::test]
async fn an_unwritable_password_file_stops_the_start_before_the_account_exists() {
    if std::env::var_os("INITIAL_ADMIN_PASSWORD").is_some() {
        return;
    }
    let repo = MockRepo::new();
    let file = std::path::Path::new("/nonexistent-sanshain-dir/initial-admin-password");
    let err = ensure_initial_admin(&repo, "http://127.0.0.1:3000/admin.html", file)
        .await
        .unwrap_err();
    let AppError::Internal(message) = err else {
        panic!("an internal error, got {err:?}");
    };
    assert!(message.contains("/nonexistent-sanshain-dir/initial-admin-password"));
    assert!(message.contains("set INITIAL_ADMIN_PASSWORD instead"));
    assert!(repo.list_users().await.unwrap().is_empty());
}

#[tokio::test]
async fn changing_the_initial_password_deletes_its_file() {
    let repo = MockRepo::new();
    let user = repo
        .create_user("root", &hash_password("Gen3rated").unwrap(), true)
        .await
        .unwrap();
    let file = fresh_password_file("change");
    std::fs::write(&file, "Gen3rated\n").unwrap();
    change_password(&repo, &user, None, "Gen3rated", "chosen", &file)
        .await
        .unwrap();
    assert!(!file.exists());
}

#[tokio::test]
async fn changing_another_password_keeps_the_file() {
    let repo = MockRepo::new();
    let user = repo
        .create_user("alice", &hash_password("old").unwrap(), true)
        .await
        .unwrap();
    let file = fresh_password_file("other");
    std::fs::write(&file, "Gen3rated\n").unwrap();
    change_password(&repo, &user, None, "old", "new", &file)
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "Gen3rated\n");
}

/// Defect 1 of 2.6.1: an account created with the hash of "" (the shipped
/// Helm and Kustomize Secrets rendered an empty INITIAL_ADMIN_PASSWORD)
/// must not be enterable with an empty password.
#[tokio::test]
async fn login_refuses_an_empty_password() {
    let repo = MockRepo::new();
    let hash = hash_password("").unwrap();
    repo.create_user("root", &hash, true).await.unwrap();
    let err = login(&repo, "root", "").await.unwrap_err();
    assert!(matches!(err, AppError::Unauthorized));
}

#[tokio::test]
async fn directory_login_refuses_an_empty_password() {
    let repo = MockRepo::new();
    let err = login_with_provider(&repo, &AcceptingProvider, "alice", "")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::Unauthorized));
    assert!(
        repo.find_user("alice").await.unwrap().is_none(),
        "no shadow account for a refused login"
    );
}
