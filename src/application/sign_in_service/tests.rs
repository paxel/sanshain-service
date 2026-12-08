
use super::*;
use crate::application::auth_service::hash_password;
use crate::application::mock_repo::MockRepo;
use crate::domain::models::AuthenticatedUser;
use crate::domain::ports::AuthProviderError;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A directory that accepts one password and counts every bind, so a test
/// can see whether a password reached it at all.
struct Directory {
    password: &'static str,
    binds: AtomicUsize,
}

impl Directory {
    fn accepting(password: &'static str) -> Self {
        Directory {
            password,
            binds: AtomicUsize::new(0),
        }
    }
    fn binds(&self) -> usize {
        self.binds.load(Ordering::SeqCst)
    }
}

fn roots() -> RootUsers {
    RootUsers::resolve(Some("root"), None)
}

fn entry(username: &str, id: &str, email: &str) -> AuthenticatedUser {
    AuthenticatedUser {
        username: username.to_string(),
        display_name: None,
        email: Some(email.to_string()),
        directory_id: Some(id.to_string()),
    }
}

#[tokio::test]
async fn an_e_mail_sign_in_lands_on_the_account_of_the_short_name_and_folds_the_duplicate() {
    let repo = repo_with("erin", "x", true).await;
    let erin = repo.find_user("erin").await.unwrap().unwrap();
    // Before 2.11 the e-mail sign-in made a second account.
    let dup = repo
        .create_user("a.smart@alva.com", "hash", true)
        .await
        .unwrap();
    repo.grant_user_role(dup.id, "releaser").await.unwrap();

    let session = start_session(
        &repo,
        &roots(),
        Verified::Directory(
            Some(dup.clone()),
            entry("erin", "uuid:1", "a.smart@alva.com"),
        ),
    )
    .await
    .unwrap();
    assert_eq!(session.user_id, erin.id, "one account: the short name's");
    assert!(repo.find_user("a.smart@alva.com").await.unwrap().is_none());
    assert_eq!(
        repo.list_user_roles(erin.id).await.unwrap(),
        vec!["releaser".to_string()],
        "the duplicate's roles came along"
    );
    let logs = repo.audit_logs.lock().unwrap().clone();
    assert!(logs.iter().any(|l| l.action == "MERGE_USER"));

    // The short name later: same account, found by the directory ID.
    let session = start_session(
        &repo,
        &roots(),
        Verified::Directory(
            Some(erin.clone()),
            entry("erin", "uuid:1", "a.smart@alva.com"),
        ),
    )
    .await
    .unwrap();
    assert_eq!(session.user_id, erin.id);
}

#[tokio::test]
async fn a_rename_in_the_directory_renames_the_account() {
    let repo = MockRepo::new();
    let first = start_session(
        &repo,
        &roots(),
        Verified::Directory(None, entry("erin", "uuid:7", "erin@alva.com")),
    )
    .await
    .unwrap();
    let session = start_session(
        &repo,
        &roots(),
        Verified::Directory(
            None,
            entry("erin.renamed", "uuid:7", "erin.renamed@alva.com"),
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        session.user_id, first.user_id,
        "recognised by the directory ID"
    );
    assert!(repo.find_user("erin").await.unwrap().is_none());
    let renamed = repo.find_user("erin.renamed").await.unwrap().unwrap();
    assert_eq!(renamed.id, first.user_id);
    let logs = repo.audit_logs.lock().unwrap().clone();
    assert!(logs.iter().any(|l| l.action == "RENAME_USER"));
}

#[tokio::test]
async fn a_root_name_is_neither_renamed_nor_merged() {
    let repo = repo_with("root", "x", true).await;
    let root = repo.find_user("root").await.unwrap().unwrap();
    let session = start_session(
        &repo,
        &roots(),
        Verified::Directory(Some(root.clone()), entry("rsmith", "uuid:9", "r@alva.com")),
    )
    .await
    .unwrap();
    assert_eq!(session.user_id, root.id);
    assert!(
        repo.find_user("root").await.unwrap().is_some(),
        "still root"
    );
    assert!(repo.find_user("rsmith").await.unwrap().is_none());
}

impl AuthProvider for Directory {
    async fn authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> Result<AuthenticatedUser, AuthProviderError> {
        self.binds.fetch_add(1, Ordering::SeqCst);
        if password == self.password {
            Ok(AuthenticatedUser {
                username: username.to_string(),
                display_name: Some(format!("{username} from the directory")),
                email: Some(format!(" {}@Example.com ", username.to_uppercase())),
                directory_id: None,
            })
        } else {
            Err(AuthProviderError::InvalidCredentials)
        }
    }

    async fn test_connection(&self) -> Result<(), AuthProviderError> {
        Ok(())
    }
}

fn no_directory() -> Option<&'static Directory> {
    None
}

