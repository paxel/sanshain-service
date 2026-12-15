//! The core behavioral suite of the 2.0 version-line model (ADR-0003), at the
//! router seam: producer-declared versions, declared stability, GA
//! immutability, mislabel checking, exact-pin resolution and use-based
//! snapshot expiry.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use chrono::Utc;
use sanshain_service::application::services;
use sanshain_service::domain::models::ApiType;
use sanshain_service::domain::ports::SpecRepository;
use sanshain_service::infrastructure::cached_repository::CachedSpecRepository;
use sanshain_service::infrastructure::database::DatabaseRepo;
use sanshain_service::infrastructure::sqlite_repository::SqliteSpecRepository;
use sanshain_service::{AppState, create_app};
use serde_json::{Value, json};
use sqlx::sqlite::SqlitePoolOptions;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, OnceLock};
use tokio::sync::RwLock;
use tower::ServiceExt;

static TEST_PROMETHEUS_HANDLE: OnceLock<metrics_exporter_prometheus::PrometheusHandle> =
    OnceLock::new();

fn get_test_prometheus_handle() -> metrics_exporter_prometheus::PrometheusHandle {
    TEST_PROMETHEUS_HANDLE
        .get_or_init(|| {
            let (_, handle) = axum_prometheus::PrometheusMetricLayer::pair();
            handle
        })
        .clone()
}

fn test_app_state(repo: SqliteSpecRepository) -> AppState {
    let (spec_updated_tx, _) = tokio::sync::broadcast::channel(100);
    AppState {
        repo: CachedSpecRepository::new(DatabaseRepo::Sqlite(repo), 256),
        db_url: "sqlite::memory:".to_string(),
        dev_user: None,
        csrf_tokens: Arc::new(RwLock::new(HashMap::new())),
        instance_id: "test".to_string(),
        spec_updated_tx,
        error_buffer: Arc::new(std::sync::Mutex::new(VecDeque::new())),
        warn_buffer: Arc::new(std::sync::Mutex::new(VecDeque::new())),
        info_buffer: Arc::new(std::sync::Mutex::new(VecDeque::new())),
        debug_buffer: Arc::new(std::sync::Mutex::new(VecDeque::new())),
        business_logic_debug: Arc::new(AtomicBool::new(false)),
        admin_user_debug: Arc::new(AtomicBool::new(false)),
        requests_total: Arc::new(AtomicU64::new(0)),
        failures_total: Arc::new(AtomicU64::new(0)),
        process_start_time: Utc::now(),
        prometheus_handle: get_test_prometheus_handle(),
        system: Arc::new(std::sync::Mutex::new(sysinfo::System::new_all().ok())),
        max_body_bytes: sanshain_service::DEFAULT_MAX_BODY_BYTES,
        snapshot_in_progress: Arc::new(AtomicBool::new(false)),
        mcp: Default::default(),
        directory_roles: sanshain_service::application::directory_roles::DirectoryRoleCache::new(
            std::time::Duration::from_secs(300),
        ),
        root_users: std::sync::Arc::new(sanshain_service::domain::permissions::RootUsers::resolve(
            Some("root"),
            None,
        )),
    }
}

#[cfg(test)]
struct TestContext {
    app: axum::Router,
    pool: sqlx::SqlitePool,
    /// Session token of a fully privileged user, for both API and admin calls.
    token: String,
}

// `cfg(test)` is always true in this crate; the attribute marks the helpers as
// test code for clippy's `allow-unwrap-in-tests`.
#[cfg(test)]
async fn setup() -> TestContext {
    setup_on(migrated_pool().await).await
}

/// An in-memory database with every migration applied, nothing else.
#[cfg(test)]
async fn migrated_pool() -> sqlx::SqlitePool {
    let pool = SqlitePoolOptions::new()
        .connect("sqlite::memory:")
        .await
        .unwrap();
    SqliteSpecRepository::new(pool.clone())
        .run_migrations()
        .await
        .unwrap();
    pool
}

/// The app over an already migrated (and possibly seeded) database.
#[cfg(test)]
async fn setup_on(pool: sqlx::SqlitePool) -> TestContext {
    let repo = SqliteSpecRepository::new(pool.clone());

    // A real seeded user with a real session token — no auth bypasses.
    let hash = services::hash_password("root-pass").unwrap();
    let user = repo.create_user("root", &hash, true).await.unwrap();
    repo.grant_user_role(user.id, "admin").await.unwrap();
    let session = repo
        .create_session(user.id, "2099-12-31T23:59:59")
        .await
        .unwrap();

    let app = create_app(test_app_state(repo));
    TestContext {
        app,
        pool,
        token: session.token,
    }
}

#[cfg(test)]
async fn send(
    ctx: &TestContext,
    method: &str,
    uri: &str,
    body: Option<Value>,
    extra_headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, String) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("Authorization", format!("Bearer {}", ctx.token));
    for (name, value) in extra_headers {
        builder = builder.header(*name, *value);
    }
    let request = match body {
        Some(json) => builder
            .header("Content-Type", "application/json")
            .body(Body::from(serde_json::to_vec(&json).unwrap()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, String::from_utf8_lossy(&bytes).to_string())
}

#[cfg(test)]
fn as_json(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or_else(|e| panic!("expected JSON, got {e}: {body}"))
}

#[cfg(test)]
async fn provide(
    ctx: &TestContext,
    producer: &str,
    stability: &str,
    yaml: &str,
) -> (StatusCode, Value) {
    let payload = json!({
        "producername": producer,
        "openapi_yaml": yaml,
        "stability": stability,
    });
    let (status, _, body) = send(ctx, "POST", "/provide", Some(payload), &[]).await;
    (status, as_json(&body))
}

#[cfg(test)]
async fn require(
    ctx: &TestContext,
    consumer: &str,
    producer: &str,
    version: &str,
    path: &str,
    method: &str,
) -> (StatusCode, HeaderMap, String) {
    let uri = format!(
        "/require?consumername={}&producername={}&version={}&path={}&method={}",
        consumer, producer, version, path, method
    );
    send(ctx, "GET", &uri, None, &[]).await
}

/// A spec with `/users` and `/orders`.
#[cfg(test)]
fn spec_two_endpoints(version: &str) -> String {
    format!(
        "openapi: 3.0.3\ninfo:\n  title: Fixture\n  version: {version}\npaths:\n  /users:\n    get:\n      responses:\n        '200':\n          description: OK\n  /orders:\n    get:\n      responses:\n        '200':\n          description: OK\n"
    )
}

/// The same spec with `/orders` removed — breaking relative to `spec_two_endpoints`.
#[cfg(test)]
fn spec_users_only(version: &str) -> String {
    format!(
        "openapi: 3.0.3\ninfo:\n  title: Fixture\n  version: {version}\npaths:\n  /users:\n    get:\n      responses:\n        '200':\n          description: OK\n"
    )
}

/// Same endpoint set as `spec_two_endpoints` but with a changed description —
/// different bytes, compatible shape.
#[cfg(test)]
fn spec_two_endpoints_reworded(version: &str) -> String {
    spec_two_endpoints(version).replace("description: OK", "description: Fine")
}

// ---------------------------------------------------------------------------
// Rule 1: the version comes from the spec document itself.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn provide_rejects_missing_or_loose_versions_with_guidance() {
    let ctx = setup().await;

    // No info.version at all.
    let no_version = "openapi: 3.0.3\ninfo:\n  title: T\npaths:\n  /a:\n    get:\n      responses:\n        '200':\n          description: OK\n";
    let (status, body) = provide(&ctx, "vsvc", "snapshot", no_version).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"].as_str().unwrap().contains("no info.version"),
        "got: {body}"
    );

    // Non-numeric version parts still get guidance naming the accepted shape.
    let (status, body) = provide(&ctx, "vsvc", "snapshot", &spec_users_only("'1.beta'")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("MAJOR[.MINOR[.PATCH]]"),
        "got: {body}"
    );

    // -SNAPSHOT suffix: the message must point at the stability flag instead.
    let (status, body) =
        provide(&ctx, "vsvc", "snapshot", &spec_users_only("1.2.0-SNAPSHOT")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let message = body["error"].as_str().unwrap();
    assert!(message.contains("stability"), "got: {message}");
    assert!(message.contains("1.2.0"), "got: {message}");

    // Nothing was stored by any of the rejections.
    let (status, _, _) = send(&ctx, "GET", "/producers/vsvc/versions", None, &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn provide_accepts_v_prefixed_and_short_versions_with_implicit_zeroes() {
    let ctx = setup().await;

    // Short form: the omitted PATCH is zero, stored and answered canonically.
    let (status, body) = provide(&ctx, "vlenient", "snapshot", &spec_users_only("'1.2'")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["version"], "1.2.0", "got: {body}");

    // v-prefixed with only a MAJOR.
    let (status, body) = provide(&ctx, "vlenient", "snapshot", &spec_users_only("v2")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["version"], "2.0.0", "got: {body}");

    // Full three-part form with the v prefix.
    let (status, body) = provide(&ctx, "vlenient", "snapshot", &spec_users_only("v3.1.4")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["version"], "3.1.4", "got: {body}");
}

#[tokio::test]
async fn proto_provide_requires_the_version_marker_comment() {
    let ctx = setup().await;

    let without_marker = "syntax = \"proto3\";\npackage t;\nmessage Req {}\nmessage Res {}\nservice Svc { rpc Do (Req) returns (Res); }\n";
    let payload = json!({
        "producername": "grpc-svc",
        "proto_content": without_marker,
        "stability": "snapshot",
    });
    let (status, _, body) = send(&ctx, "POST", "/provide/grpc", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body.contains("// sanshain-version: MAJOR.MINOR.PATCH"),
        "the error must show the expected marker syntax, got: {body}"
    );

    let with_marker = format!("// sanshain-version: 1.2.0\n{without_marker}");
    let payload = json!({
        "producername": "grpc-svc",
        "proto_content": with_marker,
        "stability": "snapshot",
    });
    let (status, _, body) = send(&ctx, "POST", "/provide/grpc", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    let json = as_json(&body);
    assert_eq!(json["version"], "1.2.0");
    assert_eq!(json["stability"], "snapshot");
    assert_eq!(json["changes"]["inserts"], 1);
}

// ---------------------------------------------------------------------------
// Rule 2: `stability` is required; 1.x fields are rejected by name.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn provide_without_stability_is_rejected_naming_the_field() {
    let ctx = setup().await;
    let payload = json!({
        "producername": "svc",
        "openapi_yaml": spec_users_only("1.0.0"),
    });
    let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload), &[]).await;
    // Axum renders a JSON body that fails deserialization as 422.
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body.contains("missing field `stability`"),
        "the rejection must name the missing field, got: {body}"
    );
}

#[tokio::test]
async fn provide_rejects_branch_era_fields_by_name() {
    let ctx = setup().await;
    for field in ["branch", "base_version", "force", "source_protected_branch"] {
        let mut payload = json!({
            "producername": "svc",
            "openapi_yaml": spec_users_only("1.0.0"),
            "stability": "snapshot",
        });
        payload[field] = json!("x");
        let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload), &[]).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "field {field}: {body}"
        );
        assert!(
            body.contains(&format!("unknown field `{field}`")),
            "the rejection must name `{field}`, got: {body}"
        );
    }

    // Nothing was stored by any of the rejections.
    let (status, _, _) = send(&ctx, "GET", "/producers/svc/versions", None, &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn require_rejects_branch_era_parameters_by_name() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_users_only("1.0.0")).await;

    for param in [
        "branch",
        "timeout",
        "pull_from_branch",
        "source_protected_branch",
    ] {
        let uri = format!(
            "/require?consumername=c&producername=svc&version=1.0.0&path=/users&method=GET&{param}=x"
        );
        let (status, _, body) = send(&ctx, "GET", &uri, None, &[]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "param {param}: {body}");
        assert!(
            body.contains(&format!("unknown field `{param}`")),
            "the rejection must name `{param}`, got: {body}"
        );
    }
}

