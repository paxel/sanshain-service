// Shipped code may not use `unsafe` and may not panic: the lint set is in
// Cargo.toml (`[lints]`).
#![forbid(unsafe_code)]

use axum_prometheus::PrometheusMetricLayer;
use chrono::Utc;
use sanshain_service::application::background::job_failed;
use sqlx::postgres::PgPoolOptions;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use std::collections::{HashMap, VecDeque};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use sanshain_service::application::services;
use sanshain_service::infrastructure::cached_repository::CachedSpecRepository;
use sanshain_service::infrastructure::database::DatabaseRepo;
use sanshain_service::infrastructure::postgres_repository::PostgresSpecRepository;
use sanshain_service::infrastructure::sqlite_repository::SqliteSpecRepository;
use sanshain_service::infrastructure::telemetry;
use sanshain_service::{AppState, LogCaptureLayer, create_app};

/// Read a numeric setting, refusing to start when the value is not one.
///
/// These were all parsed with `.ok().unwrap_or(default)`, so `LOG_BUFFER_SIZE=1OO`
/// silently became 100 and the operator believed a setting was active that the
/// service had ignored. A
/// container that will not start is far cheaper to diagnose than one running
/// with settings nobody chose. Called before tracing is initialised, so the
/// message goes to stderr where a container runtime will surface it.
fn env_number<T>(name: &str, default: T) -> T
where
    T: std::str::FromStr + std::fmt::Display,
{
    match std::env::var(name) {
        Err(_) => default,
        Ok(raw) => match raw.trim().parse::<T>() {
            Ok(value) => value,
            Err(_) => {
                eprintln!(
                    "CONFIGURATION ERROR: {name}={raw:?} is not a valid number. \
                     Correct it or unset it to use the default ({default})."
                );
                std::process::exit(1);
            }
        },
    }
}

/// The database to open: `DATABASE_URL`, or the SQLite default.
///
/// Set but empty counts as unset: the Helm chart and the Kustomize Secret used
/// to render the key with an empty value when nothing was configured, and an
/// empty SQLite file name opens a private temporary database instead of the
/// file under `/data`.
fn database_url(configured: Option<String>) -> String {
    configured
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| "sqlite:sanshain.db?mode=rwc".into())
}

/// The cipher of the key `value` of the variable `name`, or in the file
/// `path` of `<name>_FILE` (san-1078: `SANSHAIN_SECRET_KEY`; san-1086:
/// `SANSHAIN_SECRET_KEY_OLD`); `None` when neither is set. Messages never
/// repeat the key.
fn read_secret_key(
    name: &str,
    value: Option<String>,
    path: Option<String>,
) -> Result<Option<std::sync::Arc<dyn sanshain_service::domain::ports::SecretCipher>>, String> {
    let file = format!("{name}_FILE");
    let text = match (value, path) {
        (Some(_), Some(_)) => {
            return Err(format!("Set {name} or {file}, not both"));
        }
        (Some(key), None) => key,
        (None, Some(path)) => std::fs::read_to_string(&path)
            .map_err(|e| format!("{file} '{path}' cannot be read: {e}"))?,
        (None, None) => return Ok(None),
    };
    let cipher =
        sanshain_service::infrastructure::secret_cipher::AesGcmCipher::from_key_text(&text)
            .map_err(|e| format!("{name}: {e}"))?;
    Ok(Some(std::sync::Arc::new(cipher)))
}

/// Same contract for a setting with a fixed vocabulary: an unrecognised value
/// is refused rather than quietly treated as "not the special one".
fn env_choice(name: &str, allowed: &[&str], default: &str) -> String {
    match std::env::var(name) {
        Err(_) => default.to_string(),
        Ok(raw) => {
            let value = raw.trim().to_ascii_lowercase();
            if allowed.contains(&value.as_str()) {
                value
            } else {
                eprintln!(
                    "CONFIGURATION ERROR: {name}={raw:?} is not recognised. \
                     Valid values: {}. Unset it to use the default ({default}).",
                    allowed.join(", ")
                );
                std::process::exit(1);
            }
        }
    }
}