async fn repo_with(username: &str, password: &str, approved: bool) -> MockRepo {
    let repo = MockRepo::new();
    repo.create_user(username, &hash_password(password).unwrap(), approved)
        .await
        .unwrap();
    repo
}

#[tokio::test]
async fn a_matching_local_password_never_reaches_the_directory() {
    let repo = repo_with("erin", "local-pass", true).await;
    let directory = Directory::accepting("ldap-pass");
    let verified = verify_password_local_first(&repo, Some(&directory), "erin", "local-pass")
        .await
        .unwrap();
    assert!(matches!(verified, Verified::Local(ref u) if u.username == "erin"));
    assert_eq!(
        directory.binds(),
        0,
        "no bind, so no failed bind towards a lockout"
    );
}

#[tokio::test]
async fn the_directory_password_signs_in_as_the_same_account() {
    let repo = repo_with("erin", "local-pass", true).await;
    let directory = Directory::accepting("ldap-pass");
    let verified = verify_password_local_first(&repo, Some(&directory), "erin", "ldap-pass")
        .await
        .unwrap();
    assert!(matches!(verified, Verified::Directory(Some(ref u), _) if u.username == "erin"));
    assert_eq!(directory.binds(), 1);
    let session = start_session(&repo, &roots(), verified).await.unwrap();
    assert_eq!(
        repo.session_sign_in(&session.token).await.unwrap(),
        Some(SignInMethod::Ldap),
        "the same account, signed in through the directory"
    );

    let verified = verify_password_local_first(&repo, Some(&directory), "erin", "local-pass")
        .await
        .unwrap();
    let session = start_session(&repo, &roots(), verified).await.unwrap();
    assert_eq!(
        repo.session_sign_in(&session.token).await.unwrap(),
        Some(SignInMethod::Local)
    );
}

#[tokio::test]
async fn a_directory_user_without_an_account_is_verified_but_not_created() {
    let repo = MockRepo::new();
    let directory = Directory::accepting("ldap-pass");
    let verified = verify_password_local_first(&repo, Some(&directory), "dana", "ldap-pass")
        .await
        .unwrap();
    assert!(matches!(verified, Verified::Directory(None, _)));
    assert!(repo.find_user("dana").await.unwrap().is_none());
    let session = start_session(&repo, &roots(), verified).await.unwrap();
    assert!(
        repo.find_user("dana").await.unwrap().is_some(),
        "created on the session"
    );
    assert_eq!(
        repo.session_sign_in(&session.token).await.unwrap(),
        Some(SignInMethod::Ldap)
    );
    let dana = repo.find_user("dana").await.unwrap().unwrap();
    let profile = super::super::auth_service::user_profile(&repo, dana.id)
        .await
        .unwrap();
    assert_eq!(
        profile.display_name.as_deref(),
        Some("dana from the directory")
    );
    assert!(profile.display_name_from_provider());
    assert_eq!(
        profile.avatar_hash,
        Some(super::super::auth_service::gravatar_key("dana@example.com")),
        "the directory's mail, trimmed and lowercased"
    );
    let err = super::super::auth_service::set_own_display_name(&repo, &dana, "Dana")
        .await
        .unwrap_err();
    assert!(
        matches!(err, AppError::BadRequest(_)),
        "the directory owns it"
    );
}

