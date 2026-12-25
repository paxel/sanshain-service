use crate::domain::models::*;
use crate::domain::permissions::Role;
use crate::domain::ports::{AuthProvider, NewApiToken, OidcFlow, SpecRepository};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier},
};
use rand::distr::{Alphanumeric, SampleString};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use tracing::instrument;

pub fn hash_password(password: &str) -> Result<String, AppError> {
    let argon2 = Argon2::default();
    let password_hash = argon2
        .hash_password(password.as_bytes())
        .map_err(|e| AppError::Internal(format!("Hashing error: {}", e)))?
        .to_string();
    Ok(password_hash)
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool, AppError> {
    let argon2 = Argon2::default();
    let parsed_hash = argon2::PasswordHash::new(hash)
        .map_err(|e| AppError::Internal(format!("Invalid hash format: {}", e)))?;
    Ok(argon2
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok())
}

/// [`hash_password`], off the async worker thread.
pub async fn hash_password_async(password: &str) -> Result<String, AppError> {
    let password = password.to_string();
    super::run_cpu_bound(move || hash_password(&password)).await
}

/// [`verify_password`], off the async worker thread.
pub async fn verify_password_async(password: &str, hash: &str) -> Result<bool, AppError> {
    let password = password.to_string();
    let hash = hash.to_string();
    super::run_cpu_bound(move || verify_password(&password, &hash)).await
}

pub fn generate_random_password() -> String {
    Alphanumeric.sample_string(&mut rand::rng(), 16)
}

/// Claim every configured root username that has no user row yet.
///
/// Root authority is a pure username match, so an unclaimed root name is a
/// standing invitation: whoever registers it (or gets a directory shadow
/// account under it) silently becomes superuser. Claiming it with a locked
/// account (random password, no stored roles — root needs none) closes that
/// on every instance, including 1.x upgrades whose databases predate the
/// bootstrap admin.
pub async fn claim_root_usernames(
    repo: &impl SpecRepository,
    root_users: &crate::domain::permissions::RootUsers,
) -> Result<(), AppError> {
    for username in root_users.usernames() {
        if repo.find_user(username).await?.is_none() {
            let hash = hash_password(&generate_random_password())?;
            repo.create_user(username, &hash, true).await?;
            tracing::info!(
                "Claimed root username '{}' with a placeholder account: it has no usable local password; the first LDAP or OIDC login under this name signs in as it and it becomes that directory user's shadow account",
                username
            );
        }
    }
    Ok(())
}

/// The auth mode a fresh instance starts in: `INITIAL_AUTH_MODE` as
/// configured, Off when unset or empty. Dev needs the
/// `ALLOW_INSECURE_DEV_MODE` gate open, as it does when switched later.
pub fn initial_auth_mode(
    configured: Option<&str>,
    dev_gate_open: bool,
) -> Result<AuthMode, String> {
    let Some(value) = configured.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(AuthMode::Disabled);
    };
    let mode: AuthMode = value.parse().map_err(|_| {
        format!("INITIAL_AUTH_MODE '{value}' is not one of off, dev, local, ldap, oidc")
    })?;
    if mode == AuthMode::Dev && !dev_gate_open {
        return Err("INITIAL_AUTH_MODE=dev needs ALLOW_INSECURE_DEV_MODE=true".to_string());
    }
    Ok(mode)
}

/// The initial admin's password and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitialAdminPassword {
    /// `INITIAL_ADMIN_PASSWORD`: the operator knows it, so it is never shown.
    Configured(String),
    /// Random: handed over through the password file, never through the log.
    Generated(String),
}

impl InitialAdminPassword {
    pub fn secret(&self) -> &str {
        match self {
            Self::Configured(password) | Self::Generated(password) => password,
        }
    }
}

/// The initial admin's password: `INITIAL_ADMIN_PASSWORD` as configured, or a
/// random one.
///
/// Set but empty counts as unset. The Helm chart and the Kustomize Secret used
/// to render the key with an empty value when nothing was configured, and ""
/// reached the service as the password of the bootstrap administrator.
pub fn initial_admin_password(configured: Option<String>) -> InitialAdminPassword {
    match configured.filter(|p| !p.trim().is_empty()) {
        Some(password) => InitialAdminPassword::Configured(password),
        None => InitialAdminPassword::Generated(generate_random_password()),
    }
}

/// What the first start prints about the bootstrap administrator. It names the
/// account and where the password is, never the password itself: logs are
/// collected and kept far longer than the password is valid.
pub fn initial_setup_message(
    username: &str,
    password: &InitialAdminPassword,
    password_file: &std::path::Path,
    admin_url: &str,
) -> String {
    let source = match password {
        InitialAdminPassword::Configured(_) => "the password is INITIAL_ADMIN_PASSWORD".to_string(),
        InitialAdminPassword::Generated(_) => format!(
            "the generated password is in {} (deleted after the first password change)",
            password_file.display()
        ),
    };
    format!(
        "[INITIAL SETUP] Admin user created. Username: {username}; {source}\n\
         [INITIAL SETUP] Change this password immediately at {admin_url}"
    )
}