#[tokio::main]
pub async fn main() {
    let log_buffer_size = env_number::<usize>("LOG_BUFFER_SIZE", 100);
    let buffer_capacity = log_buffer_size.saturating_add(1);

    let business_logic_debug = Arc::new(AtomicBool::new(false));
    let admin_user_debug = Arc::new(AtomicBool::new(false));
    let requests_total = Arc::new(AtomicU64::new(0));
    let failures_total = Arc::new(AtomicU64::new(0));
    let error_buffer = Arc::new(std::sync::Mutex::new(VecDeque::with_capacity(
        buffer_capacity,
    )));
    let warn_buffer = Arc::new(std::sync::Mutex::new(VecDeque::with_capacity(
        buffer_capacity,
    )));
    let info_buffer = Arc::new(std::sync::Mutex::new(VecDeque::with_capacity(
        buffer_capacity,
    )));
    let debug_buffer = Arc::new(std::sync::Mutex::new(VecDeque::with_capacity(
        buffer_capacity,
    )));

    let capture_layer = LogCaptureLayer {
        max_size: log_buffer_size,
        error_buffer: error_buffer.clone(),
        warn_buffer: warn_buffer.clone(),
        info_buffer: info_buffer.clone(),
        debug_buffer: debug_buffer.clone(),
        business_logic_debug: business_logic_debug.clone(),
        admin_user_debug: admin_user_debug.clone(),
    };

    use tracing_subscriber::Layer;
    let stdout_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "sanshain_service=info,tower_http=warn".into());

    // We want the capture layer to see DEBUG logs so they can be toggled at runtime,
    // but we keep stdout at INFO by default to avoid noise.
    let capture_log_filter = std::env::var("CAPTURE_LOG_FILTER")
        .unwrap_or_else(|_| "sanshain_service=debug,tower_http=debug".into());
    let capture_filter = tracing_subscriber::EnvFilter::new(capture_log_filter);

    let otel_enabled = env_choice("OTEL_ENABLED", &["true", "false"], "false") == "true";
    let (otel_layer, otel_provider) = if otel_enabled {
        match telemetry::init_tracer() {
            Ok((layer, provider)) => (Some(layer), Some(provider)),
            Err(e) => {
                // The tracing subscriber is not initialized yet, so stderr is
                // the only reliable channel here.
                eprintln!("ERROR: Failed to initialize OpenTelemetry tracing: {}", e);
                std::process::exit(1);
            }
        }
    } else {
        (None, None)
    };

    let registry = tracing_subscriber::registry()
        .with(capture_layer.with_filter(capture_filter))
        .with(otel_layer);

    if env_choice("LOG_FORMAT", &["json", "text"], "text") == "json" {
        registry
            .with(
                tracing_subscriber::fmt::layer()
                    .json()
                    .with_filter(stdout_filter),
            )
            .init();
    } else {
        registry
            .with(tracing_subscriber::fmt::layer().with_filter(stdout_filter))
            .init();
    }

    // Build the outbound TLS trust store, including any CA certificates the
    // operator mounted. Runs before the listener binds and so before any LDAPS
    // connection, and is fatal on failure: starting with a trust store that
    // silently lacks the mounted certificates is the failure this prevents.
    if let Err(e) = sanshain_service::infrastructure::tls::init_from_env() {
        tracing::error!("Can't build the TLS trust store: {}", e);
        eprintln!("ERROR: Can't build the TLS trust store: {}", e);
        std::process::exit(1);
    }

    let db_connection_str = database_url(std::env::var("DATABASE_URL").ok());

    let repo = if db_connection_str.starts_with("postgres://")
        || db_connection_str.starts_with("postgresql://")
    {
        let max_connections = env_number::<u32>("MAX_POSTGRES_CONNECTIONS", 20);

        let pool = match PgPoolOptions::new()
            .max_connections(max_connections)
            .connect(&db_connection_str)
            .await
        {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("Can't connect to PostgreSQL database: {}", e);
                eprintln!("ERROR: Can't connect to PostgreSQL database: {}", e);
                std::process::exit(1);
            }
        };
        let pg_repo = PostgresSpecRepository::new(pool);
        if let Err(e) = pg_repo.run_migrations().await {
            tracing::error!("Can't run PostgreSQL migrations: {}", e);
            eprintln!("ERROR: Can't run PostgreSQL migrations: {}", e);
            std::process::exit(1);
        }
        tracing::info!("Using PostgreSQL database backend");
        DatabaseRepo::Postgres(pg_repo)
    } else {
        let sqlite_busy_timeout_ms = env_number::<u64>("SQLITE_BUSY_TIMEOUT_MS", 5000);

        let connection_options = match SqliteConnectOptions::from_str(&db_connection_str) {
            Ok(opts) => opts,
            Err(e) => {
                tracing::error!("Invalid database URL: {}", e);
                eprintln!("ERROR: Invalid database URL: {}", e);
                std::process::exit(1);
            }
        }
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_millis(sqlite_busy_timeout_ms))
        .synchronous(SqliteSynchronous::Normal);

        // WAL mode supports concurrent readers beside one writer; a pool of 1
        // would serialize every query. Write transactions use BEGIN IMMEDIATE
        // (see SqliteSpecRepository::write_tx) so writers queue on busy_timeout
        // rather than fail once the pool exceeds one connection.
        let max_connections = env_number::<u32>("MAX_SQLITE_CONNECTIONS", 5);

        let pool = match SqlitePoolOptions::new()
            .max_connections(max_connections)
            .connect_with(connection_options)
            .await
        {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("Can't connect to SQLite database: {}", e);
                eprintln!("ERROR: Can't connect to SQLite database: {}", e);
                std::process::exit(1);
            }
        };
        let sqlite_repo = SqliteSpecRepository::new(pool);
        if let Err(e) = sqlite_repo.run_migrations().await {
            tracing::error!("Can't run SQLite migrations: {}", e);
            eprintln!("ERROR: Can't run SQLite migrations: {}", e);
            std::process::exit(1);
        }
        tracing::info!("Using SQLite database backend");
        DatabaseRepo::Sqlite(sqlite_repo)
    };

    // Wrap with in-memory cache layer
    let cache_memory_mb = env_number::<u64>("CACHE_MEMORY_MB", 256);
    let repo = CachedSpecRepository::new(repo, cache_memory_mb);
    if cache_memory_mb > 0 {
        tracing::info!("In-memory cache enabled with {} MB limit", cache_memory_mb);
    } else {
        tracing::info!("In-memory cache disabled (CACHE_MEMORY_MB=0)");
    }

    // One-time rewrite of spec text stored before provides normalized line
    // endings and the BOM (ADR-0008). Fatal like a failed SQL migration: a
    // half-normalized store would answer CRLF re-provides of old GA versions
    // with immutability conflicts.
    if let Err(e) = services::normalize_stored_spec_text(&repo).await {
        tracing::error!("Can't normalize stored spec text: {}", e);
        eprintln!("ERROR: Can't normalize stored spec text: {}", e);
        std::process::exit(1);
    }

    // One-time re-cut of OpenAPI snippets stored before they carried the
    // context outside the operation (san-1044). Not fatal: the old snippets
    // still serve, and a failed run is repeated on the next start.
    if let Err(e) = services::resplit_stored_openapi_snippets(&repo).await {
        tracing::warn!("Can't cut the stored OpenAPI snippets again: {}", e);
    }

    // Where the first-login message sends the operator (and, later, the base
    // of webhook deep links and the address the MCP setup tools answer):
    // PUBLIC_BASE_URL when set, the bind address else.
    let public_base_url = std::env::var("PUBLIC_BASE_URL")
        .ok()
        .map(|u| u.trim().trim_end_matches('/').to_string())
        .filter(|u| !u.is_empty());
    if let Some(url) = &public_base_url
        && !(url.starts_with("http://") || url.starts_with("https://"))
    {
        eprintln!(
            "CONFIGURATION ERROR: PUBLIC_BASE_URL={url:?} must start with http:// or https://."
        );
        std::process::exit(1);
    }
    let bind_address = std::env::var("BIND_ADDRESS").unwrap_or_else(|_| "0.0.0.0:3000".into());

    // Ensure initial admin user exists
    let admin_url = services::initial_admin_url(public_base_url.as_deref(), &bind_address);
    if let Err(e) = services::ensure_initial_admin(
        &repo,
        &admin_url,
        &sanshain_service::infrastructure::sqlite_snapshot::initial_admin_password_file(
            &db_connection_str,
        ),
    )
    .await
    {
        tracing::error!("Can't create initial admin: {}", e);
        eprintln!("ERROR: Can't create initial admin: {}", e);
        std::process::exit(1);
    }

    // Dev picked before 2.10 on a server without the gate did nothing; such an
    // instance has run as Local, and the setting now says so.
    match services::settle_ungated_dev_mode(&repo).await {
        Ok(true) => tracing::warn!(
            "The stored auth mode was Dev, but ALLOW_INSECURE_DEV_MODE is not set: switched it to Local, which is how the instance has been working"
        ),
        Ok(false) => {}
        Err(e) => tracing::error!("Could not check the stored dev mode: {}", e),
    }

    // A dev_user from before 2.10 carried a password written in the source;
    // lock it whatever the mode, so it never signs in as an admin.
    match services::lock_dev_user(&repo).await {
        Ok(true) => tracing::warn!(
            "Locked the password of dev_user: it was a fixed password from the source and signed in as an admin"
        ),
        Ok(false) => {}
        Err(e) => tracing::error!("Could not lock the password of dev_user: {}", e),
    }

    // san-1078: the key the stored secrets are sealed with. An unusable key
    // stops the start like every invalid value; a missing or wrong one does
    // not (directory and OIDC sign-in and webhooks wait, the admin page says why).
    // san-1086: SANSHAIN_SECRET_KEY_OLD beside it reseals from the old key at
    // this start, the rotation by restart.
    let (secret_cipher, old_secret_cipher) = match (
        read_secret_key(
            "SANSHAIN_SECRET_KEY",
            std::env::var("SANSHAIN_SECRET_KEY").ok(),
            std::env::var("SANSHAIN_SECRET_KEY_FILE").ok(),
        ),
        read_secret_key(
            "SANSHAIN_SECRET_KEY_OLD",
            std::env::var("SANSHAIN_SECRET_KEY_OLD").ok(),
            std::env::var("SANSHAIN_SECRET_KEY_OLD_FILE").ok(),
        ),
    ) {
        (Ok(cipher), Ok(old)) => (cipher, old),
        (Err(e), _) | (_, Err(e)) => {
            tracing::error!("{}", e);
            std::process::exit(1);
        }
    };
    match services::init_secret_key_rotating(&repo, secret_cipher, old_secret_cipher).await {
        Ok(state) => tracing::info!("Stored secrets: {:?}", state),
        Err(e) => tracing::error!("Could not check the stored secrets against the key: {}", e),
    }

    // Carry a previously configured directory admin group into the group
    // mapping. Best effort: an instance that has never used the directory has
    // nothing to migrate, and failing to migrate must not stop the service from
    // starting — it would leave the operator with neither the old behaviour nor
    // a running instance.
    if let Err(e) = services::migrate_stored_admin_group(&repo).await {
        tracing::warn!(
            "Could not carry the configured directory admin group into the group mapping: {}",
            e
        );
    }

    // Dev mode lets any caller reach protected endpoints without a token and
    // must never be left enabled in production. It is on only while the auth
    // mode is Dev and the `ALLOW_INSECURE_DEV_MODE` safety gate is open; a
    // stored Dev without the gate was switched to Local above.
    if std::env::var("SANSHAIN_DEV_MODE").is_ok() {
        tracing::warn!(
            "SANSHAIN_DEV_MODE is ignored: dev mode is the Dev auth mode, picked on the admin page or with INITIAL_AUTH_MODE=dev"
        );
    }
    let dev_user = if services::get_dev_mode(&repo).await.unwrap_or(false) {
        tracing::warn!(
            "SECURITY WARNING: dev_mode is ENABLED - API endpoints accept unauthenticated requests. Disable it in production."
        );
        eprintln!(
            "SECURITY WARNING: dev_mode is ENABLED - API endpoints accept unauthenticated requests. Disable it in production."
        );
        match services::ensure_dev_user(&repo).await {
            Ok(user) => Some(user),
            Err(e) => {
                tracing::warn!("Could not ensure dev_user in database: {}", e);
                None
            }
        }
    } else {
        None
    };

    let instance_id =
        std::env::var("INSTANCE_ID").unwrap_or_else(|_| uuid::Uuid::new_v4().to_string());
    tracing::info!("Instance ID: {}", instance_id);

    let (prometheus_layer, prometheus_handle) = PrometheusMetricLayer::pair();

    let max_body_bytes = env_number::<usize>(
        "MAX_SPEC_BODY_BYTES",
        sanshain_service::DEFAULT_MAX_BODY_BYTES,
    );
    if max_body_bytes == 0 {
        eprintln!("CONFIGURATION ERROR: MAX_SPEC_BODY_BYTES=0 would reject every request.");
        std::process::exit(1);
    }
    tracing::info!("Maximum request body size: {} bytes", max_body_bytes);

    let spec_updated_channel_size = env_number::<usize>("SPEC_UPDATED_CHANNEL_SIZE", 100);

    let mcp = sanshain_service::presentation::mcp::McpConfig {
        enabled: env_choice("MCP_ENABLED", &["true", "false"], "true") == "true",
        calls_per_minute: env_number::<u32>(
            "MCP_CALLS_PER_MINUTE",
            sanshain_service::presentation::mcp::DEFAULT_MCP_CALLS_PER_MINUTE,
        ),
        max_result_bytes: env_number::<usize>(
            "MCP_MAX_RESULT_BYTES",
            sanshain_service::presentation::mcp::DEFAULT_MCP_MAX_RESULT_BYTES,
        ),
        public_base_url: public_base_url.clone(),
    };
    if mcp.calls_per_minute == 0 {
        eprintln!("CONFIGURATION ERROR: MCP_CALLS_PER_MINUTE=0 would refuse every MCP call.");
        std::process::exit(1);
    }
    if mcp.max_result_bytes == 0 {
        eprintln!("CONFIGURATION ERROR: MCP_MAX_RESULT_BYTES=0 would summarise every MCP answer.");
        std::process::exit(1);
    }
    if mcp.enabled {
        tracing::info!(
            "MCP endpoint enabled at /mcp ({} calls/minute per token, {} byte answers)",
            mcp.calls_per_minute,
            mcp.max_result_bytes
        );
    } else {
        tracing::info!("MCP endpoint disabled (MCP_ENABLED=false)");
    }

    // Root is resolved from configuration and never stored, so no stored grant
    // can revoke it. Falling back to the bootstrap administrator's name keeps an
    // existing deployment with a root account without being reconfigured.
    let root_users =
        std::sync::Arc::new(sanshain_service::domain::permissions::RootUsers::resolve(
            std::env::var("SANSHAIN_ROOT_USERS").ok().as_deref(),
            std::env::var("INITIAL_ADMIN_USERNAME").ok().as_deref(),
        ));
    tracing::info!(
        "Root users (configuration-held, cannot be revoked in-app): {}",
        root_users.usernames().collect::<Vec<_>>().join(", ")
    );
    // Root authority is a username match, so every root name must be claimed
    // by an account before anyone else can claim it.
    if let Err(e) = services::claim_root_usernames(&repo, &root_users).await {
        tracing::error!("Can't claim root usernames: {}", e);
        eprintln!("ERROR: Can't claim root usernames: {}", e);
        std::process::exit(1);
    }

    // Webhooks (#47): the outbox is written at the sources only while
    // enabled; the worker below delivers it.
    let webhooks_enabled = env_choice("WEBHOOKS_ENABLED", &["true", "false"], "true") == "true";
    sanshain_service::application::webhook_service::set_emission_enabled(webhooks_enabled);
    let webhook_worker_interval_secs = env_number::<u64>("WEBHOOK_WORKER_INTERVAL_SECS", 5);
    let webhook_delivery_timeout_secs = env_number::<u64>("WEBHOOK_DELIVERY_TIMEOUT_SECS", 10);
    if webhook_worker_interval_secs == 0 || webhook_delivery_timeout_secs == 0 {
        eprintln!(
            "CONFIGURATION ERROR: WEBHOOK_WORKER_INTERVAL_SECS and WEBHOOK_DELIVERY_TIMEOUT_SECS must be greater than 0."
        );
        std::process::exit(1);
    }

    let (spec_updated_tx, _) = tokio::sync::broadcast::channel(spec_updated_channel_size);
    let system = sysinfo::System::new_all().ok();

    let state = AppState {
        repo,
        db_url: db_connection_str,
        dev_user,
        csrf_tokens: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
        instance_id,
        spec_updated_tx,
        error_buffer,
        warn_buffer,
        info_buffer,
        debug_buffer,
        business_logic_debug,
        admin_user_debug,
        requests_total,
        failures_total,
        process_start_time: Utc::now(),
        prometheus_handle,
        system: Arc::new(std::sync::Mutex::new(system)),
        max_body_bytes,
        snapshot_in_progress: Arc::new(AtomicBool::new(false)),
        root_users,
        directory_roles:
            sanshain_service::application::directory_roles::DirectoryRoleCache::from_env(),
        mcp,
    };

    // Spawn background cleanup task (snapshots, dependencies, CSRF tokens)
    let cleanup_repo = state.repo.clone();
    let cleanup_csrf = state.csrf_tokens.clone();

    let cleanup_interval_secs = env_number::<u64>("CLEANUP_INTERVAL_SECS", 3600);
    // A zero period is not a valid timer: refused here like the webhook
    // intervals, instead of panicking when the interval is created.
    if cleanup_interval_secs == 0 {
        eprintln!("CONFIGURATION ERROR: CLEANUP_INTERVAL_SECS must be greater than 0.");
        std::process::exit(1);
    }

    let csrf_max_age_hours = env_number::<i64>("CSRF_MAX_AGE_HOURS", 24);

    tokio::spawn(async move {
        let mut interval =
            tokio::time::interval(std::time::Duration::from_secs(cleanup_interval_secs));
        loop {
            interval.tick().await;
            match services::cleanup_expired_snapshots(&cleanup_repo).await {
                Ok(0) => {}
                Ok(n) => tracing::info!("Snapshot cleanup: deleted {} unused snapshots", n),
                Err(e) => job_failed("snapshot_cleanup", "Snapshot cleanup", &e),
            }
            match services::cleanup_stale_dependencies(&cleanup_repo).await {
                Ok(0) => {}
                Ok(n) => tracing::info!("Dependency cleanup: pruned {} stale dependencies", n),
                Err(e) => job_failed("dependency_cleanup", "Dependency cleanup", &e),
            }
            match services::cleanup_stale_trunk_data(&cleanup_repo).await {
                Ok(0) => {}
                Ok(n) => tracing::info!("Trunk cleanup: closed {} stale trunk pins", n),
                Err(e) => job_failed("trunk_cleanup", "Trunk cleanup", &e),
            }
            match services::cleanup_expired_credentials(&cleanup_repo).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(
                    "Credential cleanup: removed {} expired sessions and API tokens",
                    n
                ),
                Err(e) => job_failed("credential_cleanup", "Credential cleanup", &e),
            }
            match sanshain_service::application::webhook_delivery::cleanup_webhook_data(
                &cleanup_repo,
            )
            .await
            {
                Ok(0) => {}
                Ok(n) => tracing::info!("Webhook cleanup: removed {} settled deliveries", n),
                Err(e) => job_failed("webhook_cleanup", "Webhook cleanup", &e),
            }

            // Prune expired CSRF tokens
            {
                let mut tokens = cleanup_csrf.write().await;
                let now = Utc::now();
                let max_age = chrono::TimeDelta::try_hours(csrf_max_age_hours)
                    .unwrap_or(chrono::TimeDelta::MAX);
                let before_count = tokens.len();
                tokens.retain(|_, created_at| now.signed_duration_since(*created_at) < max_age);
                let pruned = before_count.saturating_sub(tokens.len());
                if pruned > 0 {
                    tracing::info!("CSRF cleanup: pruned {} expired tokens", pruned);
                }
            }
        }
    });

    // The webhook worker (#47): one pass per interval, each replica for
    // itself — the claim is what keeps two replicas from sending one
    // delivery twice.
    if webhooks_enabled {
        let worker_repo = state.repo.clone();
        let sender =
            match sanshain_service::infrastructure::webhook_sender::ReqwestWebhookSender::new(
                std::time::Duration::from_secs(webhook_delivery_timeout_secs),
            ) {
                Ok(sender) => sender,
                Err(e) => {
                    tracing::error!("Can't build the webhook HTTP client: {}", e);
                    eprintln!("ERROR: Can't build the webhook HTTP client: {}", e);
                    std::process::exit(1);
                }
            };
        let config = sanshain_service::application::webhook_delivery::WebhookDeliveryConfig {
            public_base_url: public_base_url.clone(),
            delivery_timeout_secs: webhook_delivery_timeout_secs,
            ..Default::default()
        };
        tracing::info!(
            "Webhook worker enabled: every {} s, {} s delivery timeout, deep links {}",
            webhook_worker_interval_secs,
            webhook_delivery_timeout_secs,
            public_base_url
                .as_deref()
                .map(|u| format!("on {u}"))
                .unwrap_or_else(|| "from the OIDC redirect URL, if any".to_string())
        );
        tokio::spawn(async move {
            let mut interval =
                tokio::time::interval(std::time::Duration::from_secs(webhook_worker_interval_secs));
            loop {
                interval.tick().await;
                match sanshain_service::application::webhook_delivery::deliver_due(
                    &worker_repo,
                    &sender,
                    &config,
                    Utc::now(),
                )
                .await
                {
                    Ok(summary) if summary == Default::default() => {}
                    Ok(summary) => tracing::info!(
                        "Webhook pass: {} delivered, {} failed, {} dead",
                        summary.delivered,
                        summary.failed,
                        summary.dead
                    ),
                    Err(e) => job_failed("webhook_delivery", "Webhook pass", &e),
                }
            }
        });
    } else {
        tracing::info!("Webhooks disabled (WEBHOOKS_ENABLED=false): no events are written or sent");
    }

    let app = create_app(state).layer(prometheus_layer);

    if bind_address.starts_with("0.0.0.0") || bind_address.starts_with("[::]") {
        tracing::warn!(
            "SECURITY WARNING: binding to all interfaces ({}). Set BIND_ADDRESS=127.0.0.1:3000 to restrict access to localhost.",
            bind_address
        );
        eprintln!(
            "SECURITY WARNING: binding to all interfaces ({}). Set BIND_ADDRESS=127.0.0.1:3000 to restrict access to localhost.",
            bind_address
        );
    }
    let addr: std::net::SocketAddr = match bind_address.parse() {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("Invalid bind address '{}': {}", bind_address, e);
            eprintln!("ERROR: Invalid bind address '{}': {}", bind_address, e);
            std::process::exit(1);
        }
    };
    tracing::info!("Listening on {}", addr);

    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("Failed to bind to {}: {}", addr, e);
            if e.kind() == std::io::ErrorKind::AddrInUse {
                eprintln!(
                    "ERROR: Address {} already in use. Another instance might be running.",
                    addr
                );
            } else {
                eprintln!("ERROR: Failed to bind to {}: {}", addr, e);
            }
            std::process::exit(1);
        }
    };

    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        tracing::error!("Server error: {}", e);
        eprintln!("ERROR: Server error: {}", e);
        std::process::exit(1);
    }

    if let Some(provider) = otel_provider {
        telemetry::shutdown_telemetry(provider);
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::error!("failed to install Ctrl+C handler: {}", e);
            eprintln!("ERROR: failed to install Ctrl+C handler: {}", e);
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(e) => {
                tracing::error!("failed to install signal handler: {}", e);
                eprintln!("ERROR: failed to install signal handler: {}", e);
                // Fallback to pending if we can't install the handler
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("signal received, starting graceful shutdown");
}

#[cfg(test)]
mod tests {
    use super::database_url;

    /// Defect 1 of 2.6.1: the shipped Secrets injected `DATABASE_URL=""`.
    #[test]
    fn database_url_treats_empty_as_unset() {
        assert_eq!(
            database_url(Some("postgres://u:p@db/sanshain".to_string())),
            "postgres://u:p@db/sanshain"
        );
        for unset in [None, Some(String::new()), Some("  ".to_string())] {
            assert_eq!(database_url(unset), "sqlite:sanshain.db?mode=rwc");
        }
    }
}