// ---------------------------------------------------------------------------
// Rules 3 + 4: snapshot overwrite is wholesale; identical content is a no-op.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn snapshot_overwrite_replaces_the_endpoint_set_wholesale() {
    let ctx = setup().await;

    let (status, body) = provide(&ctx, "svc", "snapshot", &spec_two_endpoints("1.0.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["changes"]["inserts"], 2);

    // The dropped endpoint is served before the overwrite…
    let (status, _, _) = require(&ctx, "cons", "svc", "1.0.0", "/orders", "GET").await;
    assert_eq!(status, StatusCode::OK);

    // …then the same version is overwritten without it.
    let (status, body) = provide(&ctx, "svc", "snapshot", &spec_users_only("1.0.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["changes"]["inserts"], 0);
    assert_eq!(body["changes"]["updates"], 0);
    assert_eq!(body["changes"]["deletes"], 1);

    // Really gone: the version exists, the endpoint deliberately does not.
    let (status, _, body) = require(&ctx, "cons", "svc", "1.0.0", "/orders", "GET").await;
    assert_eq!(status, StatusCode::GONE, "got: {body}");
    let (status, _, _) = require(&ctx, "cons", "svc", "1.0.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn identical_content_reprovide_is_a_no_op_for_both_stabilities() {
    let ctx = setup().await;

    // Snapshot line.
    let yaml = spec_two_endpoints("1.0.0");
    provide(&ctx, "snap-svc", "snapshot", &yaml).await;
    let (status, body) = provide(&ctx, "snap-svc", "snapshot", &yaml).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["changes"]["inserts"], 0);
    assert_eq!(body["changes"]["updates"], 0);
    assert_eq!(body["changes"]["deletes"], 0);
    assert_eq!(body["stability"], "snapshot");

    // GA line: identical content is a no-op, not an immutability violation.
    let ga_yaml = spec_two_endpoints("2.0.0");
    provide(&ctx, "ga-svc", "ga", &ga_yaml).await;
    let (status, body) = provide(&ctx, "ga-svc", "ga", &ga_yaml).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["changes"]["inserts"], 0);
    assert_eq!(body["changes"]["updates"], 0);
    assert_eq!(body["changes"]["deletes"], 0);
    assert_eq!(body["stability"], "ga");
}

// ---------------------------------------------------------------------------
// Rule 5: GA immutability, with a machine-readable remedy.
// ---------------------------------------------------------------------------

/// san-1020: the level of a proposal is read against the highest GA of the
/// major, the version the proposal lands above. A build on 1.2.0 that lacks
/// what 1.5.0 added would break 1.5.0's Consumers at 1.6.0, so the proposal
/// is the next major, not a minor that runs into `breaking_without_major`.
#[tokio::test]
async fn a_proposal_is_classified_against_the_highest_ga_of_the_major() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_users_only("1.2.0")).await;
    let (status, _) = provide(&ctx, "svc", "ga", &spec_two_endpoints("1.5.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let reworded = spec_users_only("1.2.0").replace("description: OK", "description: Fine");
    let (status, body) = provide(&ctx, "svc", "ga", &reworded).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        body["error"].as_str().unwrap().contains("immutable"),
        "{body}"
    );
    assert_eq!(body["proposed_version"], "2.0.0");

    // Against the conflicting entry alone the change is cosmetic: without a
    // newer GA in the major the proposal is a minor above the highest.
    provide(&ctx, "solo", "ga", &spec_users_only("1.2.0")).await;
    let (_, body) = provide(&ctx, "solo", "ga", &reworded).await;
    assert_eq!(body["proposed_version"], "1.3.0");
}

#[tokio::test]
async fn ga_with_different_content_is_rejected_with_a_free_proposed_version() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    let (status, body) = provide(&ctx, "svc", "ga", &spec_two_endpoints_reworded("1.0.0")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let message = body["error"].as_str().unwrap();
    assert!(message.contains("immutable"), "got: {message}");
    // Compatible rewording → a minor above the highest of the major (san-1020).
    assert_eq!(body["proposed_version"], "1.1.0");
}

#[tokio::test]
async fn ga_whitespace_only_difference_names_the_cosmetic_cause() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    // Same document with an added comment: different bytes, identical
    // endpoint content — the refusal must say the difference may be cosmetic.
    let commented = format!("# a comment\n{}", spec_two_endpoints("1.0.0"));
    let (status, body) = provide(&ctx, "svc", "ga", &commented).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let message = body["error"].as_str().unwrap();
    assert!(message.contains("byte-for-byte"), "got: {message}");

    // A real content change keeps the plain forgot-to-bump diagnosis.
    let (_, body) = provide(&ctx, "svc", "ga", &spec_two_endpoints_reworded("1.0.0")).await;
    let message = body["error"].as_str().unwrap();
    assert!(!message.contains("byte-for-byte"), "got: {message}");
}

// ---------------------------------------------------------------------------
// Normalize on arrival (ADR-0008): line endings and a leading BOM never count
// as content.
// ---------------------------------------------------------------------------

#[cfg(test)]
async fn stored_content(ctx: &TestContext, producer: &str) -> (String, String) {
    let row: (String, String) = sqlx::query_as(
        "SELECT v.content, v.content_hash FROM spec_versions v \
         JOIN services s ON s.id = v.service_id WHERE s.name = ?",
    )
    .bind(producer)
    .fetch_one(&ctx.pool)
    .await
    .unwrap();
    row
}

#[tokio::test]
async fn crlf_reprovide_of_an_lf_ga_is_a_no_op() {
    let ctx = setup().await;
    let lf = spec_two_endpoints("1.0.0");
    let (status, first) = provide(&ctx, "svc", "ga", &lf).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {first}");

    let crlf = format!("\u{feff}{}", lf.replace('\n', "\r\n"));
    let (status, body) = provide(&ctx, "svc", "ga", &crlf).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["changes"]["inserts"], 0);
    assert_eq!(body["changes"]["updates"], 0);
    assert_eq!(body["changes"]["deletes"], 0);
    assert_eq!(body["content_hash"], first["content_hash"]);

    // A lone-CR (classic Mac) upload is the same document too.
    let (status, body) = provide(&ctx, "svc", "ga", &lf.replace('\n', "\r")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["content_hash"], first["content_hash"]);

    let (content, hash) = stored_content(&ctx, "svc").await;
    assert_eq!(content, lf);
    assert_eq!(Value::String(hash), first["content_hash"]);
}

#[tokio::test]
async fn bom_and_crlf_spec_is_accepted_and_stored_normalized() {
    let ctx = setup().await;
    let lf = spec_two_endpoints("1.0.0");
    let windows = format!("\u{feff}{}", lf.replace('\n', "\r\n"));
    let (status, body) = provide(&ctx, "win-svc", "snapshot", &windows).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["version"], "1.0.0");
    assert_eq!(body["changes"]["inserts"], 2);

    let (content, hash) = stored_content(&ctx, "win-svc").await;
    assert_eq!(content, lf);

    // The hash is the one an LF upload of the same document gets.
    let (_, lf_body) = provide(&ctx, "lf-svc", "snapshot", &lf).await;
    assert_eq!(Value::String(hash), lf_body["content_hash"]);
}