/// Write a generated password to `path`, readable by the service user only.
fn write_initial_password_file(path: &std::path::Path, password: &str) -> Result<(), AppError> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let failed = |e: std::io::Error| {
        AppError::Internal(format!(
            "cannot write the generated admin password to {}: {e}; set INITIAL_ADMIN_PASSWORD instead",
            path.display()
        ))
    };
    let mut file = options.open(path).map_err(failed)?;
    // A file left from an earlier start keeps its mode on open; tighten it.
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))
        .map_err(failed)?;
    file.write_all(password.as_bytes()).map_err(failed)?;
    file.write_all(b"\n").map_err(failed)
}

/// Delete the password file once the password it holds has been changed. Any
/// other file, or none, is left alone; a failed delete only warns, because the
/// new password is already stored.
fn forget_initial_password(path: &std::path::Path, old_password: &str) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    if content.trim_end_matches('\n') != old_password {
        return;
    }
    if let Err(e) = std::fs::remove_file(path) {
        tracing::warn!("cannot delete {}: {e}", path.display());
    }
}

/// Where the first-login message sends the operator: the admin page under
/// `PUBLIC_BASE_URL` when it is set, under the bind address otherwise.
pub fn initial_admin_url(public_base_url: Option<&str>, bind_address: &str) -> String {
    match public_base_url {
        Some(base) => format!("{}/admin.html", base.trim_end_matches('/')),
        None => format!("http://{bind_address}/admin.html"),
    }
}

/// Create the bootstrap administrator when no user exists. `admin_url` is
/// where the printed message sends the operator, see [`initial_admin_url`].
/// A generated password is written to `password_file` (next to the SQLite
/// database, see `infrastructure::sqlite_snapshot::initial_admin_password_file`)
/// before the account exists, so a file that
/// cannot be written stops the start without leaving an account nobody can
/// enter.
pub async fn ensure_initial_admin(
    repo: &impl SpecRepository,
    admin_url: &str,
    password_file: &std::path::Path,
) -> Result<(), AppError> {
    let count = repo.user_count().await?;
    if count == 0 {
        let username =
            std::env::var("INITIAL_ADMIN_USERNAME").unwrap_or_else(|_| "root".to_string());
        let password = initial_admin_password(std::env::var("INITIAL_ADMIN_PASSWORD").ok());
        if let InitialAdminPassword::Generated(generated) = &password {
            write_initial_password_file(password_file, generated)?;
        }
        let hash = hash_password(password.secret())?;
        let admin = repo.create_user(&username, &hash, true).await?;
        // The flag is gone, so the bootstrap account's authority comes from an
        // explicit grant. `SANSHAIN_ROOT_USERS` covers it as well by default,
        // but the grant is what makes it visible in the UI as an ordinary role.
        repo.grant_user_role(admin.id, Role::Admin.as_str()).await?;
        // A fresh instance starts in Off, where only the admin signs in and
        // picks the mode, unless `INITIAL_AUTH_MODE` names one for automated
        // installs. The migrations' default of `local` predates Off.
        let mode = match initial_auth_mode(
            std::env::var("INITIAL_AUTH_MODE").ok().as_deref(),
            dev_mode_gate_open(),
        ) {
            Ok(mode) => mode,
            Err(reason) => {
                eprintln!("[INITIAL SETUP] {reason}; starting in Off");
                AuthMode::Disabled
            }
        };
        set_auth_mode(repo, &mode).await?;
        eprintln!(
            "{}",
            initial_setup_message(&username, &password, password_file, admin_url)
        );
    }
    Ok(())
}

#[instrument(skip_all)]
pub async fn login(
    repo: &impl SpecRepository,
    username: &str,
    password: &str,
) -> Result<(Session, User), AppError> {
    // An empty password is never a credential: refused before any lookup, so
    // an account that was created with an empty hash cannot be entered.
    if password.is_empty() {
        return Err(AppError::Unauthorized);
    }
    let user = repo
        .find_user(username)
        .await?
        .filter(|user| !user.is_service_account())
        .ok_or(AppError::Unauthorized)?;

    if !user.approved {
        return Err(AppError::Forbidden);
    }

    if !verify_password_async(password, &user.password_hash).await? {
        return Err(AppError::Unauthorized);
    }

    let expires_at = super::after(chrono::Utc::now(), super::days(7)).to_rfc3339();
    let session = repo.create_session(user.id, &expires_at).await?;
    record_sign_in(repo, &session, SignInMethod::Local).await?;
    Ok((session, user))
}

/// Change the user's own password. `initial_password_file` (where
/// [`ensure_initial_admin`] wrote a generated password) is deleted when it
/// holds the old password:
/// the generated password it handed over is no longer valid.
pub async fn change_password(
    repo: &impl SpecRepository,
    user: &User,
    current_token: Option<&str>,
    old_password: &str,
    new_password: &str,
    initial_password_file: &std::path::Path,
) -> Result<Option<Session>, AppError> {
    if !verify_password_async(old_password, &user.password_hash).await? {
        return Err(AppError::Unauthorized);
    }
    let new_hash = hash_password_async(new_password).await?;
    repo.update_password(user.id, &new_hash).await?;
    forget_initial_password(initial_password_file, old_password);

    if let Some(token) = current_token {
        repo.delete_session(token).await?;
        let expires_at = super::after(chrono::Utc::now(), super::days(7)).to_rfc3339();
        let session = repo.create_session(user.id, &expires_at).await?;
        // The old password was just checked here, so this is a local sign-in.
        record_sign_in(repo, &session, SignInMethod::Local).await?;
        return Ok(Some(session));
    }

    Ok(None)
}

