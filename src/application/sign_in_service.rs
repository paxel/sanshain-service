//! Who may sign in, and how, under each auth mode.
//!
//! The mode is one of Off, Dev, Local, LDAP and OIDC. Off is maintenance: the
//! API answers 503 and only holders of `manage_auth_config` sign in, through
//! the source that was active before Off (remembered in
//! `auth_mode_before_off`) or a local password. Dev drops the token
//! requirement on the API and, like Off, admits only those holders to the web
//! UI. Local alone offers registration, behind its own switch. Under LDAP a
//! local password is checked first, so it never reaches the directory, where
//! a failed bind counts towards the account lockout.

use super::auth_service::{
    generate_random_password, get_auth_mode, get_auto_approve_users, get_oidc_config,
    hash_password_async, verify_password_async,
};
use crate::domain::models::{
    AppError, AuthMode, AuthenticatedUser, Session, SignInMethod, SignInRefusal, User,
    mask_username,
};
use crate::domain::permissions::{Actor, Permission, RootUsers};
use crate::domain::ports::{AuthProvider, AuthProviderError, NewAuditLog, SpecRepository};
use tracing::instrument;

const BEFORE_OFF_KEY: &str = "auth_mode_before_off";
const REGISTRATION_KEY: &str = "registration_enabled";
const DETAILED_ERRORS_KEY: &str = "detailed_sign_in_errors_until";

/// How long detailed sign-in errors stay on once turned on.
pub const DETAILED_ERRORS_MINUTES: i64 = 15;
const DETAILED_ERRORS_SECONDS: i64 = DETAILED_ERRORS_MINUTES * 60;

/// Until when the login page names every reason a sign-in was refused, or
/// `None` while it names only those a guesser learns nothing from
/// ([`SignInRefusal::message`]). Turns itself off at the stored time.
pub async fn detailed_sign_in_errors_until(
    repo: &impl SpecRepository,
) -> Result<Option<chrono::DateTime<chrono::Utc>>, AppError> {
    let until = repo
        .get_setting(DETAILED_ERRORS_KEY)
        .await?
        .and_then(|v| chrono::DateTime::parse_from_rfc3339(&v).ok())
        .map(|t| t.with_timezone(&chrono::Utc));
    Ok(until.filter(|until| *until > chrono::Utc::now()))
}

