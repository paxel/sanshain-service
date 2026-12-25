//! Trunk-flag behavior at the router seam (ADR-0004): trunk provides mark the
//! version entry as trunk's current version; trunk requires maintain the
//! append-only trunk pin set. Absent flags leave 2.2.0 behavior untouched.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use chrono::Utc;
use sanshain_service::application::services;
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
    let pool = SqlitePoolOptions::new()
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let repo = SqliteSpecRepository::new(pool.clone());
    repo.run_migrations().await.unwrap();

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
) -> (StatusCode, HeaderMap, String) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("Authorization", format!("Bearer {}", ctx.token));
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

/// A minimal one-endpoint spec.
#[cfg(test)]
fn spec(version: &str) -> String {
    format!(
        "openapi: 3.0.3\ninfo:\n  title: T\n  version: {version}\npaths:\n  /users:\n    get:\n      responses:\n        '200':\n          description: OK\n"
    )
}

#[cfg(test)]
async fn provide_with(
    ctx: &TestContext,
    producer: &str,
    stability: &str,
    yaml: &str,
    extra: &[(&str, Value)],
) -> (StatusCode, Value) {
    let mut payload = json!({
        "producername": producer,
        "openapi_yaml": yaml,
        "stability": stability,
    });
    for (k, v) in extra {
        payload[k] = v.clone();
    }
    let (status, _, body) = send(ctx, "POST", "/provide", Some(payload)).await;
    (status, as_json(&body))
}

/// The versions listing of one producer, as the UI reads it.
#[cfg(test)]
async fn versions_of(ctx: &TestContext, producer: &str) -> Vec<Value> {
    let (status, _, body) = send(
        ctx,
        "GET",
        &format!("/admin/producers/{producer}/versions"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    as_json(&body).as_array().unwrap().clone()
}

// ---------------------------------------------------------------------------
// #31 — trunk provide marks the version entry
// ---------------------------------------------------------------------------

#[tokio::test]
async fn trunk_provide_marks_the_version_and_plain_provide_does_not() {
    let ctx = setup().await;

    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, _) = provide_with(&ctx, "svc", "snapshot", &spec("1.1.0"), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let versions = versions_of(&ctx, "svc").await;
    let v100 = versions.iter().find(|v| v["version"] == "1.0.0").unwrap();
    let v110 = versions.iter().find(|v| v["version"] == "1.1.0").unwrap();
    assert!(
        v100["trunk_provided_at"].is_string(),
        "trunk provide must stamp the marker, got: {v100}"
    );
    assert!(
        v110["trunk_provided_at"].is_null(),
        "plain provide must not stamp, got: {v110}"
    );
}

#[tokio::test]
async fn trunk_dry_run_does_not_mark_but_noop_reprovide_refreshes() {
    let ctx = setup().await;

    // Dry-run trunk provide: nothing may be written.
    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true)), ("dry_run", json!(true))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    // Nothing was written — the producer does not even exist.
    let (status, _, body) = send(&ctx, "GET", "/admin/producers/svc/versions", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "got: {body}");

    // Plain provide first, then an identical trunk re-provide (the idempotent
    // no-op): the no-op must still stamp the trunk marker — a nightly trunk
    // CI whose content didn't change is exactly what keeps trunk fresh.
    let (status, _) = provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let versions = versions_of(&ctx, "svc").await;
    assert!(
        versions[0]["trunk_provided_at"].is_string(),
        "no-op trunk re-provide must stamp the marker, got: {}",
        versions[0]
    );
}

// ---------------------------------------------------------------------------
// #32 — trunk require maintains the append-only trunk pin set
// ---------------------------------------------------------------------------

#[cfg(test)]
async fn require_with(
    ctx: &TestContext,
    consumer: &str,
    producer: &str,
    version: &str,
    path: &str,
    method: &str,
    trunk: bool,
) -> StatusCode {
    let trunk_param = if trunk { "&trunk=true" } else { "" };
    let uri = format!(
        "/require?consumername={consumer}&producername={producer}&version={version}&path={path}&method={method}{trunk_param}"
    );
    let (status, _, _) = send(ctx, "GET", &uri, None).await;
    status
}

/// The current trunk edges of the report payload.
#[cfg(test)]
async fn trunk_graph(ctx: &TestContext) -> Vec<Value> {
    let (status, _, body) = send(ctx, "GET", "/report", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    as_json(&body)["trunk_graph"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

#[cfg(test)]
async fn trunk_dependency_rows(ctx: &TestContext) -> Vec<(Option<String>, i64, i64, i64)> {
    sqlx::query_as::<_, (Option<String>, i64, i64, i64)>(
        "SELECT valid_to, major, minor, patch FROM trunk_dependencies ORDER BY id",
    )
    .fetch_all(&ctx.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn trunk_require_maintains_append_only_pin_set() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.1.0"), &[]).await;

    let status = require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    assert_eq!(status, StatusCode::OK);

    let edges = trunk_graph(&ctx).await;
    assert_eq!(edges.len(), 1, "got: {edges:?}");
    assert_eq!(edges[0]["client"], "webapp");
    assert_eq!(edges[0]["service"], "svc");
    assert_eq!(edges[0]["version"], "1.0.0");

    // Re-pin to a newer version: the trunk graph shows only the newer pin…
    let status = require_with(&ctx, "webapp", "svc", "1.1.0", "/users", "GET", true).await;
    assert_eq!(status, StatusCode::OK);
    let edges = trunk_graph(&ctx).await;
    assert_eq!(edges.len(), 1, "got: {edges:?}");
    assert_eq!(edges[0]["version"], "1.1.0");

    // …while the storage keeps history: one closed record, one open.
    let rows = trunk_dependency_rows(&ctx).await;
    assert_eq!(rows.len(), 2, "append-only: close + insert, got {rows:?}");
    assert!(rows[0].0.is_some(), "old pin must be closed: {rows:?}");
    assert_eq!((rows[0].1, rows[0].2, rows[0].3), (1, 0, 0));
    assert!(rows[1].0.is_none(), "new pin must be open: {rows:?}");
    assert_eq!((rows[1].1, rows[1].2, rows[1].3), (1, 1, 0));
}

#[tokio::test]
async fn identical_trunk_require_refreshes_the_open_record() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;

    for _ in 0..2 {
        let status = require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
        assert_eq!(status, StatusCode::OK);
    }

    let rows = trunk_dependency_rows(&ctx).await;
    assert_eq!(rows.len(), 1, "identical re-pin must not append: {rows:?}");
    assert!(
        rows[0].0.is_none(),
        "the single record stays open: {rows:?}"
    );
}

#[tokio::test]
async fn plain_require_and_dry_run_record_no_trunk_pin() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;

    let status = require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", false).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &ctx,
        "GET",
        "/require?consumername=webapp&producername=svc&version=1.0.0&path=/users&method=GET&trunk=true&dry_run=true",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    assert!(trunk_dependency_rows(&ctx).await.is_empty());
    // The normal dependency edge exists as before.
    let (_, _, body) = send(&ctx, "GET", "/report", None).await;
    let deps = as_json(&body)["dependency_graph"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(deps.len(), 1, "got: {deps:?}");
}

#[tokio::test]
async fn trunk_require_bundle_records_pins_for_all_endpoints() {
    let ctx = setup().await;
    let two = "openapi: 3.0.3\ninfo:\n  title: T\n  version: 1.0.0\npaths:\n  /users:\n    get:\n      responses:\n        '200':\n          description: OK\n  /orders:\n    get:\n      responses:\n        '200':\n          description: OK\n";
    provide_with(&ctx, "svc", "snapshot", two, &[]).await;

    let payload = json!({
        "consumername": "webapp",
        "producername": "svc",
        "version": "1.0.0",
        "trunk": true,
        "endpoints": [
            {"path": "/users", "method": "GET"},
            {"path": "/orders", "method": "GET"}
        ]
    });
    let (status, _, body) = send(&ctx, "POST", "/require-bundle", Some(payload)).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    let edges = trunk_graph(&ctx).await;
    assert_eq!(edges.len(), 2, "got: {edges:?}");
}

// ---------------------------------------------------------------------------
// #34 — sanshain-branches: create and read, incl. retroactive at-date
// ---------------------------------------------------------------------------

/// A second, unprivileged user (no roles at all) with a real session.
#[cfg(test)]
async fn unprivileged_token(ctx: &TestContext) -> String {
    let repo = SqliteSpecRepository::new(ctx.pool.clone());
    let hash = services::hash_password("dev-pass").unwrap();
    let user = repo.create_user("dev", &hash, true).await.unwrap();
    repo.create_session(user.id, "2099-12-31T23:59:59")
        .await
        .unwrap()
        .token
}

#[cfg(test)]
async fn branch_graph(ctx: &TestContext, name: &str) -> Vec<Value> {
    let encoded = name.replace(' ', "%20");
    let (status, _, body) = send(
        ctx,
        "GET",
        &format!("/admin/branches/{encoded}/graph"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    as_json(&body).as_array().unwrap().clone()
}

#[tokio::test]
async fn branch_creation_is_releaser_gated_and_names_are_unique() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;

    // An unprivileged user may not create branches.
    let dev_token = unprivileged_token(&ctx).await;
    let request = Request::builder()
        .method("POST")
        .uri("/admin/branches")
        .header("Authorization", format!("Bearer {dev_token}"))
        .header("Content-Type", "application/json")
        .body(Body::from(
            serde_json::to_vec(&json!({"name": "Release Maribou"})).unwrap(),
        ))
        .unwrap();
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // The admin (implicit releaser) creates it; a duplicate name answers 409.
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Release Maribou"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");
    let created = as_json(&body);
    assert_eq!(created["name"], "Release Maribou");
    assert_eq!(created["source"], "trunk");

    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Release Maribou"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "got: {body}");

    // The listing names it, and its graph carries the copied trunk pin.
    let (status, _, body) = send(&ctx, "GET", "/admin/branches", None).await;
    assert_eq!(status, StatusCode::OK);
    let listing = as_json(&body);
    let names: Vec<&str> = listing
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["Release Maribou"]);

    let graph = branch_graph(&ctx, "Release Maribou").await;
    assert_eq!(graph.len(), 1, "got: {graph:?}");
    assert_eq!(graph[0]["client"], "webapp");
    assert_eq!(graph[0]["version"], "1.0.0");
}

#[tokio::test]
async fn retroactive_branch_equals_the_main_graph_as_it_was() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.1.0"), &[]).await;

    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    // Give the cut date its own second, then move trunk on.
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let cut = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    require_with(&ctx, "webapp", "svc", "1.1.0", "/users", "GET", true).await;

    // Retroactive: the branch equals the main graph as it was at the cut.
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Maribou", "as_of": cut})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");
    let graph = branch_graph(&ctx, "Maribou").await;
    assert_eq!(graph.len(), 1, "got: {graph:?}");
    assert_eq!(graph[0]["version"], "1.0.0");

    // A branch off the current state sees the newer pin; branching off an
    // existing branch copies that branch's graph.
    let (status, _, _) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Nightjar"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(branch_graph(&ctx, "Nightjar").await[0]["version"], "1.1.0");

    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Maribou-LTS", "source": "Maribou"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");
    assert_eq!(
        branch_graph(&ctx, "Maribou-LTS").await[0]["version"],
        "1.0.0"
    );

    // An unknown source answers 404.
    let (status, _, _) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Broken", "source": "Ghost"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// #36 — tag on the wire: hotfix builds update their sanshain-branch
