use askama::Template;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{Html, IntoResponse, Response};

use crate::AppState;
use crate::domain::models::AppError;
use crate::domain::ports::SpecRepository;

#[derive(Template)]
#[template(path = "index.html")]
struct IndexTemplate {
    /// The running version: the documentation card links its own release's
    /// docs, so a reader sees the rules this instance applies.
    pub version: &'static str,
    /// Whether `/mcp` is mounted: the MCP card shows only then.
    pub mcp_enabled: bool,
}

pub async fn index_page(State(state): State<AppState>) -> Result<Response, AppError> {
    let template = IndexTemplate {
        version: env!("CARGO_PKG_VERSION"),
        mcp_enabled: state.mcp.enabled,
    };
    Ok(Html(
        template
            .render()
            .map_err(|e| AppError::Internal(e.to_string()))?,
    )
    .into_response())
}

pub async fn health() -> &'static str {
    "OK"
}

/// Readiness probe: verifies the database is reachable before signalling that
/// the pod can receive traffic. Returns 200 when a trivial query succeeds and
/// 503 when the database cannot be reached. Kept separate from `/health`
/// (liveness), which must not depend on the database.
pub async fn ready(State(state): State<AppState>) -> Response {
    match state.repo.ping().await {
        Ok(()) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "status": "ready" })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(serde_json::json!({ "status": "unavailable" })),
        )
            .into_response(),
    }
}

pub async fn metrics(State(state): State<AppState>) -> impl IntoResponse {
    (
        [(CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        state.prometheus_handle.render(),
    )
}

pub async fn license_text() -> &'static str {
    include_str!("../../../LICENSE")
}