#[tokio::test]
async fn an_unapproved_local_account_still_gets_the_directory_answer() {
    let repo = repo_with("newbie", "local-pass", false).await;
    let directory = Directory::accepting("ldap-pass");
    let verified = verify_password_local_first(&repo, Some(&directory), "newbie", "ldap-pass")
        .await
        .unwrap();
    assert!(matches!(verified, Verified::Directory(Some(_), _)));

    let err = verify_password_local_first(&repo, Some(&directory), "newbie", "local-pass")
        .await
        .unwrap_err();
    assert!(
        matches!(err, AppError::Forbidden),
        "not approved, said as such"
    );
    let err = verify_password_local_first(&repo, no_directory(), "newbie", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::Unauthorized));
}

#[tokio::test]
async fn an_empty_password_is_refused_before_anything_is_asked() {
    let repo = repo_with("erin", "local-pass", true).await;
    let directory = Directory::accepting("");
    let err = verify_password_local_first(&repo, Some(&directory), "erin", "")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::Unauthorized));
    assert_eq!(directory.binds(), 0);
}

/// A directory that refuses everyone with the error it was built with.
struct Refusing(fn() -> AuthProviderError);

impl AuthProvider for Refusing {
    async fn authenticate(
        &self,
        _username: &str,
        _password: &str,
    ) -> Result<AuthenticatedUser, AuthProviderError> {
        Err((self.0)())
    }

    async fn test_connection(&self) -> Result<(), AuthProviderError> {
        Ok(())
    }
}

/// The refusals in the audit log, as (actor, reason).
fn refusals(repo: &MockRepo) -> Vec<(String, String)> {
    repo.audit_logs
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.action == "SIGN_IN_REFUSED")
        .map(|e| {
            assert_eq!(e.action_type.as_deref(), Some("REJECT"));
            (e.username.clone(), e.details.clone())
        })
        .collect()
}

#[tokio::test]
async fn a_refusal_is_audited_with_the_masked_name_and_the_reason() {
    let repo = repo_with("newbie", "local-pass", false).await;
    let cases: [(&str, &str, Option<Refusing>, AppError, &str); 6] = [
        ("", "", None, AppError::Unauthorized, "empty password"),
        (
            "newbie",
            "wrong",
            None,
            AppError::Unauthorized,
            "wrong password",
        ),
        (
            "newbie",
            "local-pass",
            Some(Refusing(|| {
                AuthProviderError::Refused(SignInRefusal::AccountLocked)
            })),
            AppError::Forbidden,
            "not approved",
        ),
        (
            "t.im@company.com",
            "pw",
            Some(Refusing(|| {
                AuthProviderError::Refused(SignInRefusal::AccountLocked)
            })),
            AppError::UnauthorizedWithReason(String::new()),
            "account locked",
        ),
        (
            "bob",
            "pw",
            Some(Refusing(|| AuthProviderError::Unreachable("down".into()))),
            AppError::UnauthorizedWithReason(String::new()),
            "directory unreachable",
        ),
        ("bob", "pw", None, AppError::Unauthorized, "no account"),
    ];
    let mut expected = Vec::new();
    for (name, password, directory, error, reason) in cases {
        let err = verify_password_local_first(&repo, directory.as_ref(), name, password)
            .await
            .unwrap_err();
        assert_eq!(
            std::mem::discriminant(&err),
            std::mem::discriminant(&error),
            "{name}: {reason}"
        );
        expected.push((mask_username(name), reason.to_string()));
    }
    assert_eq!(refusals(&repo), expected);
    assert_eq!(expected[3].0, "t***m@company.com");
}