/// Turn detailed sign-in errors on for [`DETAILED_ERRORS_MINUTES`] from
/// `now`, or off at once. Returns until when they are on.
pub async fn set_detailed_sign_in_errors(
    repo: &impl SpecRepository,
    enabled: bool,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<Option<chrono::DateTime<chrono::Utc>>, AppError> {
    let until = enabled.then(|| super::after(now, super::seconds(DETAILED_ERRORS_SECONDS)));
    let stored = until.map(|t| t.to_rfc3339()).unwrap_or_default();
    repo.set_setting(DETAILED_ERRORS_KEY, &stored).await?;
    Ok(until)
}

/// Whether only holders of `manage_auth_config` may sign in: in Off
/// (maintenance) and in Dev.
pub fn admins_only(mode: &AuthMode) -> bool {
    matches!(mode, AuthMode::Disabled | AuthMode::Dev)
}

/// The refusal for everyone else while [`admins_only`] holds.
pub fn admins_only_refusal(mode: &AuthMode) -> AppError {
    AppError::ForbiddenWithReason(if *mode == AuthMode::Disabled {
        "Sanshain is in maintenance; only administrators can sign in".to_string()
    } else {
        "Sanshain is in dev mode; only administrators can sign in".to_string()
    })
}

/// Where passwords and identities are checked: the mode itself, or for Off
/// the source that was active before it. Dev, and an Off nothing preceded,
/// check local passwords only.
pub async fn sign_in_source(repo: &impl SpecRepository) -> Result<AuthMode, AppError> {
    let mode = get_auth_mode(repo).await?;
    let source = if mode == AuthMode::Disabled {
        repo.get_setting(BEFORE_OFF_KEY)
            .await?
            .and_then(|v| v.parse().ok())
            .unwrap_or(AuthMode::Local)
    } else {
        mode
    };
    Ok(match source {
        AuthMode::Ldap | AuthMode::Oidc => source,
        _ => AuthMode::Local,
    })
}

/// Switch the auth mode. Entering Off remembers the mode it left, so the
/// administrators of a directory keep signing in through it during
/// maintenance.
pub async fn switch_auth_mode(repo: &impl SpecRepository, mode: AuthMode) -> Result<(), AppError> {
    let current = get_auth_mode(repo).await?;
    if mode == AuthMode::Dev && !super::auth_service::dev_mode_gate_open() {
        return Err(AppError::BadRequest(
            "dev mode needs the server started with ALLOW_INSECURE_DEV_MODE=true".to_string(),
        ));
    }
    if mode == AuthMode::Disabled && current != AuthMode::Disabled {
        repo.set_setting(BEFORE_OFF_KEY, current.as_str()).await?;
    }
    super::auth_service::set_auth_mode(repo, &mode).await
}

/// Switch a stored Dev mode to Local when the server runs without the
/// `ALLOW_INSECURE_DEV_MODE` gate. Before 2.10 Dev could be picked without the
/// gate and then did nothing, so such an instance has worked as Local; the
/// setting now says so. Answers whether it switched.
pub async fn settle_ungated_dev_mode(repo: &impl SpecRepository) -> Result<bool, AppError> {
    if get_auth_mode(repo).await? != AuthMode::Dev || super::auth_service::dev_mode_gate_open() {
        return Ok(false);
    }
    super::auth_service::set_auth_mode(repo, &AuthMode::Local).await?;
    Ok(true)
}

pub async fn get_registration_enabled(repo: &impl SpecRepository) -> Result<bool, AppError> {
    Ok(repo.get_setting(REGISTRATION_KEY).await?.as_deref() == Some("true"))
}

pub async fn set_registration_enabled(
    repo: &impl SpecRepository,
    enabled: bool,
) -> Result<(), AppError> {
    repo.set_setting(REGISTRATION_KEY, if enabled { "true" } else { "false" })
        .await?;
    Ok(())
}

/// Whether anyone may register now: Local mode with the switch on.
pub async fn registration_open(repo: &impl SpecRepository) -> Result<bool, AppError> {
    Ok(get_auth_mode(repo).await? == AuthMode::Local && get_registration_enabled(repo).await?)
}

/// What the login page offers, readable without signing in.
#[derive(Debug, Clone, serde::Serialize)]
pub struct LoginOptions {
    pub auth_mode: AuthMode,
    /// The register card is shown.
    pub registration: bool,
    /// A registered account can sign in at once.
    pub auto_approve: bool,
    /// The "Sign in with SSO" button is shown.
    pub sso: bool,
    /// Only administrators can sign in (Off, Dev).
    pub admins_only: bool,
}

pub async fn login_options(repo: &impl SpecRepository) -> Result<LoginOptions, AppError> {
    let auth_mode = get_auth_mode(repo).await?;
    Ok(LoginOptions {
        admins_only: admins_only(&auth_mode),
        auth_mode,
        registration: registration_open(repo).await?,
        auto_approve: get_auto_approve_users(repo).await?,
        sso: sign_in_source(repo).await? == AuthMode::Oidc
            && get_oidc_config(repo).await?.is_some(),
    })
}

/// A password check that succeeded.
#[derive(Debug)]
pub enum Verified {
    /// The local password matched this account.
    Local(User),
    /// The directory accepted the password; the account it signs in as, if
    /// one exists yet, and who the directory says the person is.
    Directory(Option<User>, AuthenticatedUser),
}

/// Check `password`: the local one first, then the directory when there is
/// one. A local password that matches never reaches the directory, where a
/// failed bind would count towards the account's lockout. A local account that
/// is refused (wrong password, not yet approved) still gets the directory's
/// answer; when both refuse, "not approved" stands, and otherwise the
/// directory's reason. Every refusal is recorded by
/// [`record_sign_in_refusal`]; what the caller is told depends on
/// [`detailed_sign_in_errors_until`].
#[instrument(skip_all)]
pub async fn verify_password_local_first(
    repo: &impl SpecRepository,
    directory: Option<&impl AuthProvider>,
    username: &str,
    password: &str,
) -> Result<Verified, AppError> {
    match check_password(repo, directory, username, password).await? {
        Ok(verified) => Ok(verified),
        Err(refusal) => {
            record_sign_in_refusal(repo, username, refusal).await?;
            let detailed = detailed_sign_in_errors_until(repo).await?.is_some();
            Err(refusal.error(detailed))
        }
    }
}

async fn check_password(
    repo: &impl SpecRepository,
    directory: Option<&impl AuthProvider>,
    username: &str,
    password: &str,
) -> Result<Result<Verified, SignInRefusal>, AppError> {
    if password.is_empty() {
        return Ok(Err(SignInRefusal::EmptyPassword));
    }
    let existing = repo.find_user(username).await?;
    if existing.as_ref().is_some_and(User::is_service_account) {
        // Not by password, not through the directory: its tokens are all it has.
        return Ok(Err(SignInRefusal::ServiceAccount));
    }
    let local_refusal = match &existing {
        Some(user) if !verify_password_async(password, &user.password_hash).await? => {
            SignInRefusal::WrongPassword
        }
        Some(user) if !user.approved => SignInRefusal::NotApproved,
        Some(user) => return Ok(Ok(Verified::Local(user.clone()))),
        None => SignInRefusal::NoAccount,
    };
    let Some(provider) = directory else {
        return Ok(Err(local_refusal));
    };
    Ok(match provider.authenticate(username, password).await {
        Ok(identity) => Ok(Verified::Directory(existing, identity)),
        Err(_) if local_refusal == SignInRefusal::NotApproved => Err(local_refusal),
        Err(error) => Err(directory_refusal(&error)),
    })
}

/// The reason behind a directory's refusal. A failed service bind and a
/// directory that stalls are both [`AuthProviderError::ConnectionFailed`],
/// so they read as a directory error, not as unreachable.
fn directory_refusal(error: &AuthProviderError) -> SignInRefusal {
    match error {
        AuthProviderError::InvalidCredentials => SignInRefusal::WrongPassword,
        AuthProviderError::Refused(refusal) => *refusal,
        AuthProviderError::Unreachable(_) => SignInRefusal::DirectoryUnreachable,
        AuthProviderError::ConnectionFailed(_) | AuthProviderError::Internal(_) => {
            SignInRefusal::DirectoryError
        }
    }
}

/// Note a refused sign-in in the service log and the audit log: the typed
/// name masked ([`mask_username`]) and the reason, never the password.
#[instrument(skip_all)]
pub async fn record_sign_in_refusal(
    repo: &impl SpecRepository,
    typed: &str,
    refusal: SignInRefusal,
) -> Result<(), AppError> {
    let who = mask_username(typed);
    tracing::warn!(user = %who, reason = refusal.as_str(), "Sign-in refused");
    repo.insert_audit_log(
        &who,
        NewAuditLog {
            action: "SIGN_IN_REFUSED",
            details: refusal.as_str(),
            action_type: Some("REJECT"),
            ..Default::default()
        },
    )
    .await?;
    Ok(())
}

/// Whether `username` may sign in while only administrators may: their
/// stored roles (when an account exists), the roles their directory groups
/// confer, and root by name.
pub async fn may_sign_in_as_admin(
    repo: &impl SpecRepository,
    root_users: &RootUsers,
    username: &str,
    existing: Option<&User>,
    directory_groups: &[String],
) -> Result<bool, AppError> {
    let actor = match existing {
        Some(user) => super::authz::resolve_actor(repo, user, root_users, directory_groups).await?,
        None => Actor {
            user_id: 0,
            username: username.to_string(),
            is_root: root_users.contains(username),
            roles: super::directory_roles::roles_from_directory(repo, directory_groups)
                .await?
                .iter()
                .filter_map(|r| crate::domain::permissions::Role::parse(r))
                .collect(),
            directory_groups: directory_groups.to_vec(),
        },
    };
    Ok(actor.has_permission(Permission::ManageAuthConfig))
}

/// Start the session for a verified sign-in, creating the shadow account of a
/// first directory login. Called only after any admins-only check, so a
/// refused sign-in leaves neither an account nor a session behind.
#[tracing::instrument(skip_all)]
pub async fn start_session(
    repo: &impl SpecRepository,
    root_users: &RootUsers,
    verified: Verified,
) -> Result<Session, AppError> {
    let (user, method, identity) = match verified {
        Verified::Local(user) => (user, SignInMethod::Local, None),
        Verified::Directory(existing, identity) => (
            directory_account(repo, root_users, existing, &identity).await?,
            SignInMethod::Ldap,
            Some(identity),
        ),
    };
    if let Some(identity) = identity {
        super::auth_service::refresh_provider_identity(
            repo,
            user.id,
            identity.display_name.as_deref(),
            identity.email.as_deref(),
        )
        .await?;
    }
    let expires_at = super::after(chrono::Utc::now(), super::days(7)).to_rfc3339();
    let session = repo.create_session(user.id, &expires_at).await?;
    super::auth_service::record_sign_in(repo, &session, method).await?;
    Ok(session)
}

/// The one account of a directory entry. The directory says who the person
/// is: their username (the username attribute) and their immutable ID. Every
/// account that belongs to the entry (found by that ID, by the username, by
/// the name that was typed, or by the entry's e-mail address, the usual
/// alternative sign-in name) is folded into one, which takes the username
/// and the ID. A rename in the directory renames the account. Root names are
/// held by configuration: such an account is neither renamed nor merged.
#[tracing::instrument(skip_all)]
async fn directory_account(
    repo: &impl SpecRepository,
    root_users: &RootUsers,
    typed: Option<User>,
    identity: &AuthenticatedUser,
) -> Result<User, AppError> {
    let canonical = identity.username.as_str();
    let mut candidates: Vec<User> = Vec::new();
    let mut consider = |user: Option<User>| {
        if let Some(user) = user
            && !user.is_service_account()
            && !candidates.iter().any(|c| c.id == user.id)
        {
            candidates.push(user);
        }
    };
    if let Some(id) = identity.directory_id.as_deref() {
        consider(repo.find_user_by_directory_id(id).await?);
    }
    consider(repo.find_user(canonical).await?);
    consider(typed);
    if let Some(email) = identity.email.as_deref() {
        consider(repo.find_user(email.trim()).await?);
    }

    let Some(target) = candidates
        .iter()
        .find(|u| u.username == canonical)
        .or_else(|| candidates.first())
        .cloned()
    else {
        // A first sign-in: privileges come from the directory groups, resolved
        // on every check; the local password is random and unusable.
        let hash = hash_password_async(&generate_random_password()).await?;
        let user = repo.create_user(canonical, &hash, true).await?;
        if let Some(id) = identity.directory_id.as_deref() {
            repo.set_directory_id(user.id, id).await?;
        }
        return Ok(user);
    };

    for other in candidates.iter().filter(|u| u.id != target.id) {
        if root_users.contains(&other.username) || root_users.contains(&target.username) {
            continue;
        }
        repo.merge_user_into(other.id, target.id).await?;
        repo.insert_audit_log(
            &target.username,
            NewAuditLog {
                action: "MERGE_USER",
                details: &format!(
                    "Merged '{}' into '{}': both are the directory entry of '{canonical}'",
                    other.username, target.username
                ),
                action_type: Some("ADMIN"),
                ..Default::default()
            },
        )
        .await?;
    }

    let mut target = target;
    let name_taken = repo
        .find_user(canonical)
        .await?
        .is_some_and(|u| u.id != target.id);
    if target.username != canonical
        && !name_taken
        && !root_users.contains(&target.username)
        && !root_users.contains(canonical)
    {
        repo.rename_user(target.id, canonical).await?;
        repo.insert_audit_log(
            canonical,
            NewAuditLog {
                action: "RENAME_USER",
                details: &format!(
                    "Renamed '{}' to '{canonical}' as the directory names them",
                    target.username
                ),
                action_type: Some("ADMIN"),
                ..Default::default()
            },
        )
        .await?;
        target.username = canonical.to_string();
    }

    if let Some(id) = identity.directory_id.as_deref()
        && repo
            .find_user_by_directory_id(id)
            .await?
            .is_none_or(|holder| holder.id == target.id)
    {
        repo.set_directory_id(target.id, id).await?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests;
