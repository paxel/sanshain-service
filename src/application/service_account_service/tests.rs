
use super::*;
use crate::application::mock_repo::MockRepo;
use crate::application::sign_in_service::verify_password_local_first;
use crate::domain::permissions::Role;

fn actor(user: &User, roles: Vec<Role>) -> Actor {
    Actor {
        user_id: user.id,
        username: user.username.clone(),
        is_root: false,
        roles,
        directory_groups: Vec::new(),
    }
}

struct AcceptAll;

impl crate::domain::ports::AuthProvider for AcceptAll {
    async fn authenticate(
        &self,
        username: &str,
        _password: &str,
    ) -> Result<crate::domain::models::AuthenticatedUser, crate::domain::ports::AuthProviderError>
    {
        Ok(crate::domain::models::AuthenticatedUser {
            username: username.to_string(),
            ..Default::default()
        })
    }

    async fn test_connection(&self) -> Result<(), crate::domain::ports::AuthProviderError> {
        Ok(())
    }
}

fn no_roots() -> RootUsers {
    RootUsers::resolve(Some("ops-root"), None)
}

fn request<'a>(name: &'a str, for_user: Option<&'a str>) -> TokenRequest<'a> {
    TokenRequest {
        name,
        expires_in_days: 30,
        scope: ApiTokenScope::Full,
        for_user,
    }
}

#[tokio::test]
async fn a_service_account_is_created_ready_and_never_signs_in() {
    let repo = MockRepo::new();
    let jenkins = create_service_account(&repo, &no_roots(), " jenkins ")
        .await
        .unwrap();
    assert_eq!(jenkins.username, "jenkins");
    assert!(jenkins.approved && jenkins.is_service_account());

    for password in ["", "!service-account", "anything"] {
        // A directory that accepts everything still does not let it in.
        let err = verify_password_local_first(&repo, Some(&AcceptAll), "jenkins", password)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Unauthorized), "{password:?}");
    }
    let reasons: Vec<String> = repo
        .audit_logs
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.action == "SIGN_IN_REFUSED")
        .map(|e| format!("{} {}", e.username, e.details))
        .collect();
    assert_eq!(
        reasons,
        [
            "j***s empty password",
            "j***s service account",
            "j***s service account"
        ]
    );
    assert!(matches!(
        super::super::auth_service::login(&repo, "jenkins", "!service-account").await,
        Err(AppError::Unauthorized)
    ));
}

#[tokio::test]
async fn names_are_checked_like_registration() {
    let repo = MockRepo::new();
    repo.create_user("taken", "x", true).await.unwrap();
    for (name, conflict) in [
        ("taken", true),
        ("ops-root", true),
        ("", false),
        ("two words", false),
    ] {
        let err = create_service_account(&repo, &no_roots(), name)
            .await
            .unwrap_err();
        assert_eq!(
            matches!(err, AppError::Conflict(_)),
            conflict,
            "{name:?}: {err:?}"
        );
    }
}

#[tokio::test]
async fn user_managers_issue_see_and_revoke_service_account_tokens() {
    let repo = MockRepo::new();
    let jenkins = create_service_account(&repo, &no_roots(), "jenkins")
        .await
        .unwrap();
    let alice = repo.create_user("alice", "x", true).await.unwrap();
    let bob = repo.create_user("bob", "x", true).await.unwrap();
    let carol = repo.create_user("carol", "x", true).await.unwrap();
    let alice = actor(&alice, vec![Role::UserManager]);
    let bob = actor(&bob, vec![Role::UserManager]);
    let carol = actor(&carol, Vec::new());

    let (id, raw) = issue_token(&repo, &alice, request("ci", Some("jenkins")))
        .await
        .unwrap();
    assert!(raw.starts_with("san_"));
    let tokens = list_api_tokens(&repo, jenkins.id).await.unwrap();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].issued_by.as_deref(), Some("alice"));

    // Every user manager sees it, marked; a plain user does not.
    let seen = list_tokens_for(&repo, &bob).await.unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].for_user.as_deref(), Some("jenkins"));
    assert!(list_tokens_for(&repo, &carol).await.unwrap().is_empty());

    // A plain user can neither issue nor revoke one.
    let err = issue_token(&repo, &carol, request("x", Some("jenkins")))
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::ForbiddenWithReason(_)));
    assert!(!revoke_token_as(&repo, &carol, &id).await.unwrap());

    // Bob revokes the token Alice issued.
    assert!(revoke_token_as(&repo, &bob, &id).await.unwrap());
    assert!(list_api_tokens(&repo, jenkins.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn tokens_are_issued_only_for_service_accounts() {
    let repo = MockRepo::new();
    let alice = repo.create_user("alice", "x", true).await.unwrap();
    repo.create_user("dave", "x", true).await.unwrap();
    let alice = actor(&alice, vec![Role::Admin]);
    for target in ["dave", "nobody"] {
        let err = issue_token(&repo, &alice, request("t", Some(target)))
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::BadRequest(_)), "{target}");
    }
    // No target: the caller's own token, as before.
    issue_token(&repo, &alice, request("mine", None))
        .await
        .unwrap();
    let mine = list_tokens_for(&repo, &alice).await.unwrap();
    assert_eq!(mine.len(), 1);
    assert!(mine[0].for_user.is_none() && mine[0].token.issued_by.is_none());
}