#[tokio::test]
async fn the_directory_reason_wins_over_a_wrong_local_password() {
    let repo = repo_with("erin", "local-pass", true).await;
    let directory = Refusing(|| AuthProviderError::ConnectionFailed("bind".into()));
    verify_password_local_first(&repo, Some(&directory), "erin", "other")
        .await
        .unwrap_err();
    let directory = Refusing(|| AuthProviderError::InvalidCredentials);
    verify_password_local_first(&repo, Some(&directory), "erin", "other")
        .await
        .unwrap_err();
    assert_eq!(
        refusals(&repo),
        [
            ("e***n".to_string(), "directory error".to_string()),
            ("e***n".to_string(), "wrong password".to_string()),
        ]
    );
}

#[tokio::test]
async fn detailed_errors_name_every_reason_until_they_turn_themselves_off() {
    let repo = repo_with("erin", "local-pass", true).await;
    let wrong = || verify_password_local_first(&repo, no_directory(), "erin", "wrong");
    assert!(matches!(wrong().await.unwrap_err(), AppError::Unauthorized));

    let now = chrono::Utc::now();
    let until = set_detailed_sign_in_errors(&repo, true, now).await.unwrap();
    assert_eq!(until, Some(now + chrono::TimeDelta::minutes(15)));
    assert_eq!(detailed_sign_in_errors_until(&repo).await.unwrap(), until);
    assert!(matches!(
        wrong().await.unwrap_err(),
        AppError::UnauthorizedWithReason(ref m) if m == "The password is wrong."
    ));

    let lapsed = now - chrono::TimeDelta::minutes(16);
    set_detailed_sign_in_errors(&repo, true, lapsed)
        .await
        .unwrap();
    assert_eq!(
        detailed_sign_in_errors_until(&repo).await.unwrap(),
        None,
        "off by itself 15 minutes after it was turned on"
    );
    assert!(matches!(wrong().await.unwrap_err(), AppError::Unauthorized));

    set_detailed_sign_in_errors(&repo, true, now).await.unwrap();
    assert_eq!(
        set_detailed_sign_in_errors(&repo, false, now)
            .await
            .unwrap(),
        None
    );
    assert_eq!(detailed_sign_in_errors_until(&repo).await.unwrap(), None);
}

#[tokio::test]
async fn a_locked_account_is_told_without_details() {
    let repo = MockRepo::new();
    let directory = Refusing(|| AuthProviderError::Refused(SignInRefusal::AccountLocked));
    let err = verify_password_local_first(&repo, Some(&directory), "bob", "pw")
        .await
        .unwrap_err();
    assert!(
        matches!(err, AppError::UnauthorizedWithReason(ref m) if m.starts_with("Your directory account is locked")),
        "{err:?}"
    );
}

#[tokio::test]
async fn a_success_is_not_audited_as_a_refusal() {
    let repo = repo_with("erin", "local-pass", true).await;
    verify_password_local_first(&repo, no_directory(), "erin", "local-pass")
        .await
        .unwrap();
    assert!(refusals(&repo).is_empty());
}

#[tokio::test]
async fn off_remembers_the_source_it_interrupted() {
    let repo = MockRepo::new();
    repo.set_setting("auth_mode", "disabled").await.unwrap();
    assert_eq!(
        sign_in_source(&repo).await.unwrap(),
        AuthMode::Local,
        "fresh Off"
    );

    repo.set_setting("auth_mode", "ldap").await.unwrap();
    switch_auth_mode(&repo, AuthMode::Disabled).await.unwrap();
    assert_eq!(get_auth_mode(&repo).await.unwrap(), AuthMode::Disabled);
    assert_eq!(sign_in_source(&repo).await.unwrap(), AuthMode::Ldap);

    // Switching to Off again keeps what Off interrupted.
    switch_auth_mode(&repo, AuthMode::Disabled).await.unwrap();
    assert_eq!(sign_in_source(&repo).await.unwrap(), AuthMode::Ldap);

    switch_auth_mode(&repo, AuthMode::Oidc).await.unwrap();
    assert_eq!(sign_in_source(&repo).await.unwrap(), AuthMode::Oidc);
}