/// The production safety gate for dev mode. Dev mode only takes effect when the
/// `ALLOW_INSECURE_DEV_MODE` environment variable is set to `true`; without it
/// Dev cannot be picked as the auth mode, so authentication cannot be switched
/// off by accident.
pub fn dev_mode_gate_open() -> bool {
    std::env::var("ALLOW_INSECURE_DEV_MODE").unwrap_or_default() == "true"
}

/// Whether dev mode is *effective*: the auth mode is Dev **and** the
/// [`dev_mode_gate_open`] safety gate is open. Fails closed: a stored Dev
/// without the gate resolves to `false`, so protected endpoints keep enforcing
/// authentication.
pub async fn get_dev_mode(repo: &impl SpecRepository) -> Result<bool, AppError> {
    Ok(get_auth_mode(repo).await? == AuthMode::Dev && dev_mode_gate_open())
}

const DEV_USER: &str = "dev_user";

/// The account dev mode's tokenless API calls act as. A service account: it
/// has no password and never signs in, so an instance that was once in dev
/// mode keeps no admin login behind.
pub async fn ensure_dev_user(repo: &impl SpecRepository) -> Result<User, AppError> {
    lock_dev_user(repo).await?;
    if let Some(user) = repo.find_user(DEV_USER).await? {
        return Ok(user);
    }
    let user = repo
        .create_user(DEV_USER, SERVICE_ACCOUNT_PASSWORD_HASH, true)
        .await?;
    repo.grant_user_role(user.id, Role::Admin.as_str()).await?;
    Ok(user)
}