#[tokio::test]
async fn proto_crlf_splits_without_cr_in_snippets() {
    let ctx = setup().await;
    let proto = "syntax = \"proto3\";\n// sanshain-version: 1.0.0\npackage demo;\n\nmessage Req {\n  string id = 1;\n}\n\nservice Users {\n  rpc Get (Req) returns (Req);\n  rpc List (Req) returns (Req);\n}\n";
    let crlf = proto.replace('\n', "\r\n");
    let payload = json!({
        "producername": "grpc-svc",
        "proto_content": crlf,
        "stability": "snapshot",
    });
    let (status, _, body) = send(&ctx, "POST", "/provide/grpc", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(as_json(&body)["changes"]["inserts"], 2);

    let snippets: Vec<String> = sqlx::query_scalar("SELECT yaml_content FROM endpoints")
        .fetch_all(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(snippets.len(), 2);
    for snippet in &snippets {
        assert!(!snippet.contains('\r'), "CR in snippet: {snippet:?}");
        assert!(snippet.contains("message Req {\n  string id = 1;\n}"));
    }
    let (content, _) = stored_content(&ctx, "grpc-svc").await;
    assert_eq!(content, proto);
}

#[cfg(test)]
fn raw_sha256(text: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("sha256:{}", hex::encode(Sha256::digest(text.as_bytes())))
}

#[cfg(test)]
const LEGACY_PROTO: &str = "syntax = \"proto3\";\n// sanshain-version: 1.0.0\npackage demo;\n\nmessage Req {\n  string id = 1;\n}\n\nservice Users {\n  rpc Get (Req) returns (Req);\n  rpc List (Req) returns (Req);\n}\n";

/// Seed one version-line entry the way a pre-normalization release stored
/// it: the raw submitted bytes, their raw hash, and the snippets the
/// splitter cut from those raw bytes.
#[cfg(test)]
async fn seed_legacy_version(
    pool: &sqlx::SqlitePool,
    service: &str,
    api_type: &str,
    raw: &str,
    snippets: &[(String, String)],
) {
    let sid: i64 = sqlx::query_scalar("INSERT INTO services (name) VALUES (?) RETURNING id")
        .bind(service)
        .fetch_one(pool)
        .await
        .unwrap();
    let vid: i64 = sqlx::query_scalar(
        "INSERT INTO spec_versions (service_id, api_type, major, minor, patch, stability, \
         content, content_hash, provided_by, created_at, updated_at) \
         VALUES (?, ?, 1, 0, 0, 'ga', ?, ?, 'alice', '2026-01-01T00:00:00Z', \
         '2026-01-02T00:00:00Z') RETURNING id",
    )
    .bind(sid)
    .bind(api_type)
    .bind(raw)
    .bind(raw_sha256(raw))
    .fetch_one(pool)
    .await
    .unwrap();
    for (path, snippet) in snippets {
        sqlx::query(
            "INSERT INTO endpoints (spec_version_id, api_type, path, normalized_path, method, \
             yaml_content) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(vid)
        .bind(api_type)
        .bind(path)
        .bind(path)
        .bind(if api_type == "openapi" { "GET" } else { "Get" })
        .bind(snippet)
        .execute(pool)
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn stored_crlf_and_bom_text_is_normalized_once() {
    let pool = migrated_pool().await;
    let repo = SqliteSpecRepository::new(pool.clone());

    // An OpenAPI GA stored from a Windows checkout (its snippets were always
    // re-serialized, so LF) and a proto GA with a BOM whose raw-sliced
    // snippets carry the BOM and CRs.
    let openapi_lf = spec_two_endpoints("1.0.0");
    let openapi_crlf = openapi_lf.replace('\n', "\r\n");
    seed_legacy_version(
        &pool,
        "legacy-rest",
        "openapi",
        &openapi_crlf,
        &[("/users".to_string(), "get: {}\n".to_string())],
    )
    .await;
    let proto_raw = format!("\u{feff}{}", LEGACY_PROTO.replace('\n', "\r\n"));
    let legacy_snippets = sanshain_service::proto::split_proto(&proto_raw).unwrap();
    assert!(legacy_snippets[0].content.contains('\r'));
    let first = legacy_snippets[0].content.clone();
    seed_legacy_version(
        &pool,
        "legacy-grpc",
        "proto",
        &proto_raw,
        &[("Users".to_string(), first)],
    )
    .await;
    sqlx::query(
        "INSERT INTO channel_message_contracts (channel, message_name, owner_service_id, \
         payload_yaml) VALUES ('orders', 'Created', 1, 'type: object\r\n')",
    )
    .execute(&pool)
    .await
    .unwrap();

    let summary = services::normalize_stored_spec_text(&repo).await.unwrap();
    assert_eq!(summary.versions, 2);
    assert_eq!(summary.endpoints, 1);
    assert_eq!(summary.contracts, 1);
    assert!(!summary.already_done);

    // Bytes are LF, hashes are those of the LF text, attribution and
    // timestamps are untouched.
    type Row = (String, String, String, String, String);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.name, v.content, v.content_hash, v.provided_by, v.updated_at \
         FROM spec_versions v JOIN services s ON s.id = v.service_id ORDER BY s.name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    let expected = [
        ("legacy-grpc", LEGACY_PROTO),
        ("legacy-rest", openapi_lf.as_str()),
    ];
    for ((name, content, hash, by, updated), (want_name, want)) in rows.iter().zip(expected) {
        assert_eq!(name, want_name);
        assert_eq!(content, want);
        assert_eq!(hash, &raw_sha256(want));
        assert_eq!(by, "alice");
        assert_eq!(updated, "2026-01-02T00:00:00Z");
    }
    let texts: Vec<String> = sqlx::query_scalar(
        "SELECT yaml_content FROM endpoints UNION ALL SELECT payload_yaml FROM channel_message_contracts",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    for text in &texts {
        assert!(
            !text.contains('\r') && !text.contains('\u{feff}'),
            "{text:?}"
        );
    }
    // The rewritten proto snippet is exactly what splitting the LF text gives.
    let fresh = sanshain_service::proto::split_proto(LEGACY_PROTO).unwrap();
    assert!(texts.contains(&fresh[0].content), "{texts:?}");
    assert!(texts.contains(&"type: object\n".to_string()));

    // Recorded: a second start does nothing.
    let again = services::normalize_stored_spec_text(&repo).await.unwrap();
    assert!(again.already_done);
    assert_eq!(again.versions, 0);

    // A following provide of the same document — LF or CRLF — is the no-op,
    // and reports the hash a fresh provide of the LF text gets.
    let ctx = setup_on(pool).await;
    let (status, body) = provide(&ctx, "legacy-rest", "ga", &openapi_crlf).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["changes"]["updates"], 0);
    assert_eq!(body["content_hash"], Value::String(raw_sha256(&openapi_lf)));
    let (_, fresh_body) = provide(&ctx, "fresh-rest", "ga", &openapi_lf).await;
    assert_eq!(fresh_body["content_hash"], body["content_hash"]);

    let payload = json!({
        "producername": "legacy-grpc",
        "proto_content": LEGACY_PROTO,
        "stability": "ga",
    });
    let (status, _, body) = send(&ctx, "POST", "/provide/grpc", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(
        as_json(&body)["content_hash"],
        Value::String(raw_sha256(LEGACY_PROTO))
    );
}

#[tokio::test]
async fn snapshot_for_a_ga_number_is_rejected_forever() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    let (status, body) = provide(
        &ctx,
        "svc",
        "snapshot",
        &spec_two_endpoints_reworded("1.0.0"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let message = body["error"].as_str().unwrap();
    assert!(
        message.contains("can never carry a snapshot again"),
        "got: {message}"
    );
    assert_eq!(body["proposed_version"], "1.1.0");
}

// ---------------------------------------------------------------------------
// Rule 6: promotion flips the stability in place.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn promotion_flips_snapshot_to_ga_preserving_created_at() {
    let ctx = setup().await;
    let yaml = spec_two_endpoints("1.0.0");
    provide(&ctx, "svc", "snapshot", &yaml).await;

    let (_, _, body) = send(&ctx, "GET", "/producers/svc/versions", None, &[]).await;
    let listing = as_json(&body);
    assert_eq!(listing.as_array().unwrap().len(), 1);
    assert_eq!(listing[0]["stability"], "snapshot");
    let created_at = listing[0]["created_at"].as_str().unwrap().to_string();

    // Promote with the *same* content — the normal release flow.
    let (status, body) = provide(&ctx, "svc", "ga", &yaml).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["stability"], "ga");
    assert_eq!(body["version"], "1.0.0");

    let (_, _, body) = send(&ctx, "GET", "/producers/svc/versions", None, &[]).await;
    let listing = as_json(&body);
    assert_eq!(
        listing.as_array().unwrap().len(),
        1,
        "promotion must not add a second entry: {listing}"
    );
    assert_eq!(listing[0]["version"], "1.0.0");
    assert_eq!(listing[0]["stability"], "ga");
    assert_eq!(
        listing[0]["created_at"].as_str().unwrap(),
        created_at,
        "promotion keeps the row's identity"
    );
}

#[tokio::test]
async fn promotion_with_different_content_also_flips_in_place() {
    let ctx = setup().await;
    provide(&ctx, "svc", "snapshot", &spec_two_endpoints("1.0.0")).await;

    let (status, body) = provide(&ctx, "svc", "ga", &spec_two_endpoints_reworded("1.0.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["stability"], "ga");
    assert_eq!(body["changes"]["updates"], 2);

    let (_, _, body) = send(&ctx, "GET", "/producers/svc/versions", None, &[]).await;
    let listing = as_json(&body);
    assert_eq!(listing.as_array().unwrap().len(), 1);
    assert_eq!(listing[0]["stability"], "ga");
}

// ---------------------------------------------------------------------------
// Rule 7: mislabel check — a GA that is breaking without a major bump lies.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn ga_breaking_without_major_bump_is_rejected_with_major_proposal() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    // 1.1.0 removes /orders — breaking, inside the same major: rejected.
    let (status, body) = provide(&ctx, "svc", "ga", &spec_users_only("1.1.0")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let message = body["error"].as_str().unwrap();
    assert!(message.contains("breaking"), "got: {message}");
    assert!(
        message.contains("1.0.0"),
        "must name the GA baseline: {message}"
    );
    assert_eq!(body["proposed_version"], "2.0.0");

    // The same content honestly labeled as the next major: accepted.
    let (status, body) = provide(&ctx, "svc", "ga", &spec_users_only("2.0.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["version"], "2.0.0");
    assert_eq!(body["stability"], "ga");
}

#[tokio::test]
async fn ga_new_required_query_parameter_without_major_bump_is_rejected() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    // Every endpoint stays, but GET /users now demands `?limit=`: a Consumer
    // built against 1.0.0 stops working, so 1.1.0 is a lie.
    let with_required_param = spec_two_endpoints("1.1.0").replace(
        "  /users:\n    get:\n",
        "  /users:\n    get:\n      parameters:\n        - name: limit\n          in: query\n          required: true\n          schema:\n            type: integer\n",
    );
    let (status, body) = provide(&ctx, "svc", "ga", &with_required_param).await;
    assert_eq!(status, StatusCode::CONFLICT, "got: {body}");
    let message = body["error"].as_str().unwrap();
    assert!(
        message.contains("Required parameter 'limit' (query) was added to GET /users"),
        "got: {message}"
    );
    assert_eq!(body["proposed_version"], "2.0.0");
}

#[tokio::test]
async fn a_snapshot_breaking_the_ga_below_is_rejected_with_a_major_proposal() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    // The content a GA 1.1.0 is refused for is refused as a snapshot too
    // (san-1060): nothing is stored, and the next major is proposed.
    let (status, body) = provide(&ctx, "svc", "snapshot", &spec_users_only("1.1.0")).await;
    assert_eq!(status, StatusCode::CONFLICT, "got: {body}");
    let message = body["error"].as_str().unwrap();
    assert!(
        message.contains("breaking relative to GA 1.0.0"),
        "got: {message}"
    );
    assert_eq!(body["proposed_version"], "2.0.0");
    assert_eq!(
        body["rule"], "breaking_without_major",
        "the 409 names its rule"
    );
    let (_, _, listing) = send(&ctx, "GET", "/producers/svc/versions", None, &[]).await;
    assert_eq!(as_json(&listing).as_array().unwrap().len(), 1);

    // As the next major the snapshot is accepted.
    let (status, body) = provide(&ctx, "svc", "snapshot", &spec_users_only("2.0.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["stability"], "snapshot");
}

#[tokio::test]
async fn a_snapshot_without_a_ga_below_is_not_compat_checked() {
    let ctx = setup().await;
    provide(&ctx, "svc", "snapshot", &spec_two_endpoints("1.0.0")).await;

    // Nothing released yet: the owner may reshape 1.1.0 freely.
    let (status, body) = provide(&ctx, "svc", "snapshot", &spec_users_only("1.1.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(body["stability"], "snapshot");
}

// ---------------------------------------------------------------------------
// Rule 8: resolution — exact pins, definitive failures, named answers.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn require_serves_exactly_the_pinned_version_with_resolution_headers() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;
    provide(
        &ctx,
        "svc",
        "snapshot",
        &spec_two_endpoints_reworded("1.1.0"),
    )
    .await;

    // Pin the GA.
    let (status, headers, body) = require(&ctx, "cons", "svc", "1.0.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("X-Sanshain-Resolution").unwrap(), "served");
    assert_eq!(headers.get("X-Sanshain-Version").unwrap(), "1.0.0");
    assert_eq!(headers.get("X-Sanshain-Stability").unwrap(), "ga");
    assert!(body.contains("description: OK"), "got: {body}");

    // Pin the snapshot: its (reworded) content, not the GA's.
    let (status, headers, body) = require(&ctx, "cons", "svc", "1.1.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("X-Sanshain-Resolution").unwrap(), "served");
    assert_eq!(headers.get("X-Sanshain-Version").unwrap(), "1.1.0");
    assert_eq!(headers.get("X-Sanshain-Stability").unwrap(), "snapshot");
    assert!(body.contains("description: Fine"), "got: {body}");
}

#[tokio::test]
async fn unknown_pinned_version_fails_immediately_as_a_configuration_error() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    let started = std::time::Instant::now();
    let (status, _, body) = require(&ctx, "cons", "svc", "9.9.9", "/users", "GET").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        body.contains("configuration error"),
        "a missing pin is a config error, got: {body}"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "nothing waits for a missing version to appear"
    );

    // An unknown producer is equally a 404.
    let (status, _, _) = require(&ctx, "cons", "nobody", "1.0.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn endpoint_absent_from_an_existing_version_is_gone() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_users_only("1.0.0")).await;

    let (status, _, body) = require(&ctx, "cons", "svc", "1.0.0", "/orders", "GET").await;
    assert_eq!(status, StatusCode::GONE);
    assert!(body.contains("does not include"), "got: {body}");
    assert!(
        body.contains("1.0.0"),
        "the answer names the version: {body}"
    );
}

#[tokio::test]
async fn require_etag_round_trip_yields_304() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_users_only("1.0.0")).await;

    let (status, headers, _) = require(&ctx, "cons", "svc", "1.0.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);
    let etag = headers.get("ETag").unwrap().to_str().unwrap().to_string();

    let uri = "/require?consumername=cons&producername=svc&version=1.0.0&path=/users&method=GET";
    let (status, _, body) = send(&ctx, "GET", uri, None, &[("If-None-Match", etag.as_str())]).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty(), "a 304 carries no body, got: {body}");
}

// ---------------------------------------------------------------------------
// Rule 9: require-bundle.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn require_bundle_serves_all_present_endpoints_merged() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    let payload = json!({
        "consumername": "cons",
        "producername": "svc",
        "version": "1.0.0",
        "endpoints": [
            {"path": "/users", "method": "GET"},
            {"path": "/orders", "method": "GET"},
        ],
    });
    let (status, headers, body) = send(&ctx, "POST", "/require-bundle", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(headers.get("X-Sanshain-Resolution").unwrap(), "served");
    assert_eq!(headers.get("X-Sanshain-Version").unwrap(), "1.0.0");
    assert_eq!(headers.get("X-Sanshain-Stability").unwrap(), "ga");
    assert!(body.contains("/users"), "merged yaml has both: {body}");
    assert!(body.contains("/orders"), "merged yaml has both: {body}");
}

#[tokio::test]
async fn require_bundle_with_any_missing_endpoint_is_gone_listing_them() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_users_only("1.0.0")).await;

    let payload = json!({
        "consumername": "cons",
        "producername": "svc",
        "version": "1.0.0",
        "endpoints": [
            {"path": "/users", "method": "GET"},
            {"path": "/orders", "method": "GET"},
        ],
    });
    let (status, _, body) = send(&ctx, "POST", "/require-bundle", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::GONE, "got: {body}");
    assert!(
        body.contains("GET /orders"),
        "the missing endpoints are listed: {body}"
    );
}

#[tokio::test]
async fn require_bundle_with_unknown_version_is_not_found() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    let payload = json!({
        "consumername": "cons",
        "producername": "svc",
        "version": "3.0.0",
        "endpoints": [{"path": "/users", "method": "GET"}],
    });
    let (status, _, body) = send(&ctx, "POST", "/require-bundle", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "got: {body}");
}

// ---------------------------------------------------------------------------
// Rule 10: dependencies are recorded only on success.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn failed_requires_record_no_dependency_successful_ones_do() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_users_only("1.0.0")).await;

    // Unknown version: 404, no edge.
    let (status, _, _) = require(&ctx, "cons", "svc", "5.0.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Existing version, absent endpoint: 410, no edge.
    let (status, _, _) = require(&ctx, "cons", "svc", "1.0.0", "/orders", "GET").await;
    assert_eq!(status, StatusCode::GONE);

    let (_, _, body) = send(&ctx, "GET", "/report", None, &[]).await;
    let report = as_json(&body);
    assert_eq!(
        report["dependency_graph"].as_array().unwrap().len(),
        0,
        "failed requires must not create graph entities: {report}"
    );

    // Success: exactly one edge, carrying version and stability.
    let (status, _, _) = require(&ctx, "cons", "svc", "1.0.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);

    let (_, _, body) = send(&ctx, "GET", "/report", None, &[]).await;
    let report = as_json(&body);
    let graph = report["dependency_graph"].as_array().unwrap();
    assert_eq!(graph.len(), 1, "got: {report}");
    assert_eq!(graph[0]["client"], "cons");
    assert_eq!(graph[0]["service"], "svc");
    assert_eq!(graph[0]["version"], "1.0.0");
    assert_eq!(graph[0]["stability"], "ga");
    assert_eq!(graph[0]["path"], "/users");
    assert_eq!(graph[0]["method"], "GET");
}

// ---------------------------------------------------------------------------
// Rule 11: the version-line listing.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn producer_versions_lists_lines_and_filters_by_api_type() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;
    provide(
        &ctx,
        "svc",
        "snapshot",
        &spec_two_endpoints_reworded("1.1.0"),
    )
    .await;
    let proto = "// sanshain-version: 0.1.0\nsyntax = \"proto3\";\nmessage Req {}\nmessage Res {}\nservice Svc { rpc Do (Req) returns (Res); }\n";
    let payload = json!({
        "producername": "svc",
        "proto_content": proto,
        "stability": "snapshot",
    });
    let (status, _, _) = send(&ctx, "POST", "/provide/grpc", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let (status, _, body) = send(&ctx, "GET", "/producers/svc/versions", None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    let listing = as_json(&body);
    let entries = listing.as_array().unwrap();
    assert_eq!(entries.len(), 3, "got: {listing}");

    let openapi: Vec<&Value> = entries
        .iter()
        .filter(|e| e["api_type"] == "openapi")
        .collect();
    assert_eq!(openapi.len(), 2);
    assert_eq!(openapi[0]["version"], "1.1.0", "newest first: {listing}");
    assert_eq!(openapi[0]["stability"], "snapshot");
    assert_eq!(openapi[0]["endpoint_count"], 2);
    assert_eq!(openapi[1]["version"], "1.0.0");
    assert_eq!(openapi[1]["stability"], "ga");

    // API-type filter.
    let (status, _, body) = send(
        &ctx,
        "GET",
        "/producers/svc/versions?api_type=proto",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let listing = as_json(&body);
    let entries = listing.as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["api_type"], "proto");
    assert_eq!(entries[0]["version"], "0.1.0");
    assert_eq!(entries[0]["endpoint_count"], 1);

    // Unknown producer.
    let (status, _, _) = send(&ctx, "GET", "/producers/ghost/versions", None, &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// Rule 13: use-based snapshot expiry via the admin trigger.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn snapshot_cleanup_removes_only_unused_snapshots() {
    let ctx = setup().await;
    provide(&ctx, "svc", "snapshot", &spec_users_only("0.1.0")).await;
    provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;

    let (status, _, _) = send(
        &ctx,
        "POST",
        "/admin/settings/snapshot-max-age",
        Some(json!({"days": 1})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Backdate both entries beyond the cutoff — only the snapshot may die.
    sqlx::query(
        "UPDATE spec_versions SET updated_at = '2020-01-01T00:00:00Z', last_required_at = NULL",
    )
    .execute(&ctx.pool)
    .await
    .unwrap();

    let (status, _, body) = send(&ctx, "POST", "/admin/cleanup/snapshots", None, &[]).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(as_json(&body)["deleted"], 1);

    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT major || '.' || minor || '.' || patch, stability, api_type FROM spec_versions",
    )
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![("1.0.0".to_string(), "ga".to_string(), "openapi".to_string())],
        "GA is never age-culled"
    );
}

#[tokio::test]
async fn a_recently_required_snapshot_survives_cleanup() {
    let ctx = setup().await;
    provide(&ctx, "svc", "snapshot", &spec_users_only("0.1.0")).await;

    let (status, _, _) = send(
        &ctx,
        "POST",
        "/admin/settings/snapshot-max-age",
        Some(json!({"days": 1})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Old provide, but a fresh require: use-based expiry counts both.
    sqlx::query("UPDATE spec_versions SET updated_at = '2020-01-01T00:00:00Z'")
        .execute(&ctx.pool)
        .await
        .unwrap();
    let (status, _, _) = require(&ctx, "cons", "svc", "0.1.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, body) = send(&ctx, "POST", "/admin/cleanup/snapshots", None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(as_json(&body)["deleted"], 0, "got: {body}");

    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM spec_versions")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(count.0, 1, "the required snapshot survives");
}

// ---------------------------------------------------------------------------
// The free validator: public, stateless, always a 200 verdict.
// ---------------------------------------------------------------------------

/// Send to /validate with NO auth and NO CSRF token — the endpoint is public.
#[cfg(test)]
async fn send_anonymous_validate(ctx: &TestContext, body: Value) -> (StatusCode, String) {
    let request = Request::builder()
        .method("POST")
        .uri("/validate")
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn validator_is_public_and_previews_the_split() {
    let ctx = setup().await;
    let (status, body) = send_anonymous_validate(
        &ctx,
        serde_json::json!({
            "api_type": "openapi",
            "content": "openapi: 3.0.3\ninfo:\n  title: T\n  version: 1.2.0\npaths:\n  /users:\n    get:\n      responses:\n        '200':\n          description: OK\n  /orders:\n    post:\n      responses:\n        '201':\n          description: Created\n",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let verdict = as_json(&body);
    assert_eq!(verdict["valid"], true);
    assert_eq!(verdict["version"], "1.2.0");
    assert_eq!(verdict["endpoint_count"], 2);
    let endpoints: Vec<String> = verdict["endpoints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert!(
        endpoints.contains(&"GET /users".to_string()),
        "{endpoints:?}"
    );
    assert!(
        endpoints.contains(&"POST /orders".to_string()),
        "{endpoints:?}"
    );
}

#[tokio::test]
async fn validator_reports_version_errors_with_the_split_preview() {
    let ctx = setup().await;
    let (status, body) = send_anonymous_validate(
        &ctx,
        serde_json::json!({
            "api_type": "openapi",
            "content": "openapi: 3.0.3\ninfo:\n  title: T\n  version: 1.2.0-SNAPSHOT\npaths:\n  /users:\n    get:\n      responses:\n        '200':\n          description: OK\n",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "verdicts are 200, got: {body}");
    let verdict = as_json(&body);
    assert_eq!(verdict["valid"], false);
    let error = verdict["error"].as_str().unwrap();
    assert!(
        error.contains("stability"),
        "the -SNAPSHOT hint must point at the stability flag: {error}"
    );
    // The document itself parses, so the preview still renders.
    assert_eq!(verdict["endpoint_count"], 1);
}

#[tokio::test]
async fn validator_names_the_missing_proto_marker() {
    let ctx = setup().await;
    let (status, body) = send_anonymous_validate(
        &ctx,
        serde_json::json!({
            "api_type": "proto",
            "content": "syntax = \"proto3\";\npackage a.b;\nservice S {\n  rpc Do (In) returns (Out);\n}\nmessage In {}\nmessage Out {}\n",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let verdict = as_json(&body);
    assert_eq!(verdict["valid"], false);
    assert!(
        verdict["error"]
            .as_str()
            .unwrap()
            .contains("// sanshain-version: MAJOR.MINOR.PATCH"),
        "got: {body}"
    );
    assert_eq!(verdict["endpoints"][0], "Do S");
}

#[tokio::test]
async fn validator_rejects_unknown_shapes_but_stores_nothing() {
    let ctx = setup().await;
    let (status, _) = send_anonymous_validate(
        &ctx,
        serde_json::json!({ "api_type": "soap", "content": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // A valid validation stores nothing: no producer appears.
    let (_, body) = send_anonymous_validate(
        &ctx,
        serde_json::json!({
            "api_type": "openapi",
            "content": "openapi: 3.0.3\ninfo:\n  title: T\n  version: 9.9.9\npaths: {}\n",
        }),
    )
    .await;
    assert_eq!(as_json(&body)["valid"], true);
    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM spec_versions WHERE major = 9")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(count.0, 0, "validation must never persist anything");
}

// ---------------------------------------------------------------------------
// The origin of a version: what the providing build said about why.
// ---------------------------------------------------------------------------

#[cfg(test)]
async fn provide_with(
    ctx: &TestContext,
    token: &str,
    yaml: &str,
    extra: Value,
) -> (StatusCode, Value) {
    let mut payload = json!({"producername": "svc", "openapi_yaml": yaml, "stability": "snapshot"});
    for (k, v) in extra.as_object().unwrap() {
        payload[k] = v.clone();
    }
    let request = Request::builder()
        .method("POST")
        .uri("/provide")
        .header("Authorization", format!("Bearer {}", token))
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&payload).unwrap()))
        .unwrap();
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, as_json(&String::from_utf8_lossy(&bytes)))
}

#[cfg(test)]
async fn origin_of(ctx: &TestContext, version: &str) -> Value {
    let (status, _, body) = send(ctx, "GET", "/admin/producers/svc/versions", None, &[]).await;
    if status == StatusCode::NOT_FOUND {
        return Value::Null;
    }
    assert_eq!(status, StatusCode::OK, "{body}");
    as_json(&body)
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["version"] == version)
        .map(|v| v["origin"].clone())
        .unwrap_or(Value::Null)
}

#[tokio::test]
async fn the_latest_provide_sets_the_origin_and_a_no_op_only_fills_an_empty_one() {
    let ctx = setup().await;
    let erin = seeded_token(&ctx, "erin", &[]).await;
    let ci = seeded_token(&ctx, "ci", &[]).await;
    let empty = json!({"build_url": null, "change_url": null, "tickets": [], "note": null, "trunk_build": false, "git_branch": null, "git_target_branch": null});

    // A laptop build says nothing.
    let (status, _) = provide_with(&ctx, &erin, &spec_two_endpoints("1.3.0"), json!({})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(origin_of(&ctx, "1.3.0").await, empty);

    // CI rebuilds the same bytes with references: the no-op fills them in.
    let ci_origin = json!({
        "build_url": "https://ci.acme.corp/job/svc/42 ",
        "change_url": "https://github.com/acme/svc/pull/7",
        "tickets": ["ORD-7", " ORD-7", "ORD-9"],
        "note": "  Adds the   users endpoint.\n",
    });
    let (status, body) = provide_with(&ctx, &ci, &spec_two_endpoints("1.3.0"), ci_origin).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["changes"]["inserts"], 0);
    assert_eq!(
        origin_of(&ctx, "1.3.0").await,
        json!({
            "build_url": "https://ci.acme.corp/job/svc/42",
            "change_url": "https://github.com/acme/svc/pull/7",
            "tickets": ["ORD-7", "ORD-9"],
            "note": "Adds the users endpoint.",
            "trunk_build": false,
            "git_branch": null,
            "git_target_branch": null,
        })
    );
    // Another no-op with other references changes nothing: filled is filled.
    let (status, _) = provide_with(
        &ctx,
        &ci,
        &spec_two_endpoints("1.3.0"),
        json!({"note": "Rebuilt on a Sunday"}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        origin_of(&ctx, "1.3.0").await["note"],
        "Adds the users endpoint."
    );

    // A real write by the owner replaces the origin, an empty one included.
    let (status, _) = provide_with(
        &ctx,
        &erin,
        &spec_two_endpoints_reworded("1.3.0"),
        json!({"note": "Reworded"}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(origin_of(&ctx, "1.3.0").await["note"], "Reworded");
    assert!(origin_of(&ctx, "1.3.0").await["change_url"].is_null());
    let (status, _) = provide_with(&ctx, &erin, &spec_users_only("1.3.0"), json!({})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(origin_of(&ctx, "1.3.0").await, empty);

    // A dry run records nothing.
    let (status, _) = provide_with(
        &ctx,
        &erin,
        &spec_users_only("1.3.0"),
        json!({"dry_run": true, "note": "dry"}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(origin_of(&ctx, "1.3.0").await, empty);
}

#[tokio::test]
async fn an_origin_outside_its_bounds_is_refused_by_name_before_anything_is_stored() {
    let ctx = setup().await;
    let erin = seeded_token(&ctx, "erin", &[]).await;
    for (extra, expected) in [
        (
            json!({"build_url": "ftp://ci/x"}),
            "build_url must be an absolute http(s) URL",
        ),
        (
            json!({"change_url": "not a url"}),
            "change_url must be an absolute http(s) URL",
        ),
        (json!({"tickets": ["ORD 7"]}), "ticket 'ORD 7' is not an id"),
        (
            json!({"tickets": (0..21).map(|i| format!("T-{i}")).collect::<Vec<_>>()}),
            "at most 20 tickets",
        ),
        (
            json!({"note": "x".repeat(201)}),
            "note is longer than 200 characters",
        ),
    ] {
        let (status, body) = provide_with(&ctx, &erin, &spec_users_only("1.0.0"), extra).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        let error = body["error"].as_str().unwrap_or("");
        assert!(error.contains(expected), "{error}");
    }
    assert_eq!(
        origin_of(&ctx, "1.0.0").await,
        Value::Null,
        "nothing was stored"
    );
}

#[tokio::test]
async fn the_diff_and_the_blame_carry_the_origins_of_the_versions() {
    let ctx = setup().await;
    let erin = seeded_token(&ctx, "erin", &[]).await;
    provide_with(
        &ctx,
        &erin,
        &spec_users_only("1.0.0"),
        json!({"note": "First"}),
    )
    .await;
    provide_with(
        &ctx,
        &erin,
        &spec_two_endpoints("1.1.0"),
        json!({"change_url": "https://github.com/acme/svc/pull/9", "tickets": ["ORD-9"]}),
    )
    .await;
    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/producers/svc/diff?api_type=openapi&from=1.0.0&to=1.1.0&format=json",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let diff = as_json(&body);
    assert_eq!(diff["from_origin"]["note"], "First");
    assert_eq!(diff["to_origin"]["tickets"], json!(["ORD-9"]));
    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/producers/svc/blame?api_type=openapi&version=1.1.0",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let blocks = as_json(&body);
    let by_version = |v: &str| {
        blocks
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["version"] == v)
            .cloned()
            .unwrap()
    };
    assert_eq!(by_version("1.0.0")["origin"]["note"], "First");
    assert_eq!(
        by_version("1.1.0")["origin"]["change_url"],
        "https://github.com/acme/svc/pull/9"
    );
}

// ---------------------------------------------------------------------------
// Snapshot ownership: different bytes under a snapshot number come from the
// user who last provided it, or they are sent to the next free minor.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn another_user_cannot_change_a_snapshot_and_is_sent_to_the_next_free_minor() {
    let ctx = setup().await;
    let erin = seeded_token(&ctx, "erin", &[]).await;
    let other = seeded_token(&ctx, "other", &[]).await;

    let (status, _) = provide_as(
        &ctx,
        &erin,
        "svc",
        "snapshot",
        &spec_two_endpoints("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    // 1.4.0 is taken too, so the proposal skips to 1.5.0.
    let (status, _) = provide_as(
        &ctx,
        &other,
        "svc",
        "snapshot",
        &spec_users_only("1.4.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // The other developer moves to 1.3.0 with different content: refused.
    let (status, body) = provide_as(
        &ctx,
        &other,
        "svc",
        "snapshot",
        &spec_users_only("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let error = body["error"].as_str().unwrap_or("");
    assert!(error.contains("provided by 'erin'"), "{error}");
    assert!(error.contains("publish your work as 1.5.0"), "{error}");
    assert_eq!(body["proposed_version"], "1.5.0");
    // A dry run answers the same without recording anything.
    let (status, body) = provide_as(
        &ctx,
        &other,
        "svc",
        "snapshot",
        &spec_users_only("1.3.0"),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["proposed_version"], "1.5.0");

    // Axel's snapshot is untouched: its two endpoints still resolve.
    let (status, _, _) = require(&ctx, "client", "svc", "1.3.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);

    // Byte-identical content from anyone (CI rebuilding Axel's commit) is the
    // usual no-op; the owner may change their own snapshot freely.
    let (status, body) = provide_as(
        &ctx,
        &other,
        "svc",
        "snapshot",
        &spec_two_endpoints("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["changes"]["inserts"], 0);
    let (status, _) = provide_as(
        &ctx,
        &erin,
        "svc",
        "snapshot",
        &spec_two_endpoints_reworded("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, _) = provide_as(
        &ctx,
        &erin,
        "svc",
        "snapshot",
        &spec_users_only("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // The refusal is audited as a version rejection naming the rule's remedy.
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT username, details FROM audit_logs WHERE action = 'VERSION_REJECTED'",
    )
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "other");
    assert!(rows[0].1.contains("1.5.0"), "{}", rows[0].1);
}

#[tokio::test]
async fn deleted_versions_take_their_origin_with_them() {
    let ctx = setup().await;
    let erin = seeded_token(&ctx, "erin", &[]).await;
    for version in ["1.0.0", "1.1.0"] {
        let (status, _) = provide_with(
            &ctx,
            &erin,
            &spec_users_only(version),
            json!({"note": format!("why {version}")}),
        )
        .await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }
    let count = |pool: sqlx::SqlitePool| async move {
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM spec_version_origin")
            .fetch_one(&pool)
            .await
            .unwrap()
            .0
    };
    assert_eq!(count(ctx.pool.clone()).await, 2);
    // Expiry sweeps them (everything is older than a far-future cutoff).
    let repo = SqliteSpecRepository::new(ctx.pool.clone());
    assert_eq!(
        repo.delete_expired_snapshots("2999-01-01T00:00:00Z")
            .await
            .unwrap(),
        2
    );
    assert_eq!(count(ctx.pool.clone()).await, 0);
}

#[tokio::test]
async fn deleting_the_snapshot_frees_its_number_for_anyone() {
    let ctx = setup().await;
    let erin = seeded_token(&ctx, "erin", &[]).await;
    let other = seeded_token(&ctx, "other", &[]).await;
    let (status, _) = provide_as(
        &ctx,
        &erin,
        "svc",
        "snapshot",
        &spec_two_endpoints("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, _) = provide_as(
        &ctx,
        &other,
        "svc",
        "snapshot",
        &spec_users_only("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // The administrator's escape hatch, the same one as for GA.
    let repo = SqliteSpecRepository::new(ctx.pool.clone());
    let sid = repo.find_service("svc").await.unwrap().unwrap();
    let entry = repo
        .find_spec_version(sid, ApiType::OpenApi, "1.3.0".parse().unwrap())
        .await
        .unwrap()
        .unwrap();
    repo.delete_spec_version(entry.id).await.unwrap();

    let (status, body) = provide_as(
        &ctx,
        &other,
        "svc",
        "snapshot",
        &spec_users_only("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
}

#[tokio::test]
async fn a_releaser_still_promotes_another_users_snapshot_with_different_bytes() {
    let ctx = setup().await;
    let erin = seeded_token(&ctx, "erin", &[]).await;
    let ci = seeded_token(&ctx, "ci", &["releaser"]).await;
    let (status, _) = provide_as(
        &ctx,
        &erin,
        "svc",
        "snapshot",
        &spec_two_endpoints("1.3.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, body) = provide_as(&ctx, &ci, "svc", "ga", &spec_users_only("1.3.0"), false).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["promoted"], true);
}

// ---------------------------------------------------------------------------
// The GA gate (#27): releasing is a role.
// ---------------------------------------------------------------------------

/// A second seeded caller with the given roles, alongside the suite's
/// root/admin user.
#[cfg(test)]
async fn seeded_token(ctx: &TestContext, name: &str, roles: &[&str]) -> String {
    let repo = SqliteSpecRepository::new(ctx.pool.clone());
    let hash = services::hash_password("pw").unwrap();
    let user = repo.create_user(name, &hash, true).await.unwrap();
    for role in roles {
        repo.grant_user_role(user.id, role).await.unwrap();
    }
    repo.create_session(user.id, "2099-12-31T23:59:59")
        .await
        .unwrap()
        .token
}

#[cfg(test)]
async fn provide_as(
    ctx: &TestContext,
    token: &str,
    producer: &str,
    stability: &str,
    yaml: &str,
    dry_run: bool,
) -> (StatusCode, Value) {
    let payload = json!({
        "producername": producer,
        "openapi_yaml": yaml,
        "stability": stability,
        "dry_run": dry_run,
    });
    let request = Request::builder()
        .method("POST")
        .uri("/provide")
        .header("Authorization", format!("Bearer {}", token))
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&payload).unwrap()))
        .unwrap();
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, as_json(&String::from_utf8_lossy(&bytes)))
}

#[tokio::test]
async fn publishing_ga_requires_the_releaser_role() {
    let ctx = setup().await;
    let dev = seeded_token(&ctx, "dev", &[]).await;

    // Snapshots stay open to any authenticated caller.
    let (status, _) = provide_as(
        &ctx,
        &dev,
        "svc",
        "snapshot",
        &spec_users_only("1.0.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // GA is refused, instructively.
    let (status, body) =
        provide_as(&ctx, &dev, "svc", "ga", &spec_users_only("1.0.0"), false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let error = body["error"].as_str().expect("error message");
    assert!(
        error.contains("releaser"),
        "names the missing role: {error}"
    );
    assert!(error.contains("snapshot"), "names the alternative: {error}");

    // The real attempt is audited with the full context.
    let row: (String, String, String, String) = sqlx::query_as(
        "SELECT username, details, version, action_type FROM audit_logs WHERE action = 'VERSION_REJECTED'",
    )
    .fetch_one(&ctx.pool)
    .await
    .expect("the refusal must be audited");
    assert_eq!(row.0, "dev");
    assert!(row.1.contains("releaser"), "{}", row.1);
    assert_eq!(row.2, "1.0.0");
    assert_eq!(row.3, "REJECT");
}

#[tokio::test]
async fn a_releaser_publishes_and_promotes_ga() {
    let ctx = setup().await;
    let dev = seeded_token(&ctx, "dev", &[]).await;
    let ci = seeded_token(&ctx, "ci", &["releaser"]).await;

    // The developer iterates on a snapshot; CI releases the same content.
    let (status, _) = provide_as(
        &ctx,
        &dev,
        "svc",
        "snapshot",
        &spec_users_only("1.0.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, body) = provide_as(&ctx, &ci, "svc", "ga", &spec_users_only("1.0.0"), false).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["stability"], "ga");
    assert_eq!(body["promoted"], true);

    // A promotion attempt by the non-releaser is refused even though the
    // content is byte-identical (the idempotent-GA shape is gated too).
    let (status, _) = provide_as(&ctx, &dev, "svc", "ga", &spec_users_only("1.0.0"), false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A fresh GA under a new number also works for the releaser.
    let (status, body) = provide_as(&ctx, &ci, "svc", "ga", &spec_users_only("1.1.0"), false).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["promoted"], false);
}

#[tokio::test]
async fn a_ga_dry_run_without_the_role_is_refused_but_unaudited() {
    let ctx = setup().await;
    let dev = seeded_token(&ctx, "dev", &[]).await;

    let (status, body) = provide_as(&ctx, &dev, "svc", "ga", &spec_users_only("1.0.0"), true).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "preflight must see what the real push would get"
    );
    assert!(body["error"].as_str().unwrap_or("").contains("releaser"));

    let count: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM audit_logs WHERE action = 'VERSION_REJECTED'")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(count.0, 0, "a dry run records nothing");
}

#[tokio::test]
async fn an_unauthorized_ga_attempt_writes_nothing_at_all() {
    let ctx = setup().await;
    let dev = seeded_token(&ctx, "dev", &[]).await;

    let (status, _) = provide_as(
        &ctx,
        &dev,
        "brand-new",
        "ga",
        &spec_users_only("1.0.0"),
        false,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM services WHERE name = 'brand-new'")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(
        count.0, 0,
        "the refusal must come before the service is even created"
    );

    // And no telemetry either: the made-up name must not become an audit row
    // (or a Prometheus label) — that would let any authenticated caller mint
    // unbounded label cardinality out of thin air.
    let audits: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM audit_logs WHERE action = 'VERSION_REJECTED'")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(
        audits.0, 0,
        "unknown producers are refused without telemetry"
    );
}

#[tokio::test]
async fn a_malformed_ga_document_keeps_its_parse_error() {
    let ctx = setup().await;
    let dev = seeded_token(&ctx, "dev", &[]).await;

    let (status, _) = provide_as(&ctx, &dev, "svc", "ga", "not: [valid openapi", false).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a parse error wins over the role refusal"
    );
}

#[tokio::test]
async fn an_admin_releases_without_an_explicit_grant() {
    let ctx = setup().await;
    // The suite's own token belongs to root+admin.
    let (status, _, _) = send(
        &ctx,
        "POST",
        "/provide",
        Some(json!({
            "producername": "svc",
            "stability": "ga",
            "openapi_yaml": spec_users_only("1.0.0"),
        })),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
}

// ---------------------------------------------------------------------------
// VERSION_REJECTED: rejections are self-service but counted.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_version_rule_rejection_is_audited_as_version_rejected() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_users_only("1.0.0")).await;

    // Forgot-to-bump: same GA number, different content.
    let (status, _, _) = send(
        &ctx,
        "POST",
        "/provide",
        Some(serde_json::json!({
            "producername": "svc",
            "stability": "ga",
            "openapi_yaml": spec_users_only("1.0.0").replace("/users", "/changed"),
        })),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let row: (String, String, String, String) = sqlx::query_as(
        "SELECT username, details, version, action_type FROM audit_logs WHERE action = 'VERSION_REJECTED'",
    )
    .fetch_one(&ctx.pool)
    .await
    .expect("the rejection must be audited");
    assert_eq!(row.0, "root", "the audit names the authenticated Actor");
    assert!(
        row.1.contains("immutable"),
        "details carry the reason: {}",
        row.1
    );
    assert_eq!(row.2, "1.0.0");
    assert_eq!(
        row.3, "REJECT",
        "the timeline's Rejected filter must catch it"
    );
}

#[tokio::test]
async fn a_dry_run_rejection_is_previewed_but_not_audited() {
    let ctx = setup().await;
    provide(&ctx, "svc", "ga", &spec_users_only("1.0.0")).await;

    let (status, _, body) = send(
        &ctx,
        "POST",
        "/provide",
        Some(serde_json::json!({
            "producername": "svc",
            "stability": "ga",
            "dry_run": true,
            "openapi_yaml": spec_users_only("1.0.0").replace("/users", "/changed"),
        })),
        &[],
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "the preview still answers 409"
    );
    assert!(body.contains("proposed_version"));

    let count: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM audit_logs WHERE action = 'VERSION_REJECTED'")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(count.0, 0, "a dry run is a preview and records nothing");
}

// Jenkins deletes a branch build after the merge, so only the trunk build's
// link is worth showing. The trunk build after the merge provides the same
// bytes: it takes over the build link and keeps the branch build's PR and
// tickets.
#[tokio::test]
async fn the_trunk_build_after_the_merge_takes_over_the_build_link() {
    let ctx = setup().await;
    let ci = seeded_token(&ctx, "ci", &[]).await;
    let (status, body) = provide_with(
        &ctx,
        &ci,
        &spec_two_endpoints("1.4.0"),
        json!({
            "build_url": "https://ci.acme.corp/job/svc/PR-7/3",
            "change_url": "https://github.com/acme/svc/pull/7",
            "tickets": ["ORD-7"],
        }),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(origin_of(&ctx, "1.4.0").await["trunk_build"], false);

    let (status, body) = provide_with(
        &ctx,
        &ci,
        &spec_two_endpoints("1.4.0"),
        json!({
            "trunk": true,
            "build_url": "https://ci.acme.corp/job/svc/main/41",
            "change_url": "https://github.com/acme/svc/commit/abc",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let origin = origin_of(&ctx, "1.4.0").await;
    assert_eq!(origin["build_url"], "https://ci.acme.corp/job/svc/main/41");
    assert_eq!(origin["change_url"], "https://github.com/acme/svc/pull/7");
    assert_eq!(origin["tickets"], json!(["ORD-7"]));
    assert_eq!(origin["trunk_build"], true);
}

/// san-1029: the git branch a build names joins the origin; the version keeps
/// the branch it was born on, and the admin's naming patterns read its kind
/// and target whenever it is shown.
#[tokio::test]
async fn the_git_branch_joins_the_origin_and_the_naming_patterns_read_it() {
    let ctx = setup().await;
    let erin = seeded_token(&ctx, "erin", &[]).await;
    let ci = seeded_token(&ctx, "ci", &[]).await;

    // The 1.x field `branch` stays refused (provide_rejects_branch_era_fields_by_name);
    // the new ones are taken.
    let (status, body) = provide_with(
        &ctx,
        &erin,
        &spec_two_endpoints("1.3.0"),
        json!({"git_branch": " feature/master/login "}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let origin = origin_of(&ctx, "1.3.0").await;
    assert_eq!(origin["git_branch"], "feature/master/login");
    assert!(
        origin.get("branch_reading").is_none(),
        "no patterns, no reading: {origin}"
    );

    // The trunk build after the merge sends the same bytes from master: the
    // version keeps the branch it was born on.
    let (status, _) = provide_with(
        &ctx,
        &ci,
        &spec_two_endpoints("1.3.0"),
        json!({"git_branch": "master", "trunk": true, "build_url": "https://ci/main/1"}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        origin_of(&ctx, "1.3.0").await["git_branch"],
        "feature/master/login"
    );

    // The admin describes the naming; every version is read with it at once.
    let rules = json!({"patterns": [r"^(?<kind>feature|bugfix|hotfix)/(?<target>release/[^/]+|main|master)/"]});
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/settings/branch-rules",
        Some(rules.clone()),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        origin_of(&ctx, "1.3.0").await["branch_reading"],
        json!({"kind": "feature", "target": "master"})
    );
    let (status, _, body) = send(&ctx, "GET", "/admin/settings/branch-rules", None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(as_json(&body)["patterns"], rules["patterns"]);
    let (_, _, body) = send(&ctx, "GET", "/admin/instance-settings", None, &[]).await;
    assert_eq!(
        as_json(&body)["branch_rules"]["patterns"],
        rules["patterns"]
    );

    // A pull request build's target wins over the pattern's.
    let (status, _) = provide_with(
        &ctx,
        &erin,
        &spec_users_only("1.4.0"),
        json!({"git_branch": "bugfix/main/x", "git_target_branch": "release/2.1"}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        origin_of(&ctx, "1.4.0").await["branch_reading"],
        json!({"kind": "bugfix", "target": "release/2.1"})
    );

    // The test field reads unsaved patterns on the server.
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/settings/branch-rules/test",
        Some(json!({"patterns": [r"^(?<kind>release)/"], "branch": "release/2.6"})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        as_json(&body),
        json!({"reading": {"kind": "release", "target": null}, "maintenance": true})
    );

    // A bad pattern is refused by position and stores nothing.
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/settings/branch-rules",
        Some(json!({"patterns": ["^ok/(?<kind>x)", "("]})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("branch pattern 2"), "{body}");
    let (_, _, body) = send(&ctx, "GET", "/admin/settings/branch-rules", None, &[]).await;
    assert_eq!(as_json(&body)["patterns"], rules["patterns"]);

    // Branch names with whitespace are refused by name.
    let (status, body) = provide_with(
        &ctx,
        &erin,
        &spec_users_only("1.5.0"),
        json!({"git_branch": "feature x"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body.to_string()
            .contains("git_branch must not contain whitespace"),
        "{body}"
    );
}

/// san-1030: on a maintenance branch a refusal proposes a patch in the
/// refused MAJOR.MINOR, a side line of semver; elsewhere the san-1020 rule.
#[tokio::test]
async fn a_maintenance_branch_gets_a_patch_proposal_and_main_a_minor() {
    let ctx = setup().await;
    for version in ["2.6.0", "2.23.0"] {
        let (status, _) = provide(&ctx, "svc", "ga", &spec_two_endpoints(version)).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }
    let rules = json!({"patterns": [r"^(?<kind>feature|bugfix|hotfix)/(?<target>release/[^/]+|main|master)/", r"^(?<kind>release)/"]});
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/settings/branch-rules",
        Some(rules),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut hotfix = json!({
        "producername": "svc",
        "stability": "ga",
        "openapi_yaml": spec_two_endpoints_reworded("2.6.0"),
    });
    let proposal = |base: &Value, extra: Value| {
        let mut payload = base.clone();
        for (k, v) in extra.as_object().unwrap() {
            payload[k] = v.clone();
        }
        payload
    };
    for (extra, expected) in [
        (json!({"git_branch": "release/2.6"}), "2.6.1"),
        (json!({"git_branch": "hotfix/master/npe"}), "2.6.1"),
        (json!({"git_branch": "feature/master/login"}), "2.24.0"),
        (json!({"git_branch": "master"}), "2.24.0"),
        (json!({}), "2.24.0"),
    ] {
        let (status, _, body) = send(
            &ctx,
            "POST",
            "/provide",
            Some(proposal(&hotfix, extra.clone())),
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{extra}: {body}");
        assert_eq!(as_json(&body)["proposed_version"], expected, "{extra}");
    }
    // A breaking change on a side line still gets a new major.
    hotfix["openapi_yaml"] = json!(spec_users_only("2.6.0"));
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/provide",
        Some(proposal(&hotfix, json!({"git_branch": "release/2.6"}))),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(as_json(&body)["proposed_version"], "3.0.0");
    // The admin's own maintenance pattern counts too.
    let rules =
        json!({"patterns": [], "maintenance_kinds": [], "maintenance_pattern": "^support/"});
    let (status, _, _) = send(
        &ctx,
        "POST",
        "/admin/settings/branch-rules",
        Some(rules),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    hotfix["openapi_yaml"] = json!(spec_two_endpoints_reworded("2.6.0"));
    let (_, _, body) = send(
        &ctx,
        "POST",
        "/provide",
        Some(proposal(&hotfix, json!({"git_branch": "support/acme"}))),
        &[],
    )
    .await;
    assert_eq!(as_json(&body)["proposed_version"], "2.6.1");
    let (_, _, body) = send(
        &ctx,
        "POST",
        "/provide",
        Some(proposal(&hotfix, json!({"git_branch": "release/2.6"}))),
        &[],
    )
    .await;
    assert_eq!(
        as_json(&body)["proposed_version"],
        "2.24.0",
        "no kinds, no kind rule"
    );
}

/// san-1031: what each version changed, endpoint by endpoint, against the
/// highest GA below it; per Pin the newer versions on the Consumer's own
/// endpoints, and the newest free move on the page and the require answer.
#[tokio::test]
async fn versions_name_their_endpoint_changes_and_requires_get_free_moves() {
    let ctx = setup().await;
    for (stability, spec) in [
        ("ga", spec_two_endpoints("1.0.0")),
        ("ga", spec_two_endpoints_reworded("1.1.0")),
        ("ga", spec_users_only("2.0.0")),
        ("snapshot", spec_users_only("2.1.0")),
    ] {
        let (status, body) = provide(&ctx, "svc", stability, &spec).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    }

    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/producers/svc/endpoint-changes",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let changes = as_json(&body);
    let of = |version: &str| {
        changes
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["version"] == version)
            .cloned()
            .unwrap()
    };
    let paths = |list: &Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|e| e["path"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(of("1.0.0")["baseline"].is_null());
    assert_eq!(paths(&of("1.0.0")["added"]).len(), 2);
    assert_eq!(of("1.1.0")["baseline"], "1.0.0");
    assert_eq!(paths(&of("1.1.0")["changed"]).len(), 2, "reworded");
    assert_eq!(of("2.0.0")["baseline"], "1.1.0");
    assert_eq!(paths(&of("2.0.0")["removed"]), vec!["/orders"]);
    assert_eq!(of("2.1.0")["baseline"], "2.0.0");
    assert_eq!(paths(&of("2.1.0")["changed"]), Vec::<String>::new());
    let (status, _, _) = send(
        &ctx,
        "GET",
        "/admin/producers/nobody/endpoint-changes",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // `/users` keeps its shape up to 2.0.0 (the 2.1.0 snapshot does not count
    // for a GA Pin): the free move crosses the major.
    let (status, headers, _) = require(&ctx, "web", "svc", "1.0.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["x-sanshain-upgrade"], "2.0.0");
    // `/orders` is gone in 2.0.0: the newest free move is 1.1.0.
    let (_, headers, _) = require(&ctx, "app", "svc", "1.0.0", "/orders", "GET").await;
    assert_eq!(headers["x-sanshain-upgrade"], "1.1.0");
    // A Pin on the newest version has nowhere to go.
    let (_, headers, _) = require(&ctx, "top", "svc", "2.0.0", "/users", "GET").await;
    assert!(headers.get("x-sanshain-upgrade").is_none());
    // A snapshot Pin also counts newer snapshots.
    let (_, headers, _) = require(&ctx, "edge", "svc", "1.1.0", "/users", "GET").await;
    assert_eq!(headers["x-sanshain-upgrade"], "2.0.0");

    let (status, _, body) = send(&ctx, "GET", "/admin/consumers/app/moves", None, &[]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let moves = as_json(&body);
    assert_eq!(moves[0]["producer"], "svc");
    assert_eq!(moves[0]["proposal"]["version"], "1.1.0");
    let newer = moves[0]["newer"].as_array().unwrap();
    assert_eq!(newer.len(), 2);
    assert_eq!(newer[0]["version"], "1.1.0");
    assert_eq!(newer[0]["free"], true);
    assert_eq!(newer[0]["endpoints"][0]["change"], "unchanged");
    assert_eq!(newer[1]["version"], "2.0.0");
    assert_eq!(newer[1]["endpoints"][0]["change"], "removed");
}

/// san-1032: a trunk or tag require that sends the hash of the `requires`
/// section numbers it per Consumer; a plain require numbers nothing. The
/// Producer strip counts who pins each version in a scope.
#[tokio::test]
async fn require_sets_are_numbered_from_trunk_requires_and_strips_count_pins() {
    let ctx = setup().await;
    for spec in [spec_two_endpoints("1.0.0"), spec_two_endpoints("1.1.0")] {
        let (status, _) = provide(&ctx, "svc", "ga", &spec).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }
    let get = |uri: String| {
        let ctx = &ctx;
        async move {
            let (status, headers, body) = send(ctx, "GET", &uri, None, &[]).await;
            (status, headers, body)
        }
    };
    let req = |consumer: &str, version: &str, extra: &str| {
        format!(
            "/require?consumername={consumer}&producername=svc&version={version}&path=/users&method=GET{extra}"
        )
    };
    // Plain dev require with a hash: nothing numbered.
    let (status, _, _) = get(req("web", "1.0.0", "&requires_hash=aaa")).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = get("/admin/consumers/web/require-sets".to_string()).await;
    assert_eq!(as_json(&body), json!([]));
    // Trunk requires: the first hash is #1, a new one #2, an old one stays #1.
    get(req("web", "1.0.0", "&requires_hash=aaa&trunk=true")).await;
    get(req("web", "1.1.0", "&requires_hash=bbb&trunk=true")).await;
    get(req("web", "1.0.0", "&requires_hash=aaa&trunk=true")).await;
    let (status, _, body) = get("/admin/consumers/web/require-sets".to_string()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let sets = as_json(&body);
    assert_eq!(sets.as_array().unwrap().len(), 2);
    assert_eq!(sets[0]["number"], 1);
    assert_eq!(
        sets[0]["pins"],
        json!([{"producer": "svc", "api_type": "openapi", "version": "1.0.0"}])
    );
    assert_eq!(sets[1]["number"], 2);
    assert_eq!(sets[1]["pins"][0]["version"], "1.1.0");
    // A malformed hash is refused by name.
    let (status, _, body) = get(req("web", "1.0.0", "&requires_hash=not-ok&trunk=true")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("requires_hash"), "{body}");

    // The Producer strip: main counts trunk pins (web moved to 1.1.0 then
    // back to 1.0.0, its last trunk pin wins); dev counts all activity.
    get(req("app", "1.1.0", "")).await;
    let (status, _, body) = get("/admin/producers/svc/pinned-by?scope=main".to_string()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let bars = as_json(&body);
    let bar = |v: &str| {
        bars.as_array()
            .unwrap()
            .iter()
            .find(|b| b["version"] == v)
            .cloned()
            .unwrap()
    };
    assert_eq!(bar("1.0.0")["consumers"], json!(["web"]));
    assert_eq!(bar("1.1.0")["consumers"], json!([]), "a zero bar");
    assert_eq!(bar("1.1.0")["stability"], "ga");
    let (_, _, body) = get("/admin/producers/svc/pinned-by?scope=dev".to_string()).await;
    let dev = as_json(&body);
    let app_pins = dev
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["version"] == "1.1.0")
        .unwrap()["consumers"]
        .clone();
    assert!(
        app_pins.as_array().unwrap().contains(&json!("app")),
        "{dev}"
    );
    let (status, _, _) =
        get("/admin/producers/svc/pinned-by?scope=dev@2026-01-01T00:00:00Z".to_string()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// The chart push: a raw `Chart.yaml` body.
#[cfg(test)]
async fn push_chart(
    ctx: &TestContext,
    product: &str,
    query: &str,
    chart: &str,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("PUT")
        .uri(format!("/products/{product}/chart{query}"))
        .header("Authorization", format!("Bearer {}", ctx.token))
        .header("Content-Type", "application/yaml")
        .body(Body::from(chart.to_string()))
        .unwrap();
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// san-1033: Product snapshots from chart pushes, the release sheet, the
/// overrides a re-push keeps, the members the highest version sets, and the
/// comparison of two snapshots.
#[tokio::test]
async fn product_snapshots_from_chart_pushes_describe_and_compare_releases() {
    let ctx = setup().await;
    for version in ["1.0.0", "2.0.0"] {
        let payload = json!({"producername": "orders", "stability": "ga", "trunk": true,
            "openapi_yaml": spec_two_endpoints(version)});
        let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload), &[]).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    }
    let (status, _, _) = send(
        &ctx,
        "GET",
        "/require?consumername=web&producername=orders&version=1.0.0&path=/users&method=GET&trunk=true&requires_hash=abc",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/products",
        Some(json!({"name": "shop"})),
        &[],
    )
    .await;
    assert!(status.is_success(), "{body}");

    let chart = |version: &str, extra: &str| {
        format!(
            "apiVersion: v2\nname: shop\nversion: {version}\nannotations:\n  sanshain/sales-name: \"Bulbao ]|[ - alpha\"\ndependencies:\n  - name: orders\n    version: \"~2.0.0\"\n  - name: web\n    version: 1.0.0\n  - name: redis\n{extra}"
        )
    };
    let (status, body) = push_chart(&ctx, "shop", "", &chart("1.2.0", "")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "created");
    assert_eq!(body["members"]["added"], json!(["orders", "web"]));
    assert_eq!(body["members"]["skipped"], json!(["redis"]));
    let (_, body) = push_chart(&ctx, "shop", "", &chart("1.2.0", "")).await;
    assert_eq!(body["outcome"], "unchanged");

    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/products/shop/snapshots/1.2.0",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let sheet = as_json(&body);
    assert_eq!(sheet["sales_name"], "Bulbao ]|[ - alpha");
    assert!(sheet["scope"].as_str().unwrap().starts_with("main@"));
    let member = |sheet: &Value, name: &str| {
        sheet["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["system"] == name)
            .cloned()
            .unwrap()
    };
    assert_eq!(member(&sheet, "orders")["chart_version"], "~2.0.0");
    assert_eq!(member(&sheet, "orders")["provides"][0]["version"], "2.0.0");
    let web = member(&sheet, "web");
    assert_eq!(web["require_set"]["number"], 1);
    assert_eq!(web["pins"][0]["version"], "1.0.0");
    assert_eq!(web["pins"][0]["shipped"], "2.0.0");
    assert_eq!(web["pins"][0]["mismatch"], true);
    assert_eq!(web["pins"][0]["proposal"], "2.0.0", "/users kept its shape");

    // A lower chart version stores its snapshot and leaves the members alone.
    let (_, body) = push_chart(
        &ctx,
        "shop",
        "",
        "apiVersion: v2\nname: shop\nversion: 1.1.0\ndependencies:\n  - name: orders\n",
    )
    .await;
    assert_eq!(body["outcome"], "created");
    assert!(body["members"].is_null(), "{body}");

    // The page's sales name survives a re-push with other content.
    let (status, _, body) = send(
        &ctx,
        "PUT",
        "/admin/products/shop/snapshots/1.2.0",
        Some(json!({"sales_name": "Bulbao"})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, body) = push_chart(&ctx, "shop", "", &chart("1.2.0", "  - name: billing\n")).await;
    assert_eq!(body["outcome"], "replaced");
    let (_, _, body) = send(&ctx, "GET", "/admin/products/shop/snapshots", None, &[]).await;
    let list = as_json(&body);
    assert_eq!(list[0]["chart_version"], "1.2.0", "highest first");
    assert_eq!(list[0]["sales_name"], "Bulbao");
    assert_eq!(list[1]["chart_version"], "1.1.0");

    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/products/shop/snapshots/compare?from=1.1.0&to=1.2.0",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let compared = as_json(&body);
    let web = compared
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["system"] == "web")
        .unwrap();
    assert_eq!(web["only_in"], "1.2.0");

    // Refusals: no version, a dev scope, an unknown branch.
    let (status, body) = push_chart(&ctx, "shop", "", "dependencies:\n  - name: orders\n").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = push_chart(&ctx, "shop", "?scope=dev", &chart("1.3.0", "")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = push_chart(&ctx, "shop", "?scope=nope", &chart("1.3.0", "")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = push_chart(&ctx, "shop", "", &chart("1.3", "")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// san-1045: the pushed `version` wins over the chart's own; the page moves a
/// snapshot to another version, never onto one that is taken.
#[tokio::test]
async fn the_pushed_version_keys_the_snapshot_and_the_page_moves_it() {
    let ctx = setup().await;
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/products",
        Some(json!({"name": "shop"})),
        &[],
    )
    .await;
    assert!(status.is_success(), "{body}");
    let placeholder =
        "apiVersion: v2\nname: shop\nversion: 0.0.0\ndependencies:\n  - name: orders\n";
    let (status, body) = push_chart(&ctx, "shop", "?version=3.1.0", placeholder).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["chart_version"], "3.1.0");
    let unversioned = "apiVersion: v2\nname: shop\ndependencies:\n  - name: orders\n";
    let (status, body) = push_chart(&ctx, "shop", "?version=3.2.0", unversioned).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["chart_version"], "3.2.0");
    let (status, body) = push_chart(&ctx, "shop", "", placeholder).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["chart_version"], "0.0.0",
        "without the parameter the chart's own"
    );
    let (status, _) = push_chart(&ctx, "shop", "?version=three", placeholder).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _, body) = send(
        &ctx,
        "PUT",
        "/admin/products/shop/snapshots/3.2.0",
        Some(json!({"chart_version": "3.3.0"})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(as_json(&body)["chart_version"], "3.3.0");
    let (_, _, body) = send(&ctx, "GET", "/admin/products/shop/snapshots", None, &[]).await;
    let versions: Vec<String> = as_json(&body)
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["chart_version"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(versions, ["3.3.0", "3.1.0", "0.0.0"]);

    let (status, _, _) = send(
        &ctx,
        "PUT",
        "/admin/products/shop/snapshots/3.3.0",
        Some(json!({"chart_version": "3.1.0"})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "3.1.0 is taken");
    let (status, _, _) = send(
        &ctx,
        "PUT",
        "/admin/products/shop/snapshots/3.3.0",
        Some(json!({"chart_version": "next"})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// A multipart chart push: the parts `chart` and, when given, `values`.
#[cfg(test)]
async fn push_chart_with_values(
    ctx: &TestContext,
    product: &str,
    query: &str,
    parts: &[(&str, &str)],
) -> (StatusCode, Value) {
    let boundary = "sanshain-test-boundary";
    let mut body = String::new();
    for (name, text) in parts {
        body.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{name}.yaml\"\r\nContent-Type: application/yaml\r\n\r\n{text}\r\n"
        ));
    }
    body.push_str(&format!("--{boundary}--\r\n"));
    let request = Request::builder()
        .method("PUT")
        .uri(format!("/products/{product}/chart{query}"))
        .header("Authorization", format!("Bearer {}", ctx.token))
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .unwrap();
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// san-1046, san-1047: the values come with the chart, decide the members
/// and belong to the snapshot.
#[tokio::test]
async fn the_values_pushed_with_the_chart_decide_the_members() {
    let ctx = setup().await;
    for producer in ["orders", "billing", "search"] {
        let payload = json!({"producername": producer, "stability": "ga",
            "openapi_yaml": spec_two_endpoints("1.0.0")});
        let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload), &[]).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    }
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/products",
        Some(json!({"name": "shop"})),
        &[],
    )
    .await;
    assert!(status.is_success(), "{body}");
    let chart = "apiVersion: v2\nname: shop\nversion: 1.0.0\ndependencies:\n  - name: orders\n  - name: billing\n    condition: billing.enabled\n  - name: search\n    tags: [search]\n";
    let off = "billing:\n  enabled: false\ntags:\n  search: false\n";
    let (status, body) =
        push_chart_with_values(&ctx, "shop", "", &[("chart", chart), ("values", off)]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "created");
    assert_eq!(body["members"]["added"], json!(["orders"]));
    let (_, _, body) = send(
        &ctx,
        "GET",
        "/admin/products/shop/snapshots/1.0.0",
        None,
        &[],
    )
    .await;
    let systems: Vec<String> = as_json(&body)["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["system"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(systems, ["orders"]);

    let (_, body) =
        push_chart_with_values(&ctx, "shop", "", &[("chart", chart), ("values", off)]).await;
    assert_eq!(body["outcome"], "unchanged");
    let on = "billing:\n  enabled: true\n";
    let (_, body) =
        push_chart_with_values(&ctx, "shop", "", &[("chart", chart), ("values", on)]).await;
    assert_eq!(
        body["outcome"], "replaced",
        "other values are other content"
    );
    assert_eq!(body["members"]["added"], json!(["billing", "search"]));

    let (status, _) = push_chart_with_values(&ctx, "shop", "", &[("values", on)]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "no chart part");
    let (status, _) = push_chart_with_values(
        &ctx,
        "shop",
        "",
        &[("chart", chart), ("values", "billing: [unclosed")],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "unreadable values");
}

/// san-1048: a chart pushed with a Sanshain tag reads that sanshain-branch
/// live, so a provide on the tag after the chart counts.
#[tokio::test]
async fn a_tagged_chart_reads_its_sanshain_branch_live() {
    let ctx = setup().await;
    let payload = json!({"producername": "orders", "stability": "ga", "trunk": true,
        "openapi_yaml": spec_two_endpoints("1.0.0")});
    let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    for (uri, payload) in [
        ("/admin/products", json!({"name": "shop"})),
        ("/admin/branches", json!({"name": "rel-1"})),
    ] {
        let (status, _, body) = send(&ctx, "POST", uri, Some(payload), &[]).await;
        assert!(status.is_success(), "{uri}: {body}");
    }
    let chart = "apiVersion: v2\nname: shop\nversion: 1.0.0\ndependencies:\n  - name: orders\n";
    let (status, body) = push_chart(&ctx, "shop", "?tag=rel-1", chart).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let payload = json!({"producername": "orders", "stability": "ga", "tag": "rel-1",
        "openapi_yaml": spec_two_endpoints("1.1.0")});
    let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");

    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/products/shop/snapshots/1.0.0",
        None,
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let sheet = as_json(&body);
    assert_eq!(sheet["scope"], "rel-1", "live: no instant");
    let provided: Vec<&str> = sheet["members"][0]["provides"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["version"].as_str().unwrap())
        .collect();
    assert!(provided.contains(&"1.1.0"), "{sheet}");

    let (status, _) = push_chart(&ctx, "shop", "?tag=rel-1&scope=main", chart).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "tag and scope");
    let (status, _) = push_chart(&ctx, "shop", "?tag=nope", chart).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "unknown tag");
    let (status, _) = push_chart(&ctx, "shop", "?tag=main", chart).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "main is no tag");
}

/// san-1049: the sheet shows each member's latest provide and latest
/// require, and marks a require of a service that is not in the release.
#[tokio::test]
async fn the_sheet_shows_the_latest_lines_and_marks_requires_outside_the_release() {
    let ctx = setup().await;
    for (producer, version) in [
        ("orders", "1.0.0"),
        ("orders", "1.1.0"),
        ("billing", "1.0.0"),
    ] {
        let payload = json!({"producername": producer, "stability": "ga", "trunk": true,
            "openapi_yaml": spec_two_endpoints(version)});
        let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload), &[]).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    }
    for (producer, version) in [("orders", "1.1.0"), ("billing", "1.0.0")] {
        let (status, _, body) = send(
            &ctx,
            "GET",
            &format!("/require?consumername=web&producername={producer}&version={version}&path=/users&method=GET&trunk=true"),
            None,
            &[],
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/products",
        Some(json!({"name": "shop"})),
        &[],
    )
    .await;
    assert!(status.is_success(), "{body}");
    let chart = "apiVersion: v2\nname: shop\nversion: 1.0.0\ndependencies:\n  - name: orders\n  - name: web\n";
    let (status, body) = push_chart(&ctx, "shop", "", chart).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, _, body) = send(
        &ctx,
        "GET",
        "/admin/products/shop/snapshots/1.0.0",
        None,
        &[],
    )
    .await;
    let sheet = as_json(&body);
    let member = |name: &str| {
        sheet["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["system"] == name)
            .cloned()
            .unwrap()
    };
    let orders = member("orders");
    assert_eq!(orders["provides"].as_array().unwrap().len(), 1, "{orders}");
    assert_eq!(orders["provides"][0]["version"], "1.1.0");
    let web = member("web");
    let pin = |producer: &str| {
        web["pins"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["producer"] == producer)
            .cloned()
            .unwrap()
    };
    assert_eq!(pin("orders")["outside_release"], false);
    assert_eq!(pin("orders")["shipped"], "1.1.0");
    assert_eq!(pin("billing")["outside_release"], true, "{web}");
    assert!(pin("billing")["shipped"].is_null());
}

/// san-1050: the page paste takes the values and the Sanshain tag.
#[tokio::test]
async fn the_paste_takes_values_and_a_sanshain_tag() {
    let ctx = setup().await;
    for producer in ["orders", "billing"] {
        let payload = json!({"producername": producer, "stability": "ga", "trunk": true,
            "openapi_yaml": spec_two_endpoints("1.0.0")});
        let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload), &[]).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    }
    for (uri, payload) in [
        ("/admin/products", json!({"name": "shop"})),
        ("/admin/branches", json!({"name": "rel-2"})),
    ] {
        let (status, _, body) = send(&ctx, "POST", uri, Some(payload), &[]).await;
        assert!(status.is_success(), "{uri}: {body}");
    }
    let chart = "apiVersion: v2\nname: shop\nversion: 2.0.0\ndependencies:\n  - name: orders\n  - name: billing\n    condition: billing.enabled\n";
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/products/shop/chart",
        Some(json!({"chart_yaml": chart, "values_yaml": "billing:\n  enabled: false\n", "tag": "rel-2"})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(as_json(&body)["members"]["added"], json!(["orders"]));
    let (_, _, body) = send(
        &ctx,
        "GET",
        "/admin/products/shop/snapshots/2.0.0",
        None,
        &[],
    )
    .await;
    let sheet = as_json(&body);
    assert_eq!(sheet["scope"], "rel-2");
    assert_eq!(sheet["members"].as_array().unwrap().len(), 1);
}

/// san-1053: an upgrade may add to the required endpoints and follows a
/// deprecation's named replacement; a removal still stops it.
#[tokio::test]
async fn upgrades_allow_additive_changes_and_follow_replacements() {
    let ctx = setup().await;
    let base = |version: &str, users: &str, extra: &str| {
        format!(
            "openapi: 3.0.3\ninfo:\n  title: Fixture\n  version: {version}\npaths:\n  /users:\n    get:\n{users}      responses:\n        '200':\n          description: OK\n          content:\n            application/json:\n              schema:\n                type: object\n                properties:\n                  id: {{ type: string }}\n{extra}"
        )
    };
    let added_field = "openapi: 3.0.3\ninfo:\n  title: Fixture\n  version: 1.1.0\npaths:\n  /users:\n    get:\n      responses:\n        '200':\n          description: OK\n          content:\n            application/json:\n              schema:\n                type: object\n                properties:\n                  id: { type: string }\n                  name: { type: string }\n        '404':\n          description: Missing\n".to_string();
    let replaced = added_field.replace("version: 1.1.0", "version: 1.2.0").replacen(
        "    get:\n",
        "    get:\n      deprecated: true\n      x-sanshain-replaced-by: { method: GET, path: /v2/users }\n",
        1,
    ) + "  /v2/users:\n    get:\n      responses:\n        '200':\n          description: OK\n";
    let removed = "openapi: 3.0.3\ninfo:\n  title: Fixture\n  version: 2.0.0\npaths:\n  /v2/users:\n    get:\n      responses:\n        '200':\n          description: OK\n".to_string();
    for (version, spec) in [
        ("1.0.0", base("1.0.0", "", "")),
        ("1.1.0", added_field.clone()),
        ("1.2.0", replaced),
        ("2.0.0", removed),
    ] {
        let (status, body) = provide(&ctx, "svc", "ga", &spec).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{version}: {body}");
    }

    let (status, headers, _) = require(&ctx, "web", "svc", "1.0.0", "/users", "GET").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers["x-sanshain-upgrade"], "1.2.0",
        "2.0.0 removes /users without a replacement there"
    );
    let (_, _, body) = send(&ctx, "GET", "/admin/consumers/web/moves", None, &[]).await;
    let moves = as_json(&body);
    let proposal = &moves[0]["proposal"];
    assert_eq!(proposal["version"], "1.2.0");
    assert_eq!(
        proposal["replaced"],
        json!([{"method": "GET", "path": "/users", "replaced_by": {"method": "GET", "path": "/v2/users"}}])
    );
    let newer = moves[0]["newer"].as_array().unwrap();
    let at = |v: &str| newer.iter().find(|c| c["version"] == v).cloned().unwrap();
    assert_eq!(at("1.1.0")["endpoints"][0]["change"], "compatible");
    assert_eq!(at("1.1.0")["free"], true);
    assert_eq!(at("1.2.0")["endpoints"][0]["change"], "replaced");
    assert_eq!(at("2.0.0")["endpoints"][0]["change"], "removed");
    assert_eq!(at("2.0.0")["free"], false);
}

/// san-1055: the upgrade plan answers per require what it can move to, with
/// the replacements, and records nothing.
#[tokio::test]
async fn the_upgrade_plan_answers_per_require_and_records_nothing() {
    let ctx = setup().await;
    let deprecated = spec_two_endpoints("1.1.0").replacen(
        "  /users:\n    get:\n",
        "  /users:\n    get:\n      deprecated: true\n      x-sanshain-replaced-by: { method: GET, path: /orders }\n",
        1,
    );
    for spec in [spec_two_endpoints("1.0.0"), deprecated] {
        let (status, body) = provide(&ctx, "svc", "ga", &spec).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    }
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/upgrade-plan",
        Some(json!({"requires": [
            {"producername": "svc", "version": "1.0.0", "endpoints": [{"method": "get", "path": "/users"}]},
            {"producername": "svc", "version": "1.1.0", "endpoints": [{"method": "GET", "path": "/orders"}]},
            {"producername": "ghost", "version": "1.0.0", "endpoints": []}
        ]})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let plan = as_json(&body)["plan"].clone();
    assert_eq!(plan[0]["upgrade"], "1.1.0");
    assert_eq!(
        plan[0]["replaced"],
        json!([{"method": "GET", "path": "/users", "replaced_by": {"method": "GET", "path": "/orders"}}])
    );
    assert_eq!(plan[1]["found"], true);
    assert!(plan[1]["upgrade"].is_null(), "the newest version stays");
    assert_eq!(plan[2]["found"], false);

    // Two requires of one Pin move together: /orders stays in 1.1.0, but
    // /users moves to its replacement, so both requires get 1.1.0 or none.
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/upgrade-plan",
        Some(json!({"requires": [
            {"producername": "svc", "version": "1.0.0", "endpoints": [{"method": "GET", "path": "/users"}]},
            {"producername": "svc", "version": "1.0.0", "endpoints": [{"method": "GET", "path": "/orders"}]}
        ]})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let plan = as_json(&body)["plan"].clone();
    assert_eq!(plan[0]["upgrade"], plan[1]["upgrade"], "{plan}");
    assert_eq!(plan[1]["upgrade"], "1.1.0");
    assert_eq!(plan[0]["replaced"].as_array().map(Vec::len), Some(1));
    assert_eq!(plan[1]["replaced"], json!([]), "only its own endpoints");

    let (_, _, body) = send(&ctx, "GET", "/report", None, &[]).await;
    assert_eq!(
        as_json(&body)["dependency_graph"].as_array().map(Vec::len),
        Some(0),
        "nothing recorded"
    );
}

/// A spec for the compatibility report (san-1061): `GET /users` answers a
/// `User` by `$ref`, with an optional or required query `q`; `/orders` and
/// `User.name` can be left out.
#[cfg(test)]
fn report_spec(version: &str, q_required: bool, orders: bool, name: bool) -> String {
    let orders = if orders {
        "  /orders:\n    get:\n      responses:\n        '200':\n          description: OK\n"
    } else {
        ""
    };
    let name = if name {
        "        name:\n          type: string\n"
    } else {
        ""
    };
    format!(
        "openapi: 3.0.3\ninfo:\n  title: Fixture\n  version: {version}\npaths:\n  /users:\n    get:\n      parameters:\n        - name: q\n          in: query\n          required: {q_required}\n          schema:\n            type: string\n      responses:\n        '200':\n          description: OK\n          content:\n            application/json:\n              schema:\n                $ref: '#/components/schemas/User'\n{orders}components:\n  schemas:\n    User:\n      type: object\n      properties:\n        id:\n          type: string\n{name}"
    )
}

#[cfg(test)]
async fn report(ctx: &TestContext, token: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri("/compatibility-report")
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, as_json(&String::from_utf8_lossy(&bytes)))
}

#[tokio::test]
async fn the_compatibility_report_lists_every_break_and_a_read_only_token_may_ask() {
    let ctx = setup().await;
    let (status, _) = provide(&ctx, "svc", "ga", &report_spec("1.0.0", false, true, true)).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // Three causes at once: a path gone, a parameter now required, a
    // property gone from a component the response `$ref`s.
    let broken = report_spec("1.1.0", true, false, false);
    let (status, refused) = provide(&ctx, "svc", "snapshot", &broken).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refused["rule"], "breaking_without_major");

    let repo = SqliteSpecRepository::new(ctx.pool.clone());
    let root = repo.find_user("root").await.unwrap().unwrap();
    let (_, read_only) = services::create_api_token(
        &repo,
        root.id,
        "ai",
        30,
        sanshain_service::domain::models::ApiTokenScope::ReadOnly,
    )
    .await
    .unwrap();

    let (status, body) = report(
        &ctx,
        &read_only,
        json!({"producername": "svc", "content": broken, "stability": "snapshot"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], false);
    assert_eq!(body["rule"], "breaking_without_major");
    assert_eq!(body["proposed_version"], "2.0.0");
    assert_eq!(
        body["baseline"],
        json!({"version": "1.0.0", "stability": "ga"})
    );
    assert_eq!(body["impact"], "major");
    assert_eq!(
        body["explanation"],
        "3 changes break Consumers of GA 1.0.0, but 1.1.0 keeps its major 1. Publish as 2.0.0, or undo the changes below so 1.1.0 stays compatible. Or keep the 2 broken operations as the GA has them and put each change on a new path: see proposals."
    );
    // san-1062: per broken operation, how to keep it.
    let proposals = body["proposals"].as_array().unwrap();
    let moves: Vec<(&str, &str, Option<&str>)> = proposals
        .iter()
        .map(|p| {
            (
                p["method"].as_str().unwrap(),
                p["path"].as_str().unwrap(),
                p["new_path"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        moves,
        vec![
            ("GET", "/orders", None),
            ("GET", "/users", Some("/v2/users"))
        ]
    );
    let users = proposals[1]["yaml"].as_str().unwrap();
    assert!(users.contains("x-sanshain-replaced-by"), "{users}");
    assert!(users.contains("UserV2"), "{users}");
    // Sorted by kind; the component's break is listed once, not again under
    // the response that `$ref`s it.
    assert_eq!(
        body["breaks"],
        json!([
            {"kind": "path_removed", "location": "/orders",
             "message": "Path '/orders' was removed"},
            {"kind": "parameter_became_required", "location": "GET /users query parameter q",
             "message": "Parameter 'q' (query) of GET /users became required",
             "operation": {"method": "GET", "path": "/users"}},
            {"kind": "property_removed", "location": "User.name",
             "message": "Property 'name' was removed from schema 'User'",
             "component": "User"},
        ])
    );
    // The 409 named one of them.
    let message = refused["error"].as_str().unwrap();
    assert!(
        body["breaks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| message.ends_with(b["message"].as_str().unwrap())),
        "{message}"
    );

    // A dry run: nothing was stored.
    let (_, _, listing) = send(&ctx, "GET", "/producers/svc/versions", None, &[]).await;
    assert_eq!(
        as_json(&listing).as_array().map(Vec::len),
        Some(1),
        "{listing}"
    );
}

#[tokio::test]
async fn the_compatibility_report_explains_an_immutable_ga() {
    let ctx = setup().await;
    let (status, _) = provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // The same number with an endpoint more: additive, so a minor.
    let added = spec_two_endpoints("1.0.0").replace(
        "paths:\n",
        "paths:\n  /items:\n    get:\n      responses:\n        '200':\n          description: OK\n",
    );
    let (status, refused) = provide(&ctx, "svc", "ga", &added).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["rule"], "immutable_ga");
    assert_eq!(refused["proposed_version"], "1.1.0");

    let (status, body) = report(
        &ctx,
        &ctx.token,
        json!({"producername": "svc", "api_type": "openapi", "content": added, "stability": "ga"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["rule"], "immutable_ga");
    assert_eq!(body["impact"], "minor");
    assert_eq!(body["proposed_version"], "1.1.0");
    assert_eq!(body["breaks"], json!([]));
    assert_eq!(
        body["proposals"],
        Value::Null,
        "nothing breaks, nothing to keep"
    );
    assert_eq!(
        body["explanation"],
        "Version 1.0.0 is GA, and a GA's content never changes. Against GA 1.0.0 the change is additive: it adds endpoints, fields or responses and breaks nothing, so the proposal is the next minor: 1.1.0."
    );
}

#[tokio::test]
async fn the_compatibility_report_reads_a_refused_ga_against_the_newest_ga_of_the_major() {
    let ctx = setup().await;
    let with_items = |version: &str| {
        spec_two_endpoints(version).replace(
            "paths:\n",
            "paths:\n  /items:\n    get:\n      responses:\n        '200':\n          description: OK\n",
        )
    };
    let (status, _) = provide(&ctx, "svc", "ga", &spec_two_endpoints("1.0.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, _) = provide(&ctx, "svc", "ga", &with_items("1.1.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // Additive against the entry 1.0.0, but drops what GA 1.1.0 added.
    let changed = spec_two_endpoints("1.0.0").replace(
        "paths:\n",
        "paths:\n  /extra:\n    get:\n      responses:\n        '200':\n          description: OK\n",
    );
    let (status, body) = report(
        &ctx,
        &ctx.token,
        json!({"producername": "svc", "content": changed, "stability": "ga"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["rule"], "immutable_ga");
    assert_eq!(body["baseline"]["version"], "1.1.0");
    assert_eq!(body["impact"], "major");
    assert_eq!(body["proposed_version"], "2.0.0");
    assert_eq!(
        body["breaks"],
        json!([{"kind": "path_removed", "location": "/items",
                "message": "Path '/items' was removed"}])
    );
    // The dropped operation stays, deprecated; nothing moves.
    assert_eq!(body["proposals"][0]["path"], "/items");
    assert_eq!(body["proposals"][0]["new_path"], Value::Null);
    assert!(
        body["proposals"][0]["yaml"]
            .as_str()
            .unwrap()
            .contains("deprecated: true"),
        "{body}"
    );
}

#[tokio::test]
async fn the_compatibility_report_without_a_ga_has_nothing_to_compare() {
    let ctx = setup().await;
    let (status, body) = report(
        &ctx,
        &ctx.token,
        json!({"producername": "nobody-yet", "content": spec_two_endpoints("1.0.0")}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["accepted"], true);
    assert_eq!(body["stability"], "snapshot");
    assert_eq!(body["baseline"], Value::Null);
    assert_eq!(body["breaks"], json!([]));
    assert_eq!(
        body["explanation"],
        "There is no GA below 1.0.0 to compare against."
    );

    let (status, body) = report(
        &ctx,
        &ctx.token,
        json!({"producername": "svc", "content": "not a spec"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

/// Copy the `paths` and `components.schemas` of a proposal into a document.
#[cfg(test)]
fn apply_proposal(doc: &mut Value, yaml: &str) {
    let snippet: Value = sanshain_service::yaml::from_str(yaml).unwrap();
    if let Some(paths) = snippet["paths"].as_object() {
        for (path, item) in paths {
            let slot = &mut doc["paths"][path.as_str()];
            if !slot.is_object() {
                *slot = json!({});
            }
            for (key, value) in item.as_object().unwrap() {
                slot[key.as_str()] = value.clone();
            }
        }
    }
    if let Some(schemas) = snippet["components"]["schemas"].as_object() {
        for (name, schema) in schemas {
            doc["components"]["schemas"][name.as_str()] = schema.clone();
        }
    }
}

#[tokio::test]
async fn a_document_with_the_proposals_applied_is_provided() {
    let ctx = setup().await;
    let (status, _) = provide(&ctx, "svc", "ga", &report_spec("1.0.0", false, true, true)).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let broken = report_spec("1.1.0", true, false, false);
    let (status, body) = report(
        &ctx,
        &ctx.token,
        json!({"producername": "svc", "content": broken, "stability": "snapshot"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["producername"], "svc");
    let mut doc: Value = sanshain_service::yaml::from_str(&broken).unwrap();
    for proposal in body["proposals"].as_array().unwrap() {
        apply_proposal(&mut doc, proposal["yaml"].as_str().unwrap());
    }
    let fixed = sanshain_service::yaml::to_string(&doc).unwrap();

    // The same number now passes: the change is on /v2/users, the old
    // operations stay, deprecated.
    let (status, body) = provide(&ctx, "svc", "snapshot", &fixed).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}\n{fixed}");
    let (status, body) = report(
        &ctx,
        &ctx.token,
        json!({"producername": "svc", "content": fixed, "stability": "snapshot"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["breaks"], json!([]), "{body}");
}

/// san-1072: a patch released from a release branch and never merged back
/// refuses trunk's next minor, unless patch lines are switched on; then the
/// minor is checked against the `.0` it descends from, and so is its GA.
#[tokio::test]
async fn with_patch_lines_trunk_is_not_checked_against_a_patch_it_never_had() {
    let ctx = setup().await;
    let (status, _) = provide(&ctx, "svc", "ga", &spec_users_only("2.5.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    // The release branch adds /orders in a patch.
    let (status, _) = provide(&ctx, "svc", "ga", &spec_two_endpoints("2.5.1")).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let (status, body) = provide(&ctx, "svc", "snapshot", &spec_users_only("2.6.0")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["rule"], "breaking_without_major");
    assert_eq!(body["proposed_version"], "3.0.0");

    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/settings/patch-lines",
        Some(json!({"enabled": true})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = send(&ctx, "GET", "/admin/settings/patch-lines", None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(as_json(&body)["enabled"], true);

    let report = json!({
        "producername": "svc",
        "api_type": "openapi",
        "content": spec_users_only("2.6.0"),
        "stability": "ga",
    });
    let (status, _, body) = send(&ctx, "POST", "/compatibility-report", Some(report), &[]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let report = as_json(&body);
    assert_eq!(report["accepted"], true, "{report}");
    assert_eq!(report["baseline"]["version"], "2.5.0", "{report}");

    let (status, body) = provide(&ctx, "svc", "snapshot", &spec_users_only("2.6.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let (status, body) = provide(&ctx, "svc", "ga", &spec_users_only("2.6.0")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    // A patch on the release line is still checked against the patch below.
    let (status, body) = provide(&ctx, "svc", "ga", &spec_users_only("2.5.2")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["rule"], "breaking_without_major");
}