#[tokio::test]
async fn dev_mode_is_refused_while_its_gate_is_closed() {
    assert!(!super::super::auth_service::dev_mode_gate_open());
    let repo = MockRepo::new();
    repo.set_setting("auth_mode", "local").await.unwrap();
    let err = switch_auth_mode(&repo, AuthMode::Dev).await.unwrap_err();
    assert!(matches!(err, AppError::BadRequest(ref m) if m.contains("ALLOW_INSECURE_DEV_MODE")));
    assert_eq!(get_auth_mode(&repo).await.unwrap(), AuthMode::Local);
}

#[tokio::test]
async fn a_stored_dev_mode_without_its_gate_becomes_local() {
    assert!(!super::super::auth_service::dev_mode_gate_open());
    let repo = MockRepo::new();
    repo.set_setting("auth_mode", "dev").await.unwrap();
    assert!(settle_ungated_dev_mode(&repo).await.unwrap());
    assert_eq!(get_auth_mode(&repo).await.unwrap(), AuthMode::Local);
    assert!(!settle_ungated_dev_mode(&repo).await.unwrap(), "only once");

    repo.set_setting("auth_mode", "ldap").await.unwrap();
    assert!(!settle_ungated_dev_mode(&repo).await.unwrap());
    assert_eq!(get_auth_mode(&repo).await.unwrap(), AuthMode::Ldap);
}

#[tokio::test]
async fn registration_is_open_only_in_local_mode_with_its_switch_on() {
    let repo = MockRepo::new();
    for (mode, enabled, open) in [
        ("local", false, false),
        ("local", true, true),
        ("ldap", true, false),
        ("disabled", true, false),
        ("oidc", true, false),
    ] {
        repo.set_setting("auth_mode", mode).await.unwrap();
        set_registration_enabled(&repo, enabled).await.unwrap();
        assert_eq!(
            registration_open(&repo).await.unwrap(),
            open,
            "{mode} {enabled}"
        );
    }
}

#[tokio::test]
async fn login_options_tell_the_page_what_to_offer() {
    let repo = MockRepo::new();
    repo.set_setting("auth_mode", "local").await.unwrap();
    set_registration_enabled(&repo, true).await.unwrap();
    repo.set_setting("auto_approve_users", "true")
        .await
        .unwrap();
    let options = login_options(&repo).await.unwrap();
    assert!(options.registration && options.auto_approve);
    assert!(!options.sso && !options.admins_only);

    repo.set_setting(
            "oidc_config",
            r#"{"issuer_url":"https://idp.example","client_id":"c","redirect_url":"https://app.example/auth/oidc/callback"}"#,
        )
        .await
        .unwrap();
    assert!(
        !login_options(&repo).await.unwrap().sso,
        "configured, but not the source"
    );
    switch_auth_mode(&repo, AuthMode::Oidc).await.unwrap();
    assert!(login_options(&repo).await.unwrap().sso);
    switch_auth_mode(&repo, AuthMode::Disabled).await.unwrap();
    let options = login_options(&repo).await.unwrap();
    assert!(options.sso, "admins sign in through the remembered SSO");
    assert!(options.admins_only && !options.registration);
}

#[tokio::test]
async fn only_holders_of_manage_auth_config_may_sign_in_as_admins() {
    let repo = repo_with("admin-alice", "pw", true).await;
    let alice = repo.find_user("admin-alice").await.unwrap().unwrap();
    repo.grant_user_role(alice.id, "admin").await.unwrap();
    let bob = repo.create_user("bob", "x", true).await.unwrap();
    let roots = RootUsers::resolve(Some("ops-root"), None);

    assert!(
        may_sign_in_as_admin(&repo, &roots, "admin-alice", Some(&alice), &[])
            .await
            .unwrap()
    );
    assert!(
        !may_sign_in_as_admin(&repo, &roots, "bob", Some(&bob), &[])
            .await
            .unwrap()
    );
    assert!(
        may_sign_in_as_admin(&repo, &roots, "ops-root", None, &[])
            .await
            .unwrap()
    );
    assert!(
        !may_sign_in_as_admin(&repo, &roots, "stranger", None, &[])
            .await
            .unwrap()
    );
}