// ---------------------------------------------------------------------------

/// Every `Sanshain-Warning` line of a response, decoded as UTF-8.
#[cfg(test)]
fn warnings(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all("sanshain-warning")
        .iter()
        .map(|v| String::from_utf8(v.as_bytes().to_vec()).unwrap())
        .collect()
}

#[cfg(test)]
const BOTH_WARNING: &str =
    "trunk and tag are mutually exclusive - this build was recorded in neither";

#[cfg(test)]
fn unknown_tag_warning(tag: &str) -> String {
    format!("no sanshain-branch '{tag}' - this build was not recorded in a release graph")
}

#[cfg(test)]
async fn audit_streams(ctx: &TestContext, action: &str) -> Vec<Option<String>> {
    sqlx::query_scalar("SELECT stream FROM audit_logs WHERE action = ? ORDER BY id")
        .bind(action)
        .fetch_all(&ctx.pool)
        .await
        .unwrap()
}

#[cfg(test)]
async fn dev_edges(ctx: &TestContext) -> usize {
    let (_, _, body) = send(ctx, "GET", "/report", None).await;
    as_json(&body)["dependency_graph"].as_array().unwrap().len()
}

#[cfg(test)]
async fn branch_names(ctx: &TestContext) -> Vec<String> {
    let (status, _, body) = send(ctx, "GET", "/admin/branches", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    as_json(&body)
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn trunk_and_tag_together_succeed_record_neither_and_warn() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;

    // Provide, real and dry-run: stored, but in neither stream.
    for dry_run in [true, false] {
        let (status, headers, body) = send(
            &ctx,
            "POST",
            "/provide",
            Some(json!({
                "producername": "svc",
                "openapi_yaml": spec("1.1.0"),
                "stability": "snapshot",
                "trunk": true,
                "tag": "R",
                "dry_run": dry_run,
            })),
        )
        .await;
        assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
        assert_eq!(warnings(&headers), vec![BOTH_WARNING.to_string()]);
    }
    let versions = versions_of(&ctx, "svc").await;
    let v110 = versions.iter().find(|v| v["version"] == "1.1.0").unwrap();
    assert!(v110["trunk_provided_at"].is_null(), "got: {v110}");
    assert!(scope_producers(&ctx, "R").await.is_empty());

    // Require and bundle, real and dry-run: the dev edge only.
    for dry_run in [true, false] {
        let (status, headers, body) = send(
            &ctx,
            "GET",
            &format!(
                "/require?consumername=c&producername=svc&version=1.1.0&path=/users&method=GET&trunk=true&tag=R&dry_run={dry_run}"
            ),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "got: {body}");
        assert_eq!(warnings(&headers), vec![BOTH_WARNING.to_string()]);

        let (status, headers, body) = send(
            &ctx,
            "POST",
            "/require-bundle",
            Some(json!({
                "consumername": "c",
                "producername": "svc",
                "version": "1.1.0",
                "trunk": true,
                "tag": "R",
                "dry_run": dry_run,
                "endpoints": [{"path": "/users", "method": "GET"}]
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "got: {body}");
        assert_eq!(warnings(&headers), vec![BOTH_WARNING.to_string()]);
    }
    assert_eq!(dev_edges(&ctx).await, 1);
    assert!(trunk_dependency_rows(&ctx).await.is_empty());
    assert!(trunk_graph(&ctx).await.is_empty());
    assert!(branch_graph(&ctx, "R").await.is_empty());
    assert!(scope_producers(&ctx, "R").await.is_empty());

    // The audit trail names no stream for any of it.
    assert!(
        audit_streams(&ctx, "PROVIDE_SPEC")
            .await
            .iter()
            .all(Option::is_none)
    );
    assert!(
        audit_streams(&ctx, "REQUIRE_SPEC")
            .await
            .iter()
            .all(Option::is_none)
    );
    assert!(audit_streams(&ctx, "BRANCH_MEMBER_TAGGED").await.is_empty());
}

#[tokio::test]
async fn an_unknown_tag_succeeds_dev_only_and_warns_on_every_api_type() {
    let ctx = setup().await;
    let async_spec = "asyncapi: '2.6.0'\n\
info:\n  title: Notifier\n  version: 1.0.0\n\
channels:\n  user/signup:\n    publish:\n      message:\n        name: UserSignedUp\n        payload:\n          type: object\n";
    let proto = "syntax = \"proto3\";\n// sanshain-version: 1.0.0\npackage test;\n\nmessage Req {}\nmessage Res {}\n\nservice AService { rpc DoA (Req) returns (Res); }\n";
    let calls = [
        ("/provide", "svc", "openapi_yaml", spec("1.0.0")),
        (
            "/provide/asyncapi",
            "notifier",
            "asyncapi_yaml",
            async_spec.to_string(),
        ),
        (
            "/provide/grpc",
            "grpcsvc",
            "proto_content",
            proto.to_string(),
        ),
    ];
    for (uri, producer, field, content) in &calls {
        for dry_run in [true, false] {
            let mut payload = json!({
                "producername": producer,
                "stability": "snapshot",
                "tag": "Release Mariboo",
                "dry_run": dry_run,
            });
            payload[*field] = json!(content);
            let (status, headers, body) = send(&ctx, "POST", uri, Some(payload)).await;
            assert_eq!(status, StatusCode::ACCEPTED, "{uri}: {body}");
            assert_eq!(
                warnings(&headers),
                vec![unknown_tag_warning("Release Mariboo")],
                "{uri}"
            );
        }
        // Stored as an ordinary dev provide.
        let versions = versions_of(&ctx, producer).await;
        assert_eq!(versions.len(), 1, "{uri}: {versions:?}");
        assert!(versions[0]["trunk_provided_at"].is_null(), "{uri}");
    }
    // A no-op re-provide still warns, and still tags nothing.
    let (status, body) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("tag", json!("Ghost"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");

    for dry_run in [true, false] {
        let (status, headers, body) = send(
            &ctx,
            "GET",
            &format!(
                "/require?consumername=c&producername=svc&version=1.0.0&path=/users&method=GET&tag=Ghost&dry_run={dry_run}"
            ),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "got: {body}");
        assert_eq!(warnings(&headers), vec![unknown_tag_warning("Ghost")]);

        let (status, headers, body) = send(
            &ctx,
            "POST",
            "/require-bundle",
            Some(json!({
                "consumername": "c",
                "producername": "svc",
                "version": "1.0.0",
                "tag": "Ghost",
                "dry_run": dry_run,
                "endpoints": [{"path": "/users", "method": "GET"}]
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "got: {body}");
        assert_eq!(warnings(&headers), vec![unknown_tag_warning("Ghost")]);
    }

    // The dev graph has the edge; no stream, no branch was touched or made.
    assert_eq!(dev_edges(&ctx).await, 1);
    assert!(trunk_dependency_rows(&ctx).await.is_empty());
    assert!(branch_names(&ctx).await.is_empty());
    assert!(
        audit_streams(&ctx, "PROVIDE_SPEC")
            .await
            .iter()
            .all(Option::is_none)
    );
    assert_eq!(audit_streams(&ctx, "REQUIRE_SPEC").await, vec![None, None]);
    assert!(audit_streams(&ctx, "BRANCH_MEMBER_TAGGED").await.is_empty());

    // A conditional require answered 304 still carries the warning.
    let (_, headers, _) = send(
        &ctx,
        "GET",
        "/require?consumername=c&producername=svc&version=1.0.0&path=/users&method=GET&tag=Ghost&dry_run=true",
        None,
    )
    .await;
    let etag = headers.get("etag").unwrap().clone();
    let request = Request::builder()
        .method("GET")
        .uri("/require?consumername=c&producername=svc&version=1.0.0&path=/users&method=GET&tag=Ghost&dry_run=true")
        .header("Authorization", format!("Bearer {}", ctx.token))
        .header("If-None-Match", etag)
        .body(Body::empty())
        .unwrap();
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        warnings(response.headers()),
        vec![unknown_tag_warning("Ghost")]
    );

    // A plain call carries no warning at all.
    let (status, headers, _) = send(
        &ctx,
        "GET",
        "/require?consumername=c&producername=svc&version=1.0.0&path=/users&method=GET&dry_run=true",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(warnings(&headers).is_empty());
}

#[tokio::test]
async fn a_non_ascii_tag_name_is_escaped_in_the_warning() {
    let ctx = setup().await;
    let (status, headers, body) = send(
        &ctx,
        "POST",
        "/provide",
        Some(json!({
            "producername": "svc",
            "openapi_yaml": spec("1.0.0"),
            "stability": "snapshot",
            "tag": "Größe",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    assert_eq!(
        warnings(&headers),
        vec![
            "no sanshain-branch 'Gr\\u{00F6}\\u{00DF}e' - this build was not recorded in a release graph"
                .to_string()
        ]
    );
    assert!(headers["sanshain-warning"].to_str().is_ok(), "plain ASCII");
}

#[tokio::test]
async fn tagged_require_updates_only_its_branch() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.1.0"), &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;

    // Hotfix: the branch pin moves to 1.1.0; trunk stays at 1.0.0.
    let (status, _, body) = send(
        &ctx,
        "GET",
        "/require?consumername=webapp&producername=svc&version=1.1.0&path=/users&method=GET&tag=R",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    let branch = branch_graph(&ctx, "R").await;
    assert_eq!(branch.len(), 1, "got: {branch:?}");
    assert_eq!(branch[0]["version"], "1.1.0");
    let trunk = trunk_graph(&ctx).await;
    assert_eq!(trunk[0]["version"], "1.0.0", "trunk must be untouched");

    // The branch keeps its own history: close + insert.
    let rows: Vec<(Option<String>,)> =
        sqlx::query_as("SELECT valid_to FROM branch_dependencies ORDER BY id")
            .fetch_all(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(rows.len(), 2, "got: {rows:?}");
    assert!(rows[0].0.is_some() && rows[1].0.is_none(), "got: {rows:?}");
}

#[tokio::test]
async fn tagged_provide_marks_the_member_version() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;

    let (status, body) =
        provide_with(&ctx, "svc", "ga", &spec("1.0.1"), &[("tag", json!("R"))]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");

    let rows: Vec<(i64, i64, i64, Option<String>)> = sqlx::query_as(
        "SELECT major, minor, patch, valid_to FROM branch_member_versions ORDER BY id",
    )
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1, "got: {rows:?}");
    assert_eq!((rows[0].0, rows[0].1, rows[0].2), (1, 0, 1));
    assert!(rows[0].3.is_none());

    // The trunk marker is NOT set by a tagged provide.
    let versions = versions_of(&ctx, "svc").await;
    let v101 = versions.iter().find(|v| v["version"] == "1.0.1").unwrap();
    assert!(v101["trunk_provided_at"].is_null(), "got: {v101}");
}

// ---------------------------------------------------------------------------
// #38 — sanshain-branch rename and delete (admin bar)
// ---------------------------------------------------------------------------

/// A user holding exactly the `releaser` role — may create branches but is
/// below the admin bar for rename/delete.
#[cfg(test)]
async fn releaser_token(ctx: &TestContext) -> String {
    let repo = SqliteSpecRepository::new(ctx.pool.clone());
    let hash = services::hash_password("rel-pass").unwrap();
    let user = repo.create_user("rel", &hash, true).await.unwrap();
    repo.grant_user_role(user.id, "releaser").await.unwrap();
    repo.create_session(user.id, "2099-12-31T23:59:59")
        .await
        .unwrap()
        .token
}

#[cfg(test)]
async fn send_as(
    ctx: &TestContext,
    token: &str,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("Authorization", format!("Bearer {token}"));
    let request = match body {
        Some(json) => builder
            .header("Content-Type", "application/json")
            .body(Body::from(serde_json::to_vec(&json).unwrap()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let response = ctx.app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn branch_rename_is_admin_gated_and_identity_survives() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;
    send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Other"})),
    )
    .await;

    // A releaser may create, but not rename.
    let rel = releaser_token(&ctx).await;
    let (status, _) = send_as(
        &ctx,
        &rel,
        "PUT",
        "/admin/branches/R",
        Some(json!({"new_name": "Maribou"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Collision with a live name → 409; unknown branch → 404.
    let (status, _, _) = send(
        &ctx,
        "PUT",
        "/admin/branches/R",
        Some(json!({"new_name": "Other"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _, _) = send(
        &ctx,
        "PUT",
        "/admin/branches/Ghost",
        Some(json!({"new_name": "X"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The admin renames; membership survives (id-based), old name 404s.
    let (status, _, body) = send(
        &ctx,
        "PUT",
        "/admin/branches/R",
        Some(json!({"new_name": "Maribou"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let graph = branch_graph(&ctx, "Maribou").await;
    assert_eq!(graph.len(), 1, "membership survives the rename: {graph:?}");
    let (status, _, _) = send(&ctx, "GET", "/admin/branches/R/graph", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Audited with old and new name.
    let audit: Vec<(String,)> =
        sqlx::query_as("SELECT details FROM audit_logs WHERE action = 'BRANCH_RENAMED'")
            .fetch_all(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(audit.len(), 1, "got: {audit:?}");
    assert!(
        audit[0].0.contains("'R'") && audit[0].0.contains("'Maribou'"),
        "got: {}",
        audit[0].0
    );
}

#[tokio::test]
async fn branch_delete_is_admin_gated_and_frees_the_name() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;

    let rel = releaser_token(&ctx).await;
    let (status, _) = send_as(&ctx, &rel, "DELETE", "/admin/branches/R", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _, _) = send(&ctx, "DELETE", "/admin/branches/R", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = send(&ctx, "GET", "/admin/branches/R/graph", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The branch's rows are gone with it, and the name is reusable.
    let rows: Vec<(i64,)> = sqlx::query_as("SELECT COUNT(*) FROM branch_dependencies")
        .fetch_all(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(rows[0].0, 0);
    let (status, _, _) = send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;
    assert_eq!(status, StatusCode::CREATED);

    let audit: Vec<(i64,)> =
        sqlx::query_as("SELECT COUNT(*) FROM audit_logs WHERE action = 'BRANCH_DELETED'")
            .fetch_all(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(audit[0].0, 1);
}

// ---------------------------------------------------------------------------
// #35 — trunk TTL: stale trunk data is closed (never deleted)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn trunk_ttl_setting_defaults_to_90_and_roundtrips() {
    let ctx = setup().await;
    let (status, _, body) = send(&ctx, "GET", "/admin/settings/trunk-max-age", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(as_json(&body)["days"], 90);

    let (status, _, _) = send(
        &ctx,
        "POST",
        "/admin/settings/trunk-max-age",
        Some(json!({"days": 30})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = send(&ctx, "GET", "/admin/settings/trunk-max-age", None).await;
    assert_eq!(as_json(&body)["days"], 30);
}

#[tokio::test]
async fn trunk_cleanup_closes_stale_rows_and_keeps_history() {
    let ctx = setup().await;
    provide_with(
        &ctx,
        "old-svc",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true))],
    )
    .await;
    provide_with(
        &ctx,
        "fresh-svc",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true))],
    )
    .await;
    require_with(&ctx, "webapp", "old-svc", "1.0.0", "/users", "GET", true).await;
    require_with(&ctx, "webapp", "fresh-svc", "1.0.0", "/users", "GET", true).await;

    // Age one producer's trunk data far past the TTL.
    sqlx::query("UPDATE trunk_dependencies SET last_required_at = '2020-01-01T00:00:00Z' WHERE service_id = (SELECT id FROM services WHERE name = 'old-svc')")
        .execute(&ctx.pool).await.unwrap();
    sqlx::query("UPDATE spec_versions SET trunk_provided_at = '2020-01-01T00:00:00Z' WHERE service_id = (SELECT id FROM services WHERE name = 'old-svc')")
        .execute(&ctx.pool).await.unwrap();

    let (status, _, body) = send(&ctx, "POST", "/admin/cleanup/trunk", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    // The stale pin left the current view — closed, not deleted.
    let edges = trunk_graph(&ctx).await;
    assert_eq!(edges.len(), 1, "got: {edges:?}");
    assert_eq!(edges[0]["service"], "fresh-svc");
    let rows: Vec<(Option<String>,)> = sqlx::query_as(
        "SELECT valid_to FROM trunk_dependencies WHERE service_id = (SELECT id FROM services WHERE name = 'old-svc')",
    )
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1, "history preserved: {rows:?}");
    assert!(rows[0].0.is_some(), "row closed, not deleted: {rows:?}");

    // The stale trunk marker is cleared; the fresh one survives.
    let old = versions_of(&ctx, "old-svc").await;
    assert!(old[0]["trunk_provided_at"].is_null(), "got: {}", old[0]);
    let fresh = versions_of(&ctx, "fresh-svc").await;
    assert!(
        fresh[0]["trunk_provided_at"].is_string(),
        "got: {}",
        fresh[0]
    );

    // The report names the staleness boundary for the UI.
    let (_, _, body) = send(&ctx, "GET", "/report", None).await;
    assert!(
        as_json(&body)["trunk_stale_before"].is_string(),
        "got: {body}"
    );
}

// ---------------------------------------------------------------------------
// #39 — report scopes: dev (default), main, branch[@date]
// ---------------------------------------------------------------------------

#[tokio::test]
async fn report_scope_selects_the_graph() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.1.0"), &[]).await;
    // Dev activity pins 1.0.0; trunk pins 1.1.0.
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", false).await;
    require_with(&ctx, "webapp", "svc", "1.1.0", "/users", "GET", true).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;
    // The branch moves on to 1.0.0 via a hotfix; main stays at 1.1.0.
    send(
        &ctx,
        "GET",
        "/require?consumername=webapp&producername=svc&version=1.0.0&path=/users&method=GET&tag=R",
        None,
    )
    .await;

    // Default scope: dev — the recorded dependency set (both pins).
    let (_, _, body) = send(&ctx, "GET", "/report", None).await;
    let dev = as_json(&body)["dependency_graph"].as_array().unwrap().len();
    assert_eq!(dev, 2, "dev scope keeps accumulated pins");

    // Main scope: the current trunk pin set.
    let (status, _, body) = send(&ctx, "GET", "/report?scope=main", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let main = as_json(&body)["dependency_graph"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(main.len(), 1, "got: {main:?}");
    assert_eq!(main[0]["version"], "1.1.0");

    // Branch scope: the branch's current pins.
    let (status, _, body) = send(&ctx, "GET", "/report?scope=R", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let branch = as_json(&body)["dependency_graph"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(branch.len(), 1, "got: {branch:?}");
    assert_eq!(branch[0]["version"], "1.0.0");

    // Unknown branch scope → 404; the markdown report is scoped too.
    let (status, _, _) = send(&ctx, "GET", "/report?scope=Ghost", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, md) = send(&ctx, "GET", "/report/markdown?scope=main", None).await;
    assert!(md.contains("1.1.0") && !md.contains("1.0.0"), "got: {md}");
}

// ---------------------------------------------------------------------------
// #37 — dangling branch references and delete-version warnings
// ---------------------------------------------------------------------------

#[tokio::test]
async fn delete_version_warning_names_referencing_branches() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Maribou"})),
    )
    .await;

    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/producers/svc/versions/openapi/1.0.0/dependents",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let dependents = as_json(&body);
    let names: Vec<&str> = dependents
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d.as_str().unwrap())
        .collect();
    assert!(names.contains(&"webapp"), "got: {names:?}");
    assert!(
        names.iter().any(|n| n.contains("Maribou")),
        "branch reference must be named: {names:?}"
    );
}

#[tokio::test]
async fn dangling_branch_reference_is_marked_and_heals_on_reprovide() {
    let ctx = setup().await;
    let doc = spec("1.0.0");
    provide_with(&ctx, "svc", "snapshot", &doc, &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;

    let graph = branch_graph(&ctx, "R").await;
    assert_eq!(graph[0]["dangling"], Value::Null, "got: {}", graph[0]);

    // Delete the version: the branch keeps the reference, visibly dangling.
    let (status, _, _) = send(
        &ctx,
        "DELETE",
        "/admin/producers/svc/versions/openapi/1.0.0",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let graph = branch_graph(&ctx, "R").await;
    assert_eq!(graph.len(), 1, "reference survives: {graph:?}");
    assert_eq!(graph[0]["dangling"], true, "got: {}", graph[0]);

    // Re-providing the number heals the reference automatically.
    provide_with(&ctx, "svc", "snapshot", &doc, &[]).await;
    let graph = branch_graph(&ctx, "R").await;
    assert_eq!(graph[0]["dangling"], Value::Null, "got: {}", graph[0]);
}

// ---------------------------------------------------------------------------
// #41 — audit stream stamping and filter
// ---------------------------------------------------------------------------

#[tokio::test]
async fn audit_entries_carry_their_stream_and_filter_by_it() {
    let ctx = setup().await;
    provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true))],
    )
    .await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.1.0"), &[]).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;
    provide_with(&ctx, "svc", "ga", &spec("1.0.1"), &[("tag", json!("R"))]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;

    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT action, stream FROM audit_logs WHERE action IN ('PROVIDE_SPEC', 'REQUIRE_SPEC') ORDER BY id",
    )
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 4, "got: {rows:?}");
    assert_eq!(rows[0].1.as_deref(), Some("trunk"));
    assert_eq!(rows[1].1, None, "plain provide carries no stream: {rows:?}");
    assert_eq!(rows[2].1.as_deref(), Some("R"));
    assert_eq!(rows[3].1.as_deref(), Some("trunk"));

    // The timeline filters by stream.
    let (status, _, body) = send(&ctx, "GET", "/api/audit/timeline?stream=R", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let entries = as_json(&body);
    let actions: Vec<&str> = entries
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, vec!["PROVIDE_SPEC"], "got: {entries}");
    assert_eq!(entries[0]["stream"], "R");
}

// ---------------------------------------------------------------------------
// #40 — timeline: the main graph at any date, with change markers
// ---------------------------------------------------------------------------

#[tokio::test]
async fn trunk_graph_is_reconstructable_at_a_date_with_change_markers() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.1.0"), &[]).await;

    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let mid = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    require_with(&ctx, "webapp", "svc", "1.1.0", "/users", "GET", true).await;

    // At `mid`, the main graph pinned 1.0.0; now it pins 1.1.0.
    let (status, _, body) = send(
        &ctx,
        "GET",
        &format!("/admin/trunk/graph?at={}", mid.replace(':', "%3A")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let at_mid = as_json(&body);
    assert_eq!(at_mid.as_array().unwrap().len(), 1, "got: {at_mid}");
    assert_eq!(at_mid[0]["version"], "1.0.0");
    let (_, _, body) = send(&ctx, "GET", "/admin/trunk/graph", None).await;
    assert_eq!(as_json(&body)[0]["version"], "1.1.0");

    // The timeline lists the change instants (open + close events).
    let (status, _, body) = send(&ctx, "GET", "/admin/trunk/timeline", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let dates = as_json(&body);
    let dates = dates.as_array().unwrap();
    assert!(dates.len() >= 2, "got: {dates:?}");
    // Sorted ascending, RFC 3339.
    let strs: Vec<&str> = dates.iter().map(|d| d["at"].as_str().unwrap()).collect();
    // Each mark says what changed then (san-1067).
    for mark in dates {
        assert!(
            !mark["changes"].as_array().unwrap().is_empty(),
            "got: {mark}"
        );
        assert_eq!(mark["more"], 0, "got: {mark}");
    }
    let mut sorted = strs.clone();
    sorted.sort();
    assert_eq!(strs, sorted);

    // `from` and `to` cut the list at `mid`, both inclusive.
    let mid_q = mid.replace(':', "%3A");
    let ranged = |query: String| {
        let ctx = &ctx;
        async move {
            let (status, _, body) =
                send(ctx, "GET", &format!("/admin/trunk/timeline?{query}"), None).await;
            assert_eq!(status, StatusCode::OK, "got: {body}");
            as_json(&body)
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d["at"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        }
    };
    let before: Vec<String> = strs
        .iter()
        .filter(|d| **d <= mid.as_str())
        .map(|d| d.to_string())
        .collect();
    let after: Vec<String> = strs
        .iter()
        .filter(|d| **d >= mid.as_str())
        .map(|d| d.to_string())
        .collect();
    assert!(!before.is_empty() && !after.is_empty(), "got: {strs:?}");
    assert_eq!(ranged(format!("to={mid_q}")).await, before);
    assert_eq!(ranged(format!("from={mid_q}")).await, after);
    // A start after the end is refused.
    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/trunk/timeline?from=2026-03-01T00%3A00%3A00Z&to=2026-02-01T00%3A00%3A00Z",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "got: {body}");

    // A branch has its own timeline endpoint, with the same range.
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;
    let (status, _, body) = send(&ctx, "GET", "/admin/branches/R/timeline", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert!(!as_json(&body).as_array().unwrap().is_empty());
    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/branches/R/timeline?to=2000-01-01T00%3A00%3A00Z",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert!(as_json(&body).as_array().unwrap().is_empty(), "got: {body}");
}

// ---------------------------------------------------------------------------
// #42 — reverse lookup and scoped-export stamping
// ---------------------------------------------------------------------------

#[tokio::test]
async fn producer_branch_memberships_answer_the_reverse_lookup() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Maribou"})),
    )
    .await;
    send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({"name": "Nightjar"})),
    )
    .await;

    let (status, _, body) =
        send(&ctx, "GET", "/admin/producers/svc/branch-memberships", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let memberships = as_json(&body);
    let rows = memberships.as_array().unwrap();
    assert_eq!(rows.len(), 2, "got: {rows:?}");
    let branches: Vec<&str> = rows.iter().map(|m| m["branch"].as_str().unwrap()).collect();
    assert!(branches.contains(&"Maribou") && branches.contains(&"Nightjar"));
    assert_eq!(rows[0]["version"], "1.0.0");
}

#[tokio::test]
async fn scoped_markdown_report_names_its_scope() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;

    let (_, _, md) = send(&ctx, "GET", "/report/markdown?scope=main", None).await;
    assert!(md.contains("Scope: main"), "got: {md}");
    let (_, _, md) = send(&ctx, "GET", "/report/markdown", None).await;
    assert!(
        !md.contains("Scope:"),
        "unscoped report stays unchanged: {md}"
    );
}

// ---------------------------------------------------------------------------
// #43 — diff between any two (graph, date) selections
// ---------------------------------------------------------------------------

#[tokio::test]
async fn graph_diff_names_added_removed_and_changed_pins() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.1.0"), &[]).await;
    require_with(&ctx, "webapp", "svc", "1.0.0", "/users", "GET", true).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;
    // Trunk moves on; the branch keeps 1.0.0.
    require_with(&ctx, "webapp", "svc", "1.1.0", "/users", "GET", true).await;
    // And trunk gains a second consumer the branch never saw.
    require_with(&ctx, "mobile", "svc", "1.1.0", "/users", "GET", true).await;

    let (status, _, body) = send(&ctx, "GET", "/admin/graph/diff?left=R&right=main", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let diff = as_json(&body);
    assert_eq!(diff["left"], "R");
    assert_eq!(diff["right"], "main");

    let changed = diff["pins_changed"].as_array().unwrap();
    assert_eq!(changed.len(), 1, "got: {changed:?}");
    assert_eq!(changed[0]["client"], "webapp");
    assert_eq!(changed[0]["from"], "1.0.0");
    assert_eq!(changed[0]["to"], "1.1.0");

    let added = diff["pins_added"].as_array().unwrap();
    assert_eq!(added.len(), 1, "got: {added:?}");
    assert_eq!(added[0]["client"], "mobile");
    assert!(diff["pins_removed"].as_array().unwrap().is_empty());

    // Same selection twice: explicitly no differences.
    let (_, _, body) = send(&ctx, "GET", "/admin/graph/diff?left=main&right=main", None).await;
    let diff = as_json(&body);
    assert!(diff["pins_changed"].as_array().unwrap().is_empty());
    assert!(diff["pins_added"].as_array().unwrap().is_empty());
    assert!(diff["pins_removed"].as_array().unwrap().is_empty());

    // Unknown branch → 404.
    let (status, _, _) = send(&ctx, "GET", "/admin/graph/diff?left=Ghost&right=main", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// Review fixes — reserved branch names, instant normalization, dangling pins
// in the main view, and the shared report selector grammar
// ---------------------------------------------------------------------------

#[tokio::test]
async fn reserved_graph_names_cannot_name_a_branch() {
    let ctx = setup().await;
    for name in ["main", "dev", "trunk"] {
        let (status, _, body) = send(
            &ctx,
            "POST",
            "/admin/branches",
            Some(json!({ "name": name })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "got: {body}");
        assert!(body.contains("reserved"), "got: {body}");
    }

    // Renaming an existing branch into a reserved name is refused the same way.
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "rel-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");
    let (status, _, body) = send(
        &ctx,
        "PUT",
        "/admin/branches/rel-1",
        Some(json!({ "new_name": "main" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "got: {body}");
}

#[tokio::test]
async fn timeline_instants_normalize_offset_and_precision() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );

    let (status, _, body) = send(&ctx, "GET", "/admin/trunk/graph", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let pins = as_json(&body);
    let valid_from = pins[0]["valid_from"].as_str().unwrap().to_string();
    assert!(valid_from.ends_with('Z'), "got: {valid_from}");

    // The exact pin instant, expressed with a -02:00 offset and with
    // millisecond precision: both name the same instant as the stored Z form,
    // so both must select the pin (valid_from <= at).
    let offset_form = chrono::DateTime::parse_from_rfc3339(&valid_from)
        .unwrap()
        .with_timezone(&chrono::FixedOffset::west_opt(2 * 3600).unwrap())
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    let millis_form = format!("{}.000Z", valid_from.trim_end_matches('Z'));
    for at in [offset_form.as_str(), millis_form.as_str()] {
        let (status, _, body) =
            send(&ctx, "GET", &format!("/admin/trunk/graph?at={at}"), None).await;
        assert_eq!(status, StatusCode::OK, "at={at}: {body}");
        let pins = as_json(&body);
        assert_eq!(pins.as_array().unwrap().len(), 1, "at={at}: {pins}");
        assert_eq!(pins[0]["version"], "1.0.0", "at={at}");
    }

    // A non-date instant is a 400, not a silently empty graph.
    let (status, _, body) = send(&ctx, "GET", "/admin/trunk/graph?at=banana", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "got: {body}");
}

#[tokio::test]
async fn deleted_version_is_dangling_in_the_main_graph_too() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );

    let (status, _, body) = send(
        &ctx,
        "DELETE",
        "/admin/producers/svc/versions/openapi/1.0.0",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    // The admin main-graph endpoint and the report's trunk graph both mark
    // the pin dangling — a deleted version must look broken in every view.
    let (status, _, body) = send(&ctx, "GET", "/admin/trunk/graph", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(as_json(&body)[0]["dangling"], true, "got: {body}");
    let report_pins = trunk_graph(&ctx).await;
    assert_eq!(report_pins[0]["dangling"], true, "got: {report_pins:?}");
}

#[tokio::test]
async fn report_scope_speaks_the_shared_selector_grammar() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );

    // main@instant reads the trunk graph as it was — the same grammar the
    // diff endpoint speaks, offsets normalized into the stored UTC form.
    let (status, _, body) = send(
        &ctx,
        "GET",
        "/report?scope=main@2100-01-01T02:00:00%2B02:00",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let report = as_json(&body);
    assert_eq!(report["scope_label"], "main@2100-01-01T00:00:00Z");
    assert_eq!(report["dependency_graph"].as_array().unwrap().len(), 1);

    // Before the pin existed: an empty graph, not an error.
    let (status, _, body) =
        send(&ctx, "GET", "/report?scope=main@2000-01-01T00:00:00Z", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert!(
        as_json(&body)["dependency_graph"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // The dev scope has no timeline — refused, not misread as a branch name.
    let (status, _, body) = send(&ctx, "GET", "/report?scope=dev@2100-01-01T00:00:00Z", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "got: {body}");
}

// ---------------------------------------------------------------------------
// Review fixes, round 2 — dry-run purity, tagged no-op auditing, CSV stream
// ---------------------------------------------------------------------------

#[tokio::test]
async fn dry_run_reprovide_does_not_refresh_snapshot_expiry() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;

    // Backdate the entry so the assertion cannot pass by second-precision
    // coincidence: a refresh would have to overwrite this exact stamp.
    const BACKDATED: &str = "2020-01-01T00:00:00Z";
    sqlx::query("UPDATE spec_versions SET updated_at = ?")
        .bind(BACKDATED)
        .execute(&ctx.pool)
        .await
        .unwrap();

    // A dry run of byte-identical content: validation only, nothing written.
    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("dry_run", json!(true))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let updated_at: String = sqlx::query_scalar("SELECT updated_at FROM spec_versions")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(
        updated_at, BACKDATED,
        "a dry run must not extend the snapshot's use-based expiry"
    );

    // The real re-provide is what keeps a nightly-rebuilt snapshot alive.
    let (status, _) = provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let updated_at: String = sqlx::query_scalar("SELECT updated_at FROM spec_versions")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_ne!(
        updated_at, BACKDATED,
        "a real no-op re-provide must still count as provided"
    );
}

#[tokio::test]
async fn tagging_an_unchanged_version_onto_a_branch_is_audited() {
    let ctx = setup().await;
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "rel-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");

    // Provide first without a tag, then tag the *identical* content: the
    // second call changes no endpoint but does mutate the release graph.
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("tag", json!("rel-1"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // ADR-0005: "who changed rel-1, when?" is one filtered query.
    let (status, _, body) = send(&ctx, "GET", "/api/audit/timeline?stream=rel-1", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let entries = as_json(&body);
    let entries = entries.as_array().unwrap();
    assert!(
        entries
            .iter()
            .any(|e| e["action"] == "BRANCH_MEMBER_TAGGED" && e["service"] == "svc"),
        "the tagged no-op must appear in the branch's stream: {entries:?}"
    );
}

#[tokio::test]
async fn audit_csv_export_carries_the_stream_column() {
    let ctx = setup().await;
    provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true))],
    )
    .await;

    let (status, _, body) = send(&ctx, "GET", "/admin/observability/audit-logs/export", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let mut lines = body.lines();
    assert_eq!(
        lines.next().unwrap(),
        "id,timestamp,username,action,details,service,version,action_type,stream"
    );
    assert!(
        lines.any(|l| l.contains("PROVIDE_SPEC") && l.ends_with("\"trunk\"")),
        "the trunk provide's stream must survive the export: {body}"
    );
}

// ---------------------------------------------------------------------------
// Review fixes, round 3 — selector errors, participant deletes, CSV escaping
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_date_typo_on_a_built_in_selector_reports_the_date() {
    let ctx = setup().await;
    // 'main' is reserved, so this cannot be a branch name — the answer must
    // name the malformed instant, not send the caller hunting for a branch.
    let (status, _, body) = send(&ctx, "GET", "/report?scope=main@2026-13-45", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "got: {body}");
    assert!(body.contains("instant"), "got: {body}");

    let (status, _, body) = send(
        &ctx,
        "GET",
        "/admin/graph/diff?left=main@nonsense&right=main",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "got: {body}");

    // An unknown *branch* still reports the branch, not a date.
    let (status, _, body) = send(&ctx, "GET", "/report?scope=ghost@candidate", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "got: {body}");
    assert!(body.contains("ghost@candidate"), "got: {body}");
}

#[tokio::test]
async fn a_release_graph_blocks_deleting_its_participants() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "rel-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");

    // Both sides of a recorded edge are protected, and the refusal names the
    // release cut so the admin knows what to retire first.
    for target in ["consumers/web", "producers/svc"] {
        let (status, _, body) = send(&ctx, "DELETE", &format!("/admin/{target}"), None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{target} got: {body}");
        assert!(body.contains("rel-1"), "{target} got: {body}");
    }

    // Trunk presence alone does not block: with the branch gone the same
    // delete succeeds, even though the trunk pin still references it.
    let (status, _, body) = send(&ctx, "DELETE", "/admin/branches/rel-1", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "got: {body}");
    let (status, _, body) = send(&ctx, "DELETE", "/admin/consumers/web", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(as_json(&body)["deleted"], "web");
}

#[tokio::test]
async fn audit_csv_escapes_quotes_in_the_stream_column() {
    let ctx = setup().await;
    // Branch names are not charset-restricted, so a quote is reachable.
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "he\"llo" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("tag", json!("he\"llo"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let (status, _, body) = send(&ctx, "GET", "/admin/observability/audit-logs/export", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert!(
        body.contains("\"he\"\"llo\""),
        "the stream column must double its quotes like its siblings: {body}"
    );
    // Every row keeps the same column count — an unescaped quote would shift it.
    for line in body.lines() {
        assert_eq!(
            line.matches('"').count() % 2,
            0,
            "unbalanced quotes in row: {line}"
        );
    }
}

#[tokio::test]
async fn a_deleted_participant_leaves_the_main_graph_but_keeps_its_timeline() {
    // The participant's pin rows used to
    // cascade away on delete, erasing the timeline. Now they are denormalized
    // by value — the delete closes the open pin (so the participant leaves the
    // *current* main graph) but every row survives, so a past-instant query
    // still reconstructs the era when the participant was active.
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );

    // Backdate the pin so its live interval has real width — otherwise the
    // delete closes it in the same second it was created and no instant falls
    // strictly inside (second-precision stamps).
    sqlx::query("UPDATE trunk_dependencies SET valid_from = '2020-01-01T00:00:00Z'")
        .execute(&ctx.pool)
        .await
        .unwrap();

    let (status, _, body) = send(&ctx, "DELETE", "/admin/consumers/web", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    // The row survives (history), now closed.
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trunk_dependencies")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(total, 1, "the pin row must survive the participant delete");
    let open: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM trunk_dependencies WHERE valid_to IS NULL")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(open, 0, "the delete must close the open pin");
    // The denormalized name is what makes the surviving row readable.
    let name: String = sqlx::query_scalar("SELECT client_name FROM trunk_dependencies LIMIT 1")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(name, "web");

    // Current main graph: the deleted consumer is gone.
    let (status, _, body) = send(&ctx, "GET", "/admin/trunk/graph", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert!(
        as_json(&body).as_array().unwrap().is_empty(),
        "the deleted consumer must leave the current graph: {body}"
    );

    // Timeline at an instant strictly inside the live interval: still there.
    let (status, _, body) = send(
        &ctx,
        "GET",
        &format!(
            "/admin/trunk/graph?at={}",
            urlencoding("2020-06-01T00:00:00Z")
        ),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let past = as_json(&body);
    assert_eq!(
        past.as_array().unwrap().len(),
        1,
        "history preserved: {body}"
    );
    assert_eq!(past[0]["client"], "web");
    assert_eq!(past[0]["service"], "svc");
}

#[cfg(test)]
fn urlencoding(s: &str) -> String {
    s.replace(':', "%3A").replace('+', "%2B")
}

#[tokio::test]
async fn a_tag_only_producer_still_counts_as_a_branch_reference() {
    let ctx = setup().await;
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "rel-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");

    // A hotfix Provide tagged into the branch, with nothing pinning it yet:
    // the producer's only presence is the member-version row.
    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("tag", json!("rel-1"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    // Presence via the member-version row alone must still block the delete.
    let (status, _, body) = send(&ctx, "DELETE", "/admin/producers/svc", None).await;
    assert_eq!(status, StatusCode::CONFLICT, "got: {body}");
    assert!(body.contains("rel-1"), "got: {body}");
}

#[tokio::test]
async fn a_scoped_report_carries_no_present_tense_trunk_block() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );

    // The dev scope is the live view and keeps the trunk block.
    let (status, _, body) = send(&ctx, "GET", "/report", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let dev = as_json(&body);
    assert_eq!(dev["trunk_graph"].as_array().unwrap().len(), 1);
    assert!(dev["trunk_stale_before"].is_string());

    // A scoped report must not ship today's trunk edges beside a past label.
    for scope in ["main", "main@2100-01-01T00:00:00Z"] {
        let (status, _, body) = send(&ctx, "GET", &format!("/report?scope={scope}"), None).await;
        assert_eq!(status, StatusCode::OK, "{scope} got: {body}");
        let report = as_json(&body);
        assert!(
            report["trunk_graph"].as_array().unwrap().is_empty(),
            "{scope} must not carry a trunk graph: {body}"
        );
        assert!(report["trunk_stale_before"].is_null(), "{scope}: {body}");
        // The scope's own edges are still there.
        assert_eq!(report["dependency_graph"].as_array().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn a_tag_provide_alone_puts_a_marker_on_the_branch_timeline() {
    let ctx = setup().await;
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "rel-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");

    // A hotfix tagged into the branch, with no tagged require alongside it:
    // the branch moved, so the slider must offer that instant.
    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("tag", json!("rel-1"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let (status, _, body) = send(&ctx, "GET", "/admin/branches/rel-1/timeline", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let marks = as_json(&body);
    assert_eq!(
        marks.as_array().unwrap().len(),
        1,
        "the member-version change must be a timeline marker: {body}"
    );
}

#[tokio::test]
async fn a_spec_with_two_spellings_of_one_endpoint_is_refused() {
    let ctx = setup().await;
    // OpenAPI forbids templated paths that differ only in the parameter name:
    // they are the same endpoint, and no Consumer could say which it pinned.
    let ambiguous = "openapi: 3.0.3\ninfo:\n  title: T\n  version: 1.0.0\npaths:\n  /users/{id}:\n    get:\n      responses:\n        '200':\n          description: OK\n  /users/{userId}:\n    get:\n      responses:\n        '200':\n          description: OK\n";
    let (status, body) = provide_with(&ctx, "svc", "snapshot", ambiguous, &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "got: {body}");
    let msg = body["error"].as_str().unwrap_or_default();
    assert!(msg.contains("/users/{id}"), "got: {msg}");
    assert!(msg.contains("/users/{userId}"), "got: {msg}");

    // Nothing was stored — the producer does not exist.
    let (status, _, _) = send(&ctx, "GET", "/admin/producers/svc/versions", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A trailing slash is the same collision.
    let slashy = "openapi: 3.0.3\ninfo:\n  title: T\n  version: 1.0.0\npaths:\n  /users:\n    get:\n      responses:\n        '200':\n          description: OK\n  /users/:\n    get:\n      responses:\n        '200':\n          description: OK\n";
    let (status, _) = provide_with(&ctx, "svc2", "snapshot", slashy, &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Distinct endpoints are unaffected.
    let fine = "openapi: 3.0.3\ninfo:\n  title: T\n  version: 1.0.0\npaths:\n  /users/{id}:\n    get:\n      responses:\n        '200':\n          description: OK\n  /orders/{id}:\n    get:\n      responses:\n        '200':\n          description: OK\n";
    let (status, _) = provide_with(&ctx, "svc3", "snapshot", fine, &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED);
}

#[tokio::test]
async fn a_respelled_path_diffs_as_a_version_change_not_a_swap() {
    let ctx = setup().await;
    // Each version is valid on its own; only the parameter's name differs
    // between them, so the pin store sees one endpoint moving version.
    let v1 = "openapi: 3.0.3\ninfo:\n  title: T\n  version: 1.0.0\npaths:\n  /users/{id}:\n    get:\n      responses:\n        '200':\n          description: OK\n";
    let v2 = "openapi: 3.0.3\ninfo:\n  title: T\n  version: 2.0.0\npaths:\n  /users/{userId}:\n    get:\n      responses:\n        '200':\n          description: OK\n";
    provide_with(&ctx, "svc", "snapshot", v1, &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users/{id}", "GET", true).await,
        StatusCode::OK
    );
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "rel-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");

    provide_with(&ctx, "svc", "snapshot", v2, &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "2.0.0", "/users/{userId}", "GET", true).await,
        StatusCode::OK
    );

    let (status, _, body) =
        send(&ctx, "GET", "/admin/graph/diff?left=rel-1&right=main", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let diff = as_json(&body);
    let changed = diff["pins_changed"].as_array().unwrap();
    assert_eq!(changed.len(), 1, "one pin moved version: {body}");
    assert_eq!(changed[0]["from"], "1.0.0");
    assert_eq!(changed[0]["to"], "2.0.0");
    assert!(
        diff["pins_added"].as_array().unwrap().is_empty(),
        "a respelling is not a new dependency: {body}"
    );
    assert!(
        diff["pins_removed"].as_array().unwrap().is_empty(),
        "a respelling is not a dropped dependency: {body}"
    );
}

#[tokio::test]
async fn the_schema_enforces_one_open_row_per_pin_key() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );
    let rows = trunk_dependency_rows(&ctx).await;
    assert_eq!(rows.len(), 1, "got: {rows:?}");

    // The writers' check-then-insert is no longer the only thing keeping the
    // invariant: a second open row for the same key is rejected by the schema,
    // which is what makes the Postgres race unreachable rather than unlikely.
    let dup = sqlx::query(
        "INSERT INTO trunk_dependencies \
         (client_id, service_id, api_type, path, normalized_path, method, major, minor, patch, valid_from, last_required_at) \
         SELECT client_id, service_id, api_type, path, normalized_path, method, major, minor, patch, valid_from, last_required_at \
         FROM trunk_dependencies WHERE valid_to IS NULL",
    )
    .execute(&ctx.pool)
    .await;
    assert!(dup.is_err(), "a duplicate open row must be rejected");

    // A *closed* duplicate is still allowed — that is the timeline.
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );
    let rows = trunk_dependency_rows(&ctx).await;
    assert_eq!(rows.len(), 1, "an identical re-require refreshes: {rows:?}");
}

#[cfg(test)]
async fn audit_count_for(ctx: &TestContext, stream: &str) -> usize {
    let (status, _, body) = send(
        ctx,
        "GET",
        &format!("/api/audit/timeline?stream={stream}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    as_json(&body).as_array().unwrap().len()
}

#[tokio::test]
async fn renaming_a_branch_keeps_its_audit_history_findable() {
    let ctx = setup().await;
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "rel-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");

    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    let (status, _) = provide_with(
        &ctx,
        "svc",
        "snapshot",
        &spec("1.0.0"),
        &[("tag", json!("rel-1"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    assert_eq!(
        audit_count_for(&ctx, "rel-1").await,
        1,
        "recorded under its name"
    );

    // ADR-0005: identity is the id, so the history follows the rename.
    let (status, _, body) = send(
        &ctx,
        "PUT",
        "/admin/branches/rel-1",
        Some(json!({ "new_name": "release-maribou" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(
        audit_count_for(&ctx, "release-maribou").await,
        1,
        "the branch's history must answer under its current name"
    );

    // Trunk is not a branch and keeps matching by label.
    assert_eq!(audit_count_for(&ctx, "trunk").await, 0);
}

#[tokio::test]
async fn expired_sessions_and_tokens_are_reclaimed() {
    let ctx = setup().await;
    // A session that has already lapsed, alongside the live one from setup.
    sqlx::query("INSERT INTO sessions (user_id, token, expires_at) SELECT user_id, 'stale-token', '2000-01-01T00:00:00Z' FROM sessions LIMIT 1")
        .execute(&ctx.pool)
        .await
        .unwrap();
    let before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(before, 2);

    // The API-token half of the same cleanup: #14 asks for both, and a test
    // that only covers sessions would pass while tokens accumulated forever.
    sqlx::query(
        "INSERT INTO api_tokens (id, user_id, name, token_hash, created_at, expires_at) \
         SELECT 'stale-id', user_id, 'stale', 'stale-hash', '2000-01-01T00:00:00Z', '2000-01-02T00:00:00Z' \
         FROM sessions LIMIT 1",
    )
    .execute(&ctx.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO api_tokens (id, user_id, name, token_hash, created_at, expires_at) \
         SELECT 'live-id', user_id, 'live', 'live-hash', '2000-01-01T00:00:00Z', '2099-01-01T00:00:00Z' \
         FROM sessions LIMIT 1",
    )
    .execute(&ctx.pool)
    .await
    .unwrap();

    let repo = SqliteSpecRepository::new(ctx.pool.clone());
    let removed = services::cleanup_expired_credentials(&repo).await.unwrap();
    assert_eq!(removed, 2, "the lapsed session and the lapsed token go");

    let tokens: Vec<String> = sqlx::query_scalar("SELECT id FROM api_tokens ORDER BY id")
        .fetch_all(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(
        tokens,
        vec!["live-id".to_string()],
        "the live token survives"
    );

    let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(after, 1);

    // The surviving session is still the usable one.
    let (status, _, body) = send(&ctx, "GET", "/admin/branches", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
}

#[tokio::test]
async fn deleting_a_producer_keeps_its_trunk_timeline() {
    // The producer side of #26B: delete_producer must close the producer's open
    // trunk pins (leave the current graph) while the rows survive as history.
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );
    sqlx::query("UPDATE trunk_dependencies SET valid_from = '2020-01-01T00:00:00Z'")
        .execute(&ctx.pool)
        .await
        .unwrap();

    let (status, _, body) = send(&ctx, "DELETE", "/admin/producers/svc", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    let (total, open): (i64, i64) = (
        sqlx::query_scalar("SELECT COUNT(*) FROM trunk_dependencies")
            .fetch_one(&ctx.pool)
            .await
            .unwrap(),
        sqlx::query_scalar("SELECT COUNT(*) FROM trunk_dependencies WHERE valid_to IS NULL")
            .fetch_one(&ctx.pool)
            .await
            .unwrap(),
    );
    assert_eq!(total, 1, "the pin row survives the producer delete");
    assert_eq!(open, 0, "the producer's open pin is closed");
    let sname: String = sqlx::query_scalar("SELECT service_name FROM trunk_dependencies LIMIT 1")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(sname, "svc", "the denormalized producer name is preserved");

    let (status, _, body) = send(
        &ctx,
        "GET",
        &format!(
            "/admin/trunk/graph?at={}",
            urlencoding("2020-06-01T00:00:00Z")
        ),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(
        as_json(&body).as_array().unwrap().len(),
        1,
        "history: {body}"
    );
}

#[tokio::test]
async fn a_branch_pin_survives_deleting_a_participant_it_no_longer_references() {
    // The branch side of #26B: branch_dependencies also denormalizes names and
    // no longer cascades. The 409 refusal guards a branch's *open* references,
    // so to reach a deletable state we retire the branch's open pin first (the
    // participant keeps only closed branch history), then the delete succeeds
    // and that closed history survives instead of cascading away.
    let ctx = setup().await;
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/admin/branches",
        Some(json!({ "name": "rel-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "got: {body}");

    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "web", "svc", "1.0.0", "/users", "GET", false).await,
        StatusCode::OK
    );
    // Tag the require into the branch so it holds an open branch pin.
    let uri =
        "/require?consumername=web&producername=svc&version=1.0.0&path=/users&method=GET&tag=rel-1";
    let (status, _, _) = send(&ctx, "GET", uri, None).await;
    assert_eq!(status, StatusCode::OK);

    let branch_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM branch_dependencies")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(branch_rows, 1);

    // While the branch's open pin references it, the delete is refused.
    let (status, _, _) = send(&ctx, "DELETE", "/admin/consumers/web", None).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "open branch ref blocks the delete"
    );

    // Close the branch's open pin by deleting the branch's live view is not an
    // option (that removes the row); instead close it directly to model a
    // participant left only in branch history, then delete.
    sqlx::query(
        "UPDATE branch_dependencies SET valid_to = '2026-01-01T00:00:00Z' WHERE valid_to IS NULL",
    )
    .execute(&ctx.pool)
    .await
    .unwrap();
    let (status, _, body) = send(&ctx, "DELETE", "/admin/consumers/web", None).await;
    assert_eq!(status, StatusCode::OK, "no open ref now: {body}");

    // The closed branch row survived with its denormalized name.
    let (rows, cname): (i64, String) = (
        sqlx::query_scalar("SELECT COUNT(*) FROM branch_dependencies")
            .fetch_one(&ctx.pool)
            .await
            .unwrap(),
        sqlx::query_scalar("SELECT client_name FROM branch_dependencies LIMIT 1")
            .fetch_one(&ctx.pool)
            .await
            .unwrap(),
    );
    assert_eq!(rows, 1, "the closed branch row survives the delete");
    assert_eq!(cname, "web", "its participant name is preserved by value");
}

#[tokio::test]
async fn retiring_a_protocol_family_sheds_the_capability_but_keeps_history() {
    // A producer that no longer provides AsyncAPI can
    // retire it — the messaging tag goes, its trunk pins leave the current
    // graph (history kept), its channel contract is released — while the
    // version line stays and consumers can still require the old version.
    let ctx = setup().await;
    let async_spec = "asyncapi: '2.6.0'\n\
info:\n  title: Notifier\n  version: 1.0.0\n\
channels:\n  user/signup:\n    publish:\n      message:\n        name: UserSignedUp\n        payload:\n          type: object\n          properties:\n            id: { type: string }\n";
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/provide/asyncapi",
        Some(json!({
            "producername": "notifier",
            "asyncapi_yaml": async_spec,
            "stability": "ga",
            "trunk": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");

    // Give it an open async trunk pin. Inserted directly: AsyncAPI PUB require
    // resolution has keying quirks orthogonal to what #7 does, and retire
    // closes by (service_id, api_type), so the row's exact path is immaterial.
    sqlx::query("INSERT OR IGNORE INTO clients (name) VALUES ('web')")
        .execute(&ctx.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO trunk_dependencies \
         (client_id, client_name, service_id, service_name, api_type, path, normalized_path, method, major, minor, patch, valid_from, last_required_at) \
         SELECT (SELECT id FROM clients WHERE name = 'web'), 'web', s.id, 'notifier', 'asyncapi', 'user/signup', 'user/signup', 'PUB', 1, 0, 0, '2020-01-01T00:00:00Z', '2020-01-01T00:00:00Z' \
         FROM services s WHERE s.name = 'notifier'",
    )
    .execute(&ctx.pool)
    .await
    .unwrap();

    // Preconditions: the messaging tag, a trunk pin, and a channel contract.
    let tags_before: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM service_tags WHERE tag = 'messaging'")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(tags_before, 1, "the provide auto-tagged messaging");
    let contracts_before: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM channel_message_contracts")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(contracts_before, 1, "GA registered a channel contract");

    // Retire — an ordinary provide for the family, carrying no document.
    let (status, _, body) = send(
        &ctx,
        "POST",
        "/provide/asyncapi",
        Some(json!({"producername": "notifier", "retired": true})),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    let res = as_json(&body);
    assert_eq!(res["tag_cleared"], "messaging");
    assert_eq!(res["trunk_pins_closed"], 1);
    assert_eq!(res["contracts_released"], 1);

    // Capability shed: tag gone, contract released, trunk pin left the graph.
    let tags_after: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM service_tags WHERE tag = 'messaging'")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(tags_after, 0, "the messaging tag is cleared");
    let contracts_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM channel_message_contracts")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(contracts_after, 0, "the channel contract is released");
    let open: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM trunk_dependencies WHERE valid_to IS NULL")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(open, 0, "the trunk pin left the current graph");

    // History kept: the closed pin survives, and a consumer can still require
    // the old version (the version line was not deleted).
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trunk_dependencies")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(total, 1, "the closed pin stays as history");
    // The version line was not deleted — retire keeps history, so the entry an
    // existing Consumer pins is still there to resolve.
    let versions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM spec_versions sv JOIN services s ON s.id = sv.service_id \
         WHERE s.name = 'notifier' AND sv.api_type = 'asyncapi'",
    )
    .fetch_one(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(versions, 1, "the retired family's version line is kept");
}

// ---------------------------------------------------------------------------
// Retiring is a role: releaser (what CI holds) or maintainer of the Producer
// ---------------------------------------------------------------------------

/// A plain authenticated caller may publish snapshots all day; retiring is a
/// different act — it withdraws a Producer's standing as a provider — so it is
/// gated even though it rides the same endpoint.
#[tokio::test]
async fn retire_is_refused_without_releaser_or_maintainer() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    let token = unprivileged_token(&ctx).await;

    // The same caller can provide, which is the point of the contrast.
    let (status, body) = send_as(
        &ctx,
        &token,
        "POST",
        "/provide",
        Some(json!({
            "producername": "svc",
            "openapi_yaml": spec("1.0.1"),
            "stability": "snapshot"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");

    let (status, body) = send_as(
        &ctx,
        &token,
        "POST",
        "/provide",
        Some(json!({"producername": "svc", "retired": true})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "got: {body}");
    assert!(
        body.contains("releaser") && body.contains("maintainer"),
        "the refusal names both ways in, got: {body}"
    );
}

/// The role a build pipeline already holds in order to publish GA is the role
/// that lets it retire — otherwise dropping a protocol from `sanshain.yaml`
/// could never be automated.
#[tokio::test]
async fn releaser_may_retire() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    let token = releaser_token(&ctx).await;

    let (status, body) = send_as(
        &ctx,
        &token,
        "POST",
        "/provide",
        Some(json!({"producername": "svc", "retired": true})),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");
    let res = as_json(&body);
    assert!(
        res["tag_cleared"].is_null(),
        "OpenAPI has no capability tag"
    );
    assert_eq!(res["trunk_pins_closed"], 0);
    assert_eq!(res["contracts_released"], 0);

    // The version line survives: retiring withdraws the capability, not history.
    let versions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM spec_versions sv JOIN services s ON s.id = sv.service_id \
         WHERE s.name = 'svc' AND sv.api_type = 'openapi'",
    )
    .fetch_one(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(versions, 1);
}

/// A retire is not a build, so every field that only makes sense for one is
/// refused rather than quietly dropped — honouring half of a contradictory
/// request is how a pipeline retires a family it meant to publish.
#[tokio::test]
async fn retire_refuses_publish_shaped_fields() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;

    for (label, extra) in [
        ("body", json!({"openapi_yaml": spec("1.0.1")})),
        ("stability", json!({"stability": "snapshot"})),
        ("trunk", json!({"trunk": true})),
        ("tag", json!({"tag": "R"})),
    ] {
        let mut payload = json!({"producername": "svc", "retired": true});
        for (k, v) in extra.as_object().unwrap() {
            payload[k] = v.clone();
        }
        let (status, _, body) = send(&ctx, "POST", "/provide", Some(payload)).await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "`retired` with a {label} must be refused, got: {body}"
        );
    }
}

/// A dry-run retire answers the question a PR pipeline is actually asking —
/// "would this be allowed?" — and changes nothing.
#[tokio::test]
async fn dry_run_retire_checks_permission_and_changes_nothing() {
    let ctx = setup().await;
    provide_with(&ctx, "svc", "snapshot", &spec("1.0.0"), &[]).await;

    let unprivileged = unprivileged_token(&ctx).await;
    let (status, body) = send_as(
        &ctx,
        &unprivileged,
        "POST",
        "/provide",
        Some(json!({"producername": "svc", "retired": true, "dry_run": true})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "got: {body}");

    let (status, body) = send_as(
        &ctx,
        &releaser_token(&ctx).await,
        "POST",
        "/provide",
        Some(json!({"producername": "svc", "retired": true, "dry_run": true})),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "got: {body}");

    let audits: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM audit_logs WHERE action = 'RETIRE_PROTOCOL'")
            .fetch_one(&ctx.pool)
            .await
            .unwrap();
    assert_eq!(audits, 0, "a dry run is not an event worth recording");
}

// ---------------------------------------------------------------------------
// The graph scope: producers in a scope at an instant, with version lines
// ---------------------------------------------------------------------------

#[cfg(test)]
async fn scope_producers(ctx: &TestContext, scope: &str) -> Vec<Value> {
    let (status, _, body) = send(
        ctx,
        "GET",
        &format!("/admin/graph/scope?scope={}", scope.replace(':', "%3A")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let data = as_json(&body);
    assert!(data["harvested_subscriptions"].is_array(), "got: {data}");
    data["producers"].as_array().unwrap().clone()
}

#[cfg(test)]
fn names(producers: &[Value]) -> Vec<&str> {
    producers
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn graph_scope_lists_the_producers_of_main_and_branches_live_and_past() {
    let ctx = setup().await;
    let trunk = [("trunk", json!(true))];
    provide_with(&ctx, "early", "ga", &spec("1.4.0"), &trunk).await;
    provide_with(&ctx, "dev-only", "snapshot", &spec("0.1.0"), &[]).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let mid = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    provide_with(&ctx, "late", "snapshot", &spec("2.0.0"), &trunk).await;
    provide_with(&ctx, "hotfix", "ga", &spec("1.0.1"), &[("tag", json!("R"))]).await;

    // Dev: every producer with any version.
    assert_eq!(
        names(&scope_producers(&ctx, "dev").await),
        vec!["dev-only", "early", "hotfix", "late"]
    );

    // Live main: the trunk-provided ones, with their version lines.
    let main = scope_producers(&ctx, "main").await;
    assert_eq!(names(&main), vec!["early", "late"]);
    let line = &main[0]["versions"][0];
    assert_eq!(line["api_type"], "openapi");
    assert_eq!(line["version"], "1.4.0");
    assert_eq!(line["stability"], "ga");
    assert!(line["last_provided_at"].is_string(), "got: {line}");
    assert_eq!(main[1]["versions"][0]["stability"], "snapshot");

    // Main at a past instant: only what trunk carried then.
    assert_eq!(
        names(&scope_producers(&ctx, &format!("main@{mid}")).await),
        vec!["early"]
    );

    // A branch: its member versions, live and at an instant.
    let branch = scope_producers(&ctx, "R").await;
    assert_eq!(names(&branch), vec!["hotfix"]);
    assert_eq!(branch[0]["versions"][0]["version"], "1.0.1");
    assert!(scope_producers(&ctx, &format!("R@{mid}")).await.is_empty());

    let (status, _, _) = send(&ctx, "GET", "/admin/graph/scope?scope=nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send(
        &ctx,
        "GET",
        "/admin/graph/scope?scope=dev@2026-01-01T00%3A00%3A00Z",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// The Topics switch draws channels nobody requires: the scope data carries
/// the channels each AsyncAPI version publishes, for the version the view
/// shows. (Subscriptions reach the graph as harvested subscriptions.)
#[tokio::test]
async fn graph_scope_lists_the_channels_of_the_version_each_view_shows() {
    let ctx = setup().await;
    let async_spec = |version: &str, channels: &[(&str, &str)]| {
        let mut doc = format!(
            "asyncapi: '2.6.0'\ninfo:\n  title: Notifier\n  version: {version}\nchannels:\n"
        );
        for (channel, operation) in channels {
            doc.push_str(&format!(
                "  {channel}:\n    {operation}:\n      message:\n        name: M\n        payload:\n          type: object\n"
            ));
        }
        doc
    };
    for (version, channels, trunk) in [
        ("1.0.0", vec![("user/signup", "publish")], true),
        (
            "1.1.0",
            vec![("user/signup", "publish"), ("user/deleted", "publish")],
            false,
        ),
    ] {
        let (status, _, body) = send(
            &ctx,
            "POST",
            "/provide/asyncapi",
            Some(json!({
                "producername": "notifier",
                "asyncapi_yaml": async_spec(version, &channels),
                "stability": "snapshot",
                "trunk": trunk
            })),
        )
        .await;
        assert!(status.is_success(), "got: {body}");
    }

    let channels = |producers: &[Value]| producers[0]["versions"][0]["channels"].clone();
    // Dev shows the newest version, main the trunk one.
    assert_eq!(
        channels(&scope_producers(&ctx, "dev").await),
        json!([
            { "channel": "user/deleted", "method": "PUB" },
            { "channel": "user/signup", "method": "PUB" }
        ])
    );
    assert_eq!(
        channels(&scope_producers(&ctx, "main").await),
        json!([{ "channel": "user/signup", "method": "PUB" }])
    );
}

// ---------------------------------------------------------------------------
// san-1077 — a feature-branch snapshot must not become a member of a cut
// ---------------------------------------------------------------------------

/// The branch memberships of one Producer, as the version rows read them.
#[cfg(test)]
async fn memberships_of(ctx: &TestContext, producer: &str) -> Vec<Value> {
    let (status, _, body) = send(
        ctx,
        "GET",
        &format!("/admin/producers/{producer}/branch-memberships"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    as_json(&body).as_array().unwrap().clone()
}

#[tokio::test]
async fn an_onboarding_snapshot_without_a_stream_is_no_member_of_a_cut() {
    let ctx = setup().await;
    // Trunk is busy with other systems; one Producer was deleted on the way.
    provide_with(
        &ctx,
        "core",
        "snapshot",
        &spec("2.0.0"),
        &[("trunk", json!(true))],
    )
    .await;
    assert_eq!(
        require_with(&ctx, "webapp", "core", "2.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );
    provide_with(&ctx, "gone", "snapshot", &spec("1.0.0"), &[]).await;
    let (status, _, body) = send(&ctx, "DELETE", "/admin/producers/gone", None).await;
    assert!(status.is_success(), "got: {status} {body}");

    // The system onboards in a feature branch: snapshots without a stream,
    // the same version again and a newer one, and it requires core itself.
    let (status, _) = provide_with(&ctx, "newbie", "snapshot", &spec("0.1.0"), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    provide_with(&ctx, "newbie", "snapshot", &spec("0.1.0"), &[]).await;
    provide_with(&ctx, "newbie", "snapshot", &spec("0.2.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "newbie", "core", "2.0.0", "/users", "GET", false).await,
        StatusCode::OK
    );

    let (status, _, body) = send(&ctx, "POST", "/admin/branches", Some(json!({"name": "A"}))).await;
    assert!(status.is_success(), "got: {status} {body}");

    assert_eq!(memberships_of(&ctx, "newbie").await, Vec::<Value>::new());
    // A feature build after the cut does not join it either.
    provide_with(&ctx, "newbie", "snapshot", &spec("0.3.0"), &[]).await;
    assert_eq!(memberships_of(&ctx, "newbie").await, Vec::<Value>::new());
    // core is in A through webapp's trunk pin, as it should be.
    let core = memberships_of(&ctx, "core").await;
    assert_eq!(core.len(), 1, "got: {core:?}");
    assert_eq!(core[0]["branch"], "A");
    assert_eq!(core[0]["version"], "2.0.0");
}

#[tokio::test]
async fn a_tag_sent_before_the_cut_joins_only_with_a_provide_after_it() {
    let ctx = setup().await;
    // A pipeline that already sends tag=A before A exists records dev only.
    let (status, _) = provide_with(
        &ctx,
        "newbie",
        "snapshot",
        &spec("0.1.0"),
        &[("tag", json!("A"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "A"}))).await;
    assert_eq!(memberships_of(&ctx, "newbie").await, Vec::<Value>::new());
    // The next run of that pipeline, even a no-op, makes the version a member:
    // the chip appears with the first tagged provide after the cut.
    provide_with(
        &ctx,
        "newbie",
        "snapshot",
        &spec("0.1.0"),
        &[("tag", json!("A"))],
    )
    .await;
    let rows = memberships_of(&ctx, "newbie").await;
    assert_eq!(rows.len(), 1, "got: {rows:?}");
    assert_eq!(rows[0]["branch"], "A");
}

// ---------------------------------------------------------------------------
// san-1075 — retire system
// ---------------------------------------------------------------------------

#[cfg(test)]
async fn open_trunk_pins_of(ctx: &TestContext, consumer: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM trunk_dependencies t JOIN clients c ON c.id = t.client_id \
         WHERE c.name = ? AND t.valid_to IS NULL",
    )
    .bind(consumer)
    .fetch_one(&ctx.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_retired_system_answers_what_changes_nothing_and_refuses_the_rest() {
    let ctx = setup().await;
    // `legacy` provides and requires; `orders` is a live Consumer of it.
    provide_with(
        &ctx,
        "legacy",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true))],
    )
    .await;
    provide_with(&ctx, "users", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "legacy", "users", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );
    assert_eq!(open_trunk_pins_of(&ctx, "legacy").await, 1);

    let (status, _, body) = send(&ctx, "POST", "/admin/systems/legacy/retirement", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(as_json(&body)["changed"], json!(true));
    // Its own trunk pins and its trunk mark close; history stays.
    assert_eq!(open_trunk_pins_of(&ctx, "legacy").await, 0);
    let v = versions_of(&ctx, "legacy").await;
    assert!(v[0]["trunk_provided_at"].is_null(), "{v:?}");
    let (_, _, body) = send(&ctx, "GET", "/admin/systems/retired", None).await;
    assert_eq!(as_json(&body)["retired"][0]["name"], json!("legacy"));
    assert_eq!(as_json(&body)["retired"][0]["retired_by"], json!("root"));

    // An identical re-provide is answered, and re-marks nothing.
    let (status, _) = provide_with(
        &ctx,
        "legacy",
        "snapshot",
        &spec("1.0.0"),
        &[("trunk", json!(true))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let v = versions_of(&ctx, "legacy").await;
    assert!(v[0]["trunk_provided_at"].is_null(), "{v:?}");
    // A new version is refused under its rule, with no version proposed.
    let (status, body) = provide_with(&ctx, "legacy", "snapshot", &spec("1.1.0"), &[]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["rule"], json!("system_retired"));
    assert!(body["proposed_version"].is_null(), "{body}");

    // As a Consumer: what it holds is served, without reopening its trunk pin.
    assert_eq!(
        require_with(&ctx, "legacy", "users", "1.0.0", "/users", "GET", true).await,
        StatusCode::OK
    );
    assert_eq!(open_trunk_pins_of(&ctx, "legacy").await, 0);
    // Anything new is refused.
    provide_with(&ctx, "users", "snapshot", &spec("1.1.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "legacy", "users", "1.1.0", "/users", "GET", false).await,
        StatusCode::CONFLICT
    );

    // A live Consumer of the retired Producer is served, recorded and warned.
    let (status, headers, _) = send(
        &ctx,
        "GET",
        "/require?consumername=orders&producername=legacy&version=1.0.0&path=/users&method=GET&trunk=true",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let warnings: Vec<&str> = headers
        .get_all("Sanshain-Warning")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    assert!(
        warnings.iter().any(|w| w.contains("'legacy' is retired")),
        "{warnings:?}"
    );
    assert_eq!(open_trunk_pins_of(&ctx, "orders").await, 1);

    // A catalog push records nothing and says why.
    let (status, _, body) = send(
        &ctx,
        "PUT",
        "/catalog/legacy",
        Some(json!({"catalog_info_yaml": "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: legacy\nspec:\n  dependsOn:\n    - resource:db\n", "trunk": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    assert_eq!(as_json(&body)["recorded"], json!(false));

    // Un-retired, it changes again.
    let (status, _, body) = send(&ctx, "DELETE", "/admin/systems/legacy/retirement", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let (status, body) = provide_with(&ctx, "legacy", "snapshot", &spec("1.1.0"), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let (status, _, _) = send(&ctx, "DELETE", "/admin/systems/legacy/retirement", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send(&ctx, "POST", "/admin/systems/ghost/retirement", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// san-1085: a retired system's system annotations are a change like any
/// other: identical ones pass, others are refused under `system_retired`.
#[tokio::test]
async fn a_retired_systems_annotations_are_refused_when_they_change() {
    let ctx = setup().await;
    let owner = |team: &str| json!([{ "scope": "system", "name": "owner", "value": team }]);
    let (status, body) = provide_with(
        &ctx,
        "legacy",
        "snapshot",
        &spec("1.0.0"),
        &[("annotations", owner("team-a"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let (status, _, body) = send(&ctx, "POST", "/admin/systems/legacy/retirement", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");

    let (status, body) = provide_with(
        &ctx,
        "legacy",
        "snapshot",
        &spec("1.0.0"),
        &[("annotations", owner("team-a"))],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let (status, body) = provide_with(
        &ctx,
        "legacy",
        "snapshot",
        &spec("1.0.0"),
        &[("annotations", owner("team-b"))],
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["rule"], json!("system_retired"));
    // The dry run says the same.
    let (status, body) = provide_with(
        &ctx,
        "legacy",
        "snapshot",
        &spec("1.0.0"),
        &[("annotations", owner("team-b")), ("dry_run", json!(true))],
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
}

#[tokio::test]
async fn retire_and_unretire_are_audited() {
    let ctx = setup().await;
    provide_with(&ctx, "legacy", "snapshot", &spec("1.0.0"), &[]).await;
    send(&ctx, "POST", "/admin/systems/legacy/retirement", None).await;
    send(&ctx, "DELETE", "/admin/systems/legacy/retirement", None).await;
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs WHERE action LIKE '%RETIRE_SYSTEM' ORDER BY id",
    )
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(actions, vec!["RETIRE_SYSTEM", "UNRETIRE_SYSTEM"]);
}

/// san-1075: a retired system's calls that change nothing keep counting as
/// use, so the retention pass does not age out what they rely on and turn the
/// same build into a refused change a month later.
#[tokio::test]
async fn a_retired_systems_unchanged_calls_survive_the_retention_pass() {
    let ctx = setup().await;
    provide_with(&ctx, "legacy", "snapshot", &spec("1.0.0"), &[]).await;
    provide_with(&ctx, "users", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(
        require_with(&ctx, "legacy", "users", "1.0.0", "/users", "GET", false).await,
        StatusCode::OK
    );
    send(&ctx, "POST", "/admin/systems/legacy/retirement", None).await;

    // Every stamp the retention pass reads lies far in the past.
    let old = "2000-01-01T00:00:00+00:00";
    sqlx::query("UPDATE spec_versions SET updated_at = ?, last_required_at = NULL")
        .bind(old)
        .execute(&ctx.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE dependencies SET last_seen_at = ?")
        .bind(old)
        .execute(&ctx.pool)
        .await
        .unwrap();

    // The same build again: answered, and counted as use.
    let (status, _) = provide_with(&ctx, "legacy", "snapshot", &spec("1.0.0"), &[]).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        require_with(&ctx, "legacy", "users", "1.0.0", "/users", "GET", false).await,
        StatusCode::OK
    );

    // The retention pass, with a cutoff between the old stamps and now.
    let repo = SqliteSpecRepository::new(ctx.pool.clone());
    let cutoff = "2020-01-01T00:00:00+00:00";
    repo.delete_expired_snapshots(cutoff).await.unwrap();
    repo.delete_stale_dependencies(cutoff).await.unwrap();
    let versions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM spec_versions")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(versions, 2, "legacy's and users' snapshots both stay");
    let edges: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dependencies")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(edges, 1, "legacy's edge to users stays");
}

/// san-1075: a retired Consumer's build of an old release declares its
/// sanshain-branch; what that branch holds is served, even when the dev graph
/// lost the edge long ago.
#[tokio::test]
async fn a_retired_consumer_is_served_what_its_release_branch_holds() {
    let ctx = setup().await;
    provide_with(&ctx, "users", "snapshot", &spec("1.0.0"), &[]).await;
    send(&ctx, "POST", "/admin/branches", Some(json!({"name": "R"}))).await;
    let tagged = "/require?consumername=legacy&producername=users&version=1.0.0&path=/users&method=GET&tag=R";
    let (status, _, body) = send(&ctx, "GET", tagged, None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    let (status, _, body) = send(&ctx, "POST", "/admin/systems/legacy/retirement", None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    // The dev edge is gone (a later trunk require replaced it, san-1018).
    sqlx::query("DELETE FROM dependencies")
        .execute(&ctx.pool)
        .await
        .unwrap();

    let (status, _, body) = send(&ctx, "GET", tagged, None).await;
    assert_eq!(status, StatusCode::OK, "got: {body}");
    // Without the branch, nothing holds it: refused.
    assert_eq!(
        require_with(&ctx, "legacy", "users", "1.0.0", "/users", "GET", false).await,
        StatusCode::CONFLICT
    );
}
