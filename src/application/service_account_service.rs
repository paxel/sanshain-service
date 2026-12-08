//! Service accounts: accounts an administrator creates for automation, such
//! as a `jenkins` that provides from CI. They have no password and never sign
//! in; holders of `manage_users` issue their API tokens, see every one of
//! them on the token page with who issued it, and may revoke any of them.

use super::auth_service::{create_api_token_issued, list_api_tokens};
use crate::domain::models::{
    ApiToken, ApiTokenScope, AppError, SERVICE_ACCOUNT_PASSWORD_HASH, User,
};
use crate::domain::permissions::{Actor, Permission, RootUsers};
use crate::domain::ports::SpecRepository;
use tracing::instrument;

/// Create the service account `username`.
#[instrument(skip_all)]
pub async fn create_service_account(
    repo: &impl SpecRepository,
    root_users: &RootUsers,
    username: &str,
) -> Result<User, AppError> {
    let username = username.trim();
    if username.is_empty() || username.chars().any(char::is_whitespace) {
        return Err(AppError::BadRequest(
            "a service account needs a name without spaces".to_string(),
        ));
    }
    if root_users.contains(username) {
        return Err(AppError::Conflict("This username is reserved".to_string()));
    }
    if repo.find_user(username).await?.is_some() {
        return Err(AppError::Conflict("User already exists".to_string()));
    }
    Ok(repo
        .create_user(username, SERVICE_ACCOUNT_PASSWORD_HASH, true)
        .await?)
}

async fn service_accounts(repo: &impl SpecRepository) -> Result<Vec<User>, AppError> {
    Ok(repo
        .list_users()
        .await?
        .into_iter()
        .filter(User::is_service_account)
        .collect())
}

/// A token on the token page: the caller's own, or one of a service account.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ListedToken {
    #[serde(flatten)]
    pub token: ApiToken,
    /// The service account the token belongs to; none for the caller's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub for_user: Option<String>,
}

/// The caller's tokens, and for holders of `manage_users` every service
/// account's tokens too.
pub async fn list_tokens_for(
    repo: &impl SpecRepository,
    actor: &Actor,
) -> Result<Vec<ListedToken>, AppError> {
    let mut listed: Vec<ListedToken> = list_api_tokens(repo, actor.user_id)
        .await?
        .into_iter()
        .map(|token| ListedToken {
            token,
            for_user: None,
        })
        .collect();
    if actor.has_permission(Permission::ManageUsers) {
        for account in service_accounts(repo).await? {
            listed.extend(
                list_api_tokens(repo, account.id)
                    .await?
                    .into_iter()
                    .map(|token| ListedToken {
                        token,
                        for_user: Some(account.username.clone()),
                    }),
            );
        }
    }
    Ok(listed)
}

/// What a new token is for.
pub struct TokenRequest<'a> {
    pub name: &'a str,
    pub expires_in_days: u64,
    pub scope: ApiTokenScope,
    /// A service account to issue it for; the caller's own when none.
    pub for_user: Option<&'a str>,
}

/// Create a token for the caller, or issue one for a service account.
#[instrument(skip_all)]
pub async fn issue_token(
    repo: &impl SpecRepository,
    actor: &Actor,
    request: TokenRequest<'_>,
) -> Result<(String, String), AppError> {
    let Some(for_user) = request.for_user.filter(|u| !u.is_empty()) else {
        return create_api_token_issued(
            repo,
            actor.user_id,
            request.name,
            request.expires_in_days,
            request.scope,
            None,
        )
        .await;
    };
    if !actor.has_permission(Permission::ManageUsers) {
        return Err(AppError::ForbiddenWithReason(
            "issuing a token for a service account needs manage_users".to_string(),
        ));
    }
    let account = repo
        .find_user(for_user)
        .await?
        .filter(User::is_service_account)
        .ok_or_else(|| {
            AppError::BadRequest(format!(
                "'{for_user}' is not a service account; tokens are issued only for those"
            ))
        })?;
    create_api_token_issued(
        repo,
        account.id,
        request.name,
        request.expires_in_days,
        request.scope,
        Some(&actor.username),
    )
    .await
}

/// Revoke a token of the caller's, or, for holders of `manage_users`, of any
/// service account. Answers whether one went.
pub async fn revoke_token_as(
    repo: &impl SpecRepository,
    actor: &Actor,
    token_id: &str,
) -> Result<bool, AppError> {
    if repo.delete_api_token(token_id, actor.user_id).await? {
        return Ok(true);
    }
    if actor.has_permission(Permission::ManageUsers) {
        for account in service_accounts(repo).await? {
            if repo.delete_api_token(token_id, account.id).await? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests;