/// Lock the password of a `dev_user` created before 2.10, which carried a
/// password written in the source and so signed in as an admin on any
/// instance that had ever been in dev mode. Answers whether one was locked.
pub async fn lock_dev_user(repo: &impl SpecRepository) -> Result<bool, AppError> {
    match repo.find_user(DEV_USER).await? {
        Some(user) if !user.is_service_account() => {
            repo.update_password(user.id, SERVICE_ACCOUNT_PASSWORD_HASH)
                .await?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

#[instrument(skip_all)]
pub async fn validate_session(
    repo: &impl SpecRepository,
    token: &str,
) -> Result<Option<(User, Session)>, AppError> {
    Ok(repo.validate_session(token).await?)
}

pub async fn logout(repo: &impl SpecRepository, token: &str) -> Result<(), AppError> {
    repo.delete_session(token).await?;
    Ok(())
}

#[instrument(skip_all)]
pub async fn register_user(
    repo: &impl SpecRepository,
    root_users: &crate::domain::permissions::RootUsers,
    username: &str,
    password: &str,
) -> Result<bool, AppError> {
    if !super::sign_in_service::registration_open(repo).await? {
        return Err(AppError::ForbiddenWithReason(
            "registration is closed on this instance".to_string(),
        ));
    }
    // Root usernames hold every permission by pure name match, so an
    // unclaimed one must never be claimable through open registration.
    if root_users.contains(username) {
        return Err(AppError::Conflict("This username is reserved".to_string()));
    }
    if repo.find_user(username).await?.is_some() {
        return Err(AppError::Conflict("User already exists".to_string()));
    }
    let hash = hash_password_async(password).await?;
    let auto_approve = repo
        .get_setting("auto_approve_users")
        .await?
        .unwrap_or("false".to_string())
        == "true";
    repo.create_user(username, &hash, auto_approve).await?;
    Ok(auto_approve)
}

pub async fn list_users(repo: &impl SpecRepository) -> Result<Vec<User>, AppError> {
    Ok(repo.list_users().await?)
}

pub async fn approve_user(repo: &impl SpecRepository, user_id: i64) -> Result<bool, AppError> {
    Ok(repo.approve_user(user_id).await?)
}

pub async fn admin_delete_user(
    repo: &impl SpecRepository,
    root_users: &crate::domain::permissions::RootUsers,
    actor: Option<&crate::domain::permissions::Actor>,
    user_id: i64,
) -> Result<bool, AppError> {
    crate::application::authz::require_admin_to_delete_user(repo, root_users, actor, user_id)
        .await?;
    Ok(repo.delete_user(user_id).await?)
}

pub async fn get_auto_approve_users(repo: &impl SpecRepository) -> Result<bool, AppError> {
    let val = repo
        .get_setting("auto_approve_users")
        .await?
        .unwrap_or("false".to_string());
    Ok(val == "true")
}

pub async fn set_auto_approve_users(
    repo: &impl SpecRepository,
    enabled: bool,
) -> Result<(), AppError> {
    repo.set_setting("auto_approve_users", if enabled { "true" } else { "false" })
        .await?;
    Ok(())
}

pub async fn get_auth_mode(repo: &impl SpecRepository) -> Result<AuthMode, AppError> {
    let val = repo
        .get_setting("auth_mode")
        .await?
        .unwrap_or("disabled".to_string());
    // One parser (AuthMode::from_str) owns the string mapping and aliases; an
    // unrecognized stored value fails closed to Disabled.
    Ok(val.parse().unwrap_or(AuthMode::Disabled))
}

pub async fn set_auth_mode(repo: &impl SpecRepository, mode: &AuthMode) -> Result<(), AppError> {
    let val = mode.as_str();
    repo.set_setting("auth_mode", val).await?;
    Ok(())
}

/// The LDAP configuration to sign in with. `None` while its bind password is
/// sealed with a key that is missing or wrong (san-1078): directory sign-in
/// stops instead of binding without the password.
pub async fn get_ldap_config(repo: &impl SpecRepository) -> Result<Option<LdapConfig>, AppError> {
    Ok(get_ldap_config_as_stored(repo).await?.filter(|c| {
        !c.bind_password
            .as_deref()
            .is_some_and(super::secret_service::is_sealed)
    }))
}

/// The LDAP configuration as it is stored, its bind password opened when a
/// key opens it and kept sealed otherwise: for the admin page, and for a save
/// that keeps the stored password.
pub async fn get_ldap_config_as_stored(
    repo: &impl SpecRepository,
) -> Result<Option<LdapConfig>, AppError> {
    let json = repo.get_setting("ldap_config").await?;
    if let Some(s) = json {
        let config: Option<LdapConfig> = serde_json::from_str(&s)
            .map_err(|e| AppError::Internal(format!("LDAP config parse error: {}", e)))?;
        // san-1078: the bind password may be sealed; unreadable reads as unset.
        Ok(config.map(super::secret_service::open_ldap))
    } else {
        Ok(None)
    }
}

/// The submitted LDAP configuration with a masked bind password resolved, for
/// the connection test and for saving.
///
/// A masked bind password stands for the stored one, but only while every
/// other setting is the stored one too: the test then checks that the saved
/// connection still works, and a save keeps it. With anything changed the
/// password has to be typed again, so nobody can point the configuration at
/// another server and hand it the stored password.
pub async fn ldap_config_with_stored_password(
    repo: &impl SpecRepository,
    submitted: LdapConfig,
) -> Result<LdapConfig, AppError> {
    super::secret_service::refuse_submitted_sealed(submitted.bind_password.as_deref())?;
    if submitted.bind_password.as_deref() != Some(LdapConfig::MASKED_PASSWORD) {
        return Ok(submitted);
    }
    match get_ldap_config_as_stored(repo).await? {
        Some(stored) if submitted.same_except_bind_password(&stored) => Ok(stored),
        Some(_) => Err(AppError::BadRequest(
            "The settings differ from the saved ones: enter the bind password again.".to_string(),
        )),
        None => Err(AppError::BadRequest(
            "No bind password is saved yet: enter it.".to_string(),
        )),
    }
}

/// The OIDC configuration to sign in with; `None` while its client secret is
/// sealed with a key that is missing or wrong (san-1078).
pub async fn get_oidc_config(repo: &impl SpecRepository) -> Result<Option<OidcConfig>, AppError> {
    Ok(get_oidc_config_as_stored(repo).await?.filter(|c| {
        !c.client_secret
            .as_deref()
            .is_some_and(super::secret_service::is_sealed)
    }))
}

/// The OIDC configuration as it is stored, its client secret kept sealed when
/// no key opens it.
pub async fn get_oidc_config_as_stored(
    repo: &impl SpecRepository,
) -> Result<Option<OidcConfig>, AppError> {
    let json = repo.get_setting("oidc_config").await?;
    if let Some(s) = json {
        let config: Option<OidcConfig> = serde_json::from_str(&s)
            .map_err(|e| AppError::Internal(format!("OIDC config parse error: {}", e)))?;
        Ok(config.map(super::secret_service::open_oidc))
    } else {
        Ok(None)
    }
}

pub async fn set_oidc_config(
    repo: &impl SpecRepository,
    config: &OidcConfig,
) -> Result<(), AppError> {
    config.validate().map_err(AppError::BadRequest)?;
    let _writes = super::secret_service::lock_secret_writes().await;
    let json = serde_json::to_string(&super::secret_service::seal_oidc(config)?)
        .map_err(|e| AppError::Internal(format!("OIDC config serialize error: {}", e)))?;
    repo.set_setting("oidc_config", &json).await?;
    if config
        .client_secret
        .as_deref()
        .is_some_and(|v| !v.is_empty() && !super::secret_service::is_sealed(v))
    {
        super::secret_service::secret_entered(repo).await?;
    }
    Ok(())
}

pub async fn set_ldap_config(
    repo: &impl SpecRepository,
    config: &LdapConfig,
) -> Result<(), AppError> {
    let _writes = super::secret_service::lock_secret_writes().await;
    let json = serde_json::to_string(&super::secret_service::seal_ldap(config)?)
        .map_err(|e| AppError::Internal(format!("LDAP config serialize error: {}", e)))?;
    repo.set_setting("ldap_config", &json).await?;
    if config
        .bind_password
        .as_deref()
        .is_some_and(|v| !v.is_empty() && !super::secret_service::is_sealed(v))
    {
        super::secret_service::secret_entered(repo).await?;
    }
    // The admin-group setting is no longer consulted directly — a directory
    // group grants roles through the group mapping. Carrying it over keeps an
    // operator who configures it here from finding their directory
    // administrators locked out.
    crate::application::directory_roles::migrate_admin_group(repo, &config.admin_group).await?;
    Ok(())
}

/// Bring a stored configuration's admin group into the group mapping.
///
/// Runs at startup so an instance upgrading from a release where `admin_group`
/// was consulted directly keeps its directory-backed administrators, without
/// anyone having to re-save the configuration first.
pub async fn migrate_stored_admin_group(repo: &impl SpecRepository) -> Result<(), AppError> {
    if let Some(config) = get_ldap_config_as_stored(repo).await? {
        crate::application::directory_roles::migrate_admin_group(repo, &config.admin_group).await?;
    }
    Ok(())
}

pub async fn login_with_provider(
    repo: &impl SpecRepository,
    provider: &impl AuthProvider,
    username: &str,
    password: &str,
) -> Result<Session, AppError> {
    // Same rule as the local login: an empty password is refused outright, not
    // handed to the directory (an empty simple bind is anonymous on many).
    if password.is_empty() {
        return Err(AppError::Unauthorized);
    }
    // The provider's answer establishes identity; the username is all that is
    // needed from it, since privileges are resolved separately.
    let _authenticated = provider
        .authenticate(username, password)
        .await
        .map_err(|_| AppError::Unauthorized)?;

    // Ensure user exists in local DB for session management
    let local_user = match repo.find_user(username).await? {
        Some(u) => u,
        None => {
            // Create a stub user with a random password that can't be used for local login easily
            let hash = hash_password(&generate_random_password())?;
            // A directory user's privileges come from their directory groups,
            // resolved on every check. Nothing about them is captured here.
            repo.create_user(username, &hash, true).await?
        }
    };

    let expires_at = super::after(chrono::Utc::now(), super::days(7)).to_rfc3339();
    let session = repo.create_session(local_user.id, &expires_at).await?;
    record_sign_in(repo, &session, SignInMethod::Ldap).await?;
    Ok(session)
}

/// What an OIDC login round-trip stashes in the flow cookie between the
/// redirect out and the callback: the CSRF state the provider must echo, the
/// nonce baked into the ID token, and the PKCE verifier for the code exchange.
pub struct OidcFlowState {
    pub state: String,
    pub nonce: String,
    pub pkce_verifier: String,
}

impl OidcFlowState {
    /// Cookie-value encoding. `|` never occurs in the base64url alphabets the
    /// three parts are drawn from.
    pub fn encode(&self) -> String {
        format!("{}|{}|{}", self.state, self.nonce, self.pkce_verifier)
    }

    /// Inverse of [`encode`](Self::encode). `None` for anything but three
    /// non-empty parts — a malformed cookie is not a login in progress.
    pub fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.splitn(3, '|');
        let state = parts.next()?.to_string();
        let nonce = parts.next()?.to_string();
        let pkce_verifier = parts.next()?.to_string();
        (!state.is_empty() && !nonce.is_empty() && !pkce_verifier.is_empty()).then_some(Self {
            state,
            nonce,
            pkce_verifier,
        })
    }
}

/// Begin OIDC login: hand back the provider authorization URL to redirect the
/// browser to, and the flow state the callback will verify against.
pub async fn oidc_begin(
    repo: &impl SpecRepository,
    provider: &impl OidcFlow,
) -> Result<(String, OidcFlowState), AppError> {
    oidc_must_be_the_source(repo).await?;
    let config = get_oidc_config(repo)
        .await?
        .ok_or_else(|| AppError::BadRequest("OIDC is not configured".to_string()))?;
    let authorize = provider.authorize_url(&config).await?;
    Ok((
        authorize.url,
        OidcFlowState {
            state: authorize.state,
            nonce: authorize.nonce,
            pkce_verifier: authorize.pkce_verifier,
        },
    ))
}

/// Complete OIDC login: check the provider-echoed state against the flow
/// cookie (CSRF), exchange the code, verify the ID token, and mint a session
/// for the resolved identity.
pub async fn oidc_complete(
    repo: &impl SpecRepository,
    root_users: &crate::domain::permissions::RootUsers,
    provider: &impl OidcFlow,
    code: String,
    callback_state: &str,
    flow: OidcFlowState,
) -> Result<Session, AppError> {
    // CSRF: the provider echoes our state; it must match the cookie.
    if callback_state != flow.state {
        return Err(AppError::Unauthorized);
    }
    oidc_must_be_the_source(repo).await?;
    let config = get_oidc_config(repo)
        .await?
        .ok_or_else(|| AppError::BadRequest("OIDC is not configured".to_string()))?;
    let claims = provider
        .exchange_and_verify(&config, code, flow.pkce_verifier, flow.nonce)
        .await?;
    let mode = get_auth_mode(repo).await?;
    if super::sign_in_service::admins_only(&mode) {
        let existing = repo.find_user(&claims.username).await?;
        let in_admin_group = !config.admin_group.is_empty()
            && claims.groups.iter().any(|g| g == &config.admin_group);
        let may = in_admin_group
            || super::sign_in_service::may_sign_in_as_admin(
                repo,
                root_users,
                &claims.username,
                existing.as_ref(),
                &[],
            )
            .await?;
        if !may {
            return Err(super::sign_in_service::admins_only_refusal(&mode));
        }
    }
    login_oidc(
        repo,
        &claims.username,
        claims.name.as_deref(),
        claims.email.as_deref(),
        &claims.groups,
        &config.admin_group,
    )
    .await
}

/// SSO signs in only while OIDC is the source: the mode, or the one Off
/// remembers.
async fn oidc_must_be_the_source(repo: &impl SpecRepository) -> Result<(), AppError> {
    if super::sign_in_service::sign_in_source(repo).await? != AuthMode::Oidc {
        return Err(AppError::ForbiddenWithReason(
            "single sign-on is not the sign-in source of this instance".to_string(),
        ));
    }
    Ok(())
}

/// Mint the session for a verified OIDC identity: the caller has already
/// verified the ID token, so the username and groups are trusted here. Find or
/// create the local shadow user (with an unusable random password — OIDC users
/// log in via the provider, not locally) and mint a session. Mirrors
/// [`login_with_provider`] minus the credential check the provider already did.
///
/// Group → admin: unlike LDAP (which re-queries the directory on every check),
/// an OIDC token is a login-time snapshot, so a user in the configured
/// `admin_group` is granted the Admin role here. Grant-only — demotion is a
/// manual revoke, not an automatic one, so a token that omits the group cannot
/// silently strip a deliberately-granted admin.
pub async fn login_oidc(
    repo: &impl SpecRepository,
    username: &str,
    name: Option<&str>,
    email: Option<&str>,
    groups: &[String],
    admin_group: &str,
) -> Result<Session, AppError> {
    let local_user = match repo.find_user(username).await? {
        // A service account never signs in, not even under a provider's name.
        Some(u) if u.is_service_account() => return Err(AppError::Unauthorized),
        Some(u) => u,
        None => {
            let hash = hash_password_async(&generate_random_password()).await?;
            repo.create_user(username, &hash, true).await?
        }
    };
    if !admin_group.is_empty() && groups.iter().any(|g| g == admin_group) {
        repo.grant_user_role(local_user.id, Role::Admin.as_str())
            .await?;
    }
    refresh_provider_identity(repo, local_user.id, name, email).await?;
    let expires_at = super::after(chrono::Utc::now(), super::days(7)).to_rfc3339();
    let session = repo.create_session(local_user.id, &expires_at).await?;
    record_sign_in(repo, &session, SignInMethod::Oidc).await?;
    Ok(session)
}

/// Note a sign-in: on the session, so the pages know what it may change, and
/// on the person, so the user list shows where they come from.
#[tracing::instrument(skip(repo, session))]
pub(crate) async fn record_sign_in(
    repo: &impl SpecRepository,
    session: &Session,
    method: SignInMethod,
) -> Result<(), AppError> {
    repo.set_session_sign_in(&session.token, method).await?;
    repo.record_user_sign_in(session.user_id, method).await?;
    Ok(())
}

/// The kind of each account for the user list.
#[instrument(skip_all)]
pub async fn account_kinds(
    repo: &impl SpecRepository,
    users: &[User],
) -> Result<std::collections::HashMap<i64, AccountKind>, AppError> {
    let last: std::collections::HashMap<i64, SignInMethod> = repo
        .list_user_profiles()
        .await?
        .into_iter()
        .filter_map(|p| p.last_sign_in.map(|m| (p.user_id, m)))
        .collect();
    Ok(users
        .iter()
        .map(|user| {
            let kind = if user.is_service_account() {
                AccountKind::Service
            } else {
                last.get(&user.id)
                    .map_or(AccountKind::Unknown, |&m| AccountKind::from(m))
            };
            (user.id, kind)
        })
        .collect())
}

/// Take over what the directory or the OIDC provider says about a person at
/// sign-in: their name to show, and the Gravatar key of their e-mail address.
/// The provider is the only source for both, so what it no longer says is
/// cleared.
#[tracing::instrument(skip(repo, display_name, email))]
pub(crate) async fn refresh_provider_identity(
    repo: &impl SpecRepository,
    user_id: i64,
    display_name: Option<&str>,
    email: Option<&str>,
) -> Result<(), AppError> {
    let display_name = display_name.map(str::trim).filter(|n| !n.is_empty());
    repo.set_display_name(user_id, display_name).await?;
    let email = email.map(str::trim).filter(|e| !e.is_empty());
    repo.set_avatar_hash(user_id, email.map(gravatar_key).as_deref())
        .await?;
    Ok(())
}

/// The key Gravatar files a picture under: the SHA-256 of the trimmed,
/// lowercased address, in hex. Only this leaves the server, never the address.
pub fn gravatar_key(email: &str) -> String {
    hex::encode(Sha256::digest(email.trim().to_lowercase().as_bytes()))
}

/// Whether the pages load pictures from gravatar.com. Off unless an
/// administrator switches it on: every picture is a request leaving the
/// company.
pub async fn get_gravatar_enabled(repo: &impl SpecRepository) -> Result<bool, AppError> {
    Ok(repo.get_setting("gravatar_enabled").await?.as_deref() == Some("true"))
}

pub async fn set_gravatar_enabled(
    repo: &impl SpecRepository,
    enabled: bool,
) -> Result<(), AppError> {
    repo.set_setting("gravatar_enabled", if enabled { "true" } else { "false" })
        .await?;
    Ok(())
}

/// Every Gravatar key to show, by user id; empty while Gravatar is off.
pub async fn gravatar_keys(
    repo: &impl SpecRepository,
) -> Result<std::collections::HashMap<i64, String>, AppError> {
    if !get_gravatar_enabled(repo).await? {
        return Ok(std::collections::HashMap::new());
    }
    Ok(repo
        .list_user_profiles()
        .await?
        .into_iter()
        .filter_map(|p| p.gravatar_key().map(|key| (p.user_id, key.to_string())))
        .collect())
}

/// The longest display name accepted.
pub const MAX_DISPLAY_NAME_CHARS: usize = 100;

/// The profile of `user_id`; an empty one when nothing is stored yet.
pub async fn user_profile(
    repo: &impl SpecRepository,
    user_id: i64,
) -> Result<UserProfile, AppError> {
    Ok(repo
        .get_user_profile(user_id)
        .await?
        .unwrap_or(UserProfile {
            user_id,
            ..UserProfile::default()
        }))
}

/// Every stored display name, by user id.
pub async fn display_names(
    repo: &impl SpecRepository,
) -> Result<std::collections::HashMap<i64, String>, AppError> {
    Ok(repo
        .list_user_profiles()
        .await?
        .into_iter()
        .filter_map(|p| p.display_name.map(|name| (p.user_id, name)))
        .collect())
}

/// An audit entry with the display name of whoever made it.
#[derive(Debug, Clone, Serialize)]
pub struct AuditLogView {
    #[serde(flatten)]
    pub entry: AuditLogEntry,
    /// `None` when the person has none, or the account is gone.
    pub display_name: Option<String>,
}

/// Every display name, keyed by username: what an audit entry names.
#[tracing::instrument(skip_all)]
pub async fn display_names_by_username(
    repo: &impl SpecRepository,
) -> Result<std::collections::HashMap<String, String>, AppError> {
    let names = display_names(repo).await?;
    Ok(repo
        .list_users()
        .await?
        .into_iter()
        .filter_map(|u| names.get(&u.id).map(|name| (u.username, name.clone())))
        .collect())
}

/// Attach the current display name of each entry's user.
#[tracing::instrument(skip_all)]
pub async fn with_display_names(
    repo: &impl SpecRepository,
    entries: Vec<AuditLogEntry>,
) -> Result<Vec<AuditLogView>, AppError> {
    let by_username = display_names_by_username(repo).await?;
    Ok(entries
        .into_iter()
        .map(|entry| AuditLogView {
            display_name: by_username.get(&entry.username).cloned(),
            entry,
        })
        .collect())
}

/// A display name as entered: trimmed, blank clears it, too long is refused.
fn clean_display_name(name: &str) -> Result<Option<String>, AppError> {
    let name = name.trim();
    if name.chars().count() > MAX_DISPLAY_NAME_CHARS {
        return Err(AppError::BadRequest(format!(
            "a display name has at most {MAX_DISPLAY_NAME_CHARS} characters"
        )));
    }
    Ok((!name.is_empty()).then(|| name.to_string()))
}

/// A person sets their own display name. Refused for someone whose name comes
/// from the directory or the OIDC provider: it would be overwritten at their
/// next sign-in.
#[tracing::instrument(skip_all, fields(user_id = user.id))]
pub async fn set_own_display_name(
    repo: &impl SpecRepository,
    user: &User,
    name: &str,
) -> Result<Option<String>, AppError> {
    if user_profile(repo, user.id)
        .await?
        .display_name_from_provider()
    {
        return Err(AppError::BadRequest(
            "your name comes from the directory or the identity provider".to_string(),
        ));
    }
    let name = clean_display_name(name)?;
    repo.set_display_name(user.id, name.as_deref()).await?;
    Ok(name)
}

/// An administrator sets the display name of a service account. Answers the
/// account's username, for the audit entry, and the name as stored.
#[tracing::instrument(skip(repo, name))]
pub async fn set_service_account_display_name(
    repo: &impl SpecRepository,
    user_id: i64,
    name: &str,
) -> Result<(String, Option<String>), AppError> {
    let account = repo
        .list_users()
        .await?
        .into_iter()
        .find(|u| u.id == user_id)
        .ok_or_else(|| AppError::NotFound("no such user".to_string()))?;
    if !account.is_service_account() {
        return Err(AppError::BadRequest(
            "only a service account's display name is set by an administrator".to_string(),
        ));
    }
    let name = clean_display_name(name)?;
    repo.set_display_name(user_id, name.as_deref()).await?;
    Ok((account.username, name))
}

/// What the pages show about the signed-in person beyond their permissions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountView {
    /// How this session signed in, so the pages offer a password change only
    /// where the password was Sanshain's own. `None` for an older session.
    pub sign_in: Option<SignInMethod>,
    pub display_name: Option<String>,
    /// `false` when the name comes from the directory or the OIDC provider.
    pub display_name_editable: bool,
    /// Only while Gravatar pictures are switched on.
    pub gravatar_hash: Option<String>,
    /// Whether they chose their own picture address.
    pub own_gravatar: bool,
    /// Whether Gravatar pictures are switched on, so the account page offers
    /// the picture address.
    pub gravatar_enabled: bool,
}

/// The person's account view, for the session behind `session_token`.
#[instrument(skip(repo, session_token))]
pub async fn account_view(
    repo: &impl SpecRepository,
    user_id: i64,
    session_token: Option<&str>,
) -> Result<AccountView, AppError> {
    let profile = user_profile(repo, user_id).await?;
    let sign_in = match session_token {
        Some(token) => repo.session_sign_in(token).await?,
        None => None,
    };
    let gravatar_enabled = get_gravatar_enabled(repo).await?;
    let gravatar_hash = if gravatar_enabled {
        profile.gravatar_key().map(str::to_string)
    } else {
        None
    };
    Ok(AccountView {
        sign_in,
        gravatar_enabled,
        display_name_editable: !profile.display_name_from_provider(),
        own_gravatar: profile.own_avatar_hash.is_some(),
        display_name: profile.display_name,
        gravatar_hash,
    })
}

/// A person chooses the address their Gravatar picture is found by; blank
/// goes back to the provider's address. Only its key is stored, never the
/// address. Refused while Gravatar pictures are off.
#[instrument(skip_all, fields(user_id = user.id))]
pub async fn set_own_gravatar_email(
    repo: &impl SpecRepository,
    user: &User,
    email: &str,
) -> Result<bool, AppError> {
    if !get_gravatar_enabled(repo).await? {
        return Err(AppError::BadRequest(
            "Gravatar pictures are switched off".to_string(),
        ));
    }
    let email = email.trim();
    if email.is_empty() {
        repo.set_own_avatar_hash(user.id, None).await?;
        return Ok(false);
    }
    if !email.contains('@') || email.chars().any(char::is_whitespace) {
        return Err(AppError::BadRequest(
            "that is not an e-mail address".to_string(),
        ));
    }
    repo.set_own_avatar_hash(user.id, Some(&gravatar_key(email)))
        .await?;
    Ok(true)
}

#[instrument(skip_all)]
pub async fn create_api_token(
    repo: &impl SpecRepository,
    user_id: i64,
    name: &str,
    expires_in_days: u64,
    scope: ApiTokenScope,
) -> Result<(String, String), AppError> {
    create_api_token_issued(repo, user_id, name, expires_in_days, scope, None).await
}

/// [`create_api_token`], recording the administrator who issued it for a
/// service account.
pub(crate) async fn create_api_token_issued(
    repo: &impl SpecRepository,
    user_id: i64,
    name: &str,
    expires_in_days: u64,
    scope: ApiTokenScope,
    issued_by: Option<&str>,
) -> Result<(String, String), AppError> {
    // 256 bits of CSPRNG entropy, matching session tokens. Storage and
    // validation are format-agnostic (SHA-256 of the raw string), so older
    // 122-bit UUID-based tokens keep validating unchanged.
    let mut token_bytes = [0u8; 32];
    {
        use rand::RngExt;
        rand::rng().fill(&mut token_bytes);
    }
    let raw_token = format!("san_{}", hex::encode(token_bytes));
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    let token_hash = hex::encode(hasher.finalize());

    let id = Uuid::new_v4().to_string();
    let created_at = chrono::Utc::now().to_rfc3339();
    let expires_at = super::after(chrono::Utc::now(), super::days(expires_in_days)).to_rfc3339();

    repo.create_api_token(NewApiToken {
        id: &id,
        user_id,
        name,
        token_hash: &token_hash,
        scope,
        created_at: &created_at,
        expires_at: &expires_at,
        issued_by,
    })
    .await?;
    Ok((id, raw_token))
}

pub async fn list_api_tokens(
    repo: &impl SpecRepository,
    user_id: i64,
) -> Result<Vec<ApiToken>, AppError> {
    Ok(repo.list_api_tokens(user_id).await?)
}

/// Revokes the token, returning whether one was found and owned by `user_id`
/// so the caller can answer 404 instead of reporting a success that never
/// happened.
pub async fn revoke_api_token(
    repo: &impl SpecRepository,
    token_id: &str,
    user_id: i64,
) -> Result<bool, AppError> {
    Ok(repo.delete_api_token(token_id, user_id).await?)
}

/// How long a token's `last_used_at` stamp is left alone after a use.
///
/// A client polling every few seconds would otherwise turn every request into
/// a write; a minute is precise enough for "when was this token last used?".
pub const LAST_USED_STAMP_INTERVAL: chrono::Duration = chrono::Duration::minutes(1);

/// Whether `last_used_at` is stale enough to be stamped again at `now`.
///
/// Accepts both spellings a stored stamp may have — RFC 3339 (what this code
/// writes) and the bare `YYYY-MM-DD HH:MM:SS` UTC form older rows carry. An
/// unreadable stamp is treated as due, so one bad row heals rather than sticks.
pub fn last_used_stamp_due(last_used_at: Option<&str>, now: chrono::DateTime<chrono::Utc>) -> bool {
    let Some(stamp) = last_used_at else {
        return true;
    };
    let parsed = chrono::DateTime::parse_from_rfc3339(stamp)
        .map(|t| t.with_timezone(&chrono::Utc))
        .or_else(|_| {
            chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H:%M:%S").map(|t| t.and_utc())
        });
    match parsed {
        Ok(stamped) => now.signed_duration_since(stamped) >= LAST_USED_STAMP_INTERVAL,
        Err(_) => true,
    }
}

/// Resolve a raw API token to its identity, if it is live.
///
/// Stamps `last_used_at` at most once per [`LAST_USED_STAMP_INTERVAL`] per
/// token. A failed stamp does not fail the request: the token is valid, and a
/// missing "last used" is a cosmetic loss.
#[instrument(skip_all)]
pub async fn validate_api_token(
    repo: &impl SpecRepository,
    raw_token: &str,
) -> Result<Option<ApiTokenIdentity>, AppError> {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    let token_hash = hex::encode(hasher.finalize());

    let Some(identity) = repo.validate_api_token(&token_hash).await? else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    if last_used_stamp_due(identity.last_used_at.as_deref(), now)
        && let Err(e) = repo
            .touch_api_token(&identity.token_id, &now.to_rfc3339())
            .await
    {
        tracing::warn!("Could not stamp last_used_at for an API token: {}", e);
    }
    Ok(Some(identity))
}

#[cfg(test)]
mod tests;
