use crate::AppState;
use crate::application::services::{self, AppError};
use crate::domain::models::{AnnotationEntry, ApiType, SemVer, Stability, VersionOrigin};
use crate::domain::ports::{NewAuditLog, SpecRepository};
use axum::{
    Json,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{
        IntoResponse,
        sse::{Event, Sse},
    },
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::convert::Infallible;
use tokio_stream::Stream;

use super::record_audit_log;

/// The 2.0 Provide payload. The version is *not* here — it lives in the spec
/// document itself. `deny_unknown_fields` turns a 1.x-shaped request (`branch`,
/// `base_version`, `force`, ...) into an immediate, named 422 instead of a
/// silently ignored parameter.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvideRequest {
    pub producername: String,
    /// Absent only on a retire — see [`ProvideRequest::retired`].
    pub openapi_yaml: Option<String>,
    /// Declared by the caller: `snapshot` (overwritable) or `ga` (immutable).
    /// The branch→stability translation is Tooling's business; Sanshain only
    /// ever hears the intent. Absent only on a retire, which publishes nothing
    /// and so has no stability to declare.
    pub stability: Option<Stability>,
    #[serde(default)]
    pub dry_run: bool,
    /// ADR-0004: marks this build as the trunk stream's — the version entry
    /// becomes "trunk's current version". Orthogonal to stability.
    #[serde(default)]
    pub trunk: bool,
    /// ADR-0005: marks this build as a sanshain-branch's (hotfix) — the
    /// producer's member version within that branch. Exclusive with `trunk`.
    #[serde(default)]
    pub tag: Option<String>,
    /// The Producer no longer provides this family: retire the capability
    /// rather than publish a version. Carried on the provide call because the
    /// endpoint already names the family, and because dropping a protocol is
    /// something a build knows and a human should not have to remember.
    ///
    /// Exclusive with everything a publish needs — a body, a `stability`, a
    /// stream. Retiring is not a build of anything, so a request that says both
    /// is a contradiction rather than a request with defaults to fill in.
    #[serde(default)]
    pub retired: bool,
    /// The origin of this build (all optional): where it ran, the change
    /// behind it, the tickets it closes and one line of intent.
    #[serde(default)]
    pub build_url: Option<String>,
    #[serde(default)]
    pub change_url: Option<String>,
    #[serde(default)]
    pub tickets: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// The git branch of the build and, on a pull or merge request build, the
    /// branch it merges into (san-1029). Not `branch`: that stays the
    /// refused 1.x field.
    #[serde(default)]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub git_target_branch: Option<String>,
    /// Annotations (#91): `scope: version` entries are stored with this
    /// version, `scope: system` entries with the Producer.
    #[serde(default)]
    pub annotations: Vec<AnnotationEntry>,
}

pub(crate) struct ProvideCommon<'a> {
    pub(crate) api_type: ApiType,
    pub(crate) producername: &'a str,
    pub(crate) content: Option<&'a str>,
    /// The name of the body field on *this* endpoint's payload, so a request
    /// that omits it is refused in its own vocabulary rather than a generic one.
    pub(crate) content_field: &'static str,
    pub(crate) stability: Option<Stability>,
    pub(crate) dry_run: bool,
    pub(crate) trunk: bool,
    pub(crate) tag: Option<&'a str>,
    pub(crate) retired: bool,
    /// What the build says about why: build URL, change URL, tickets, note.
    pub(crate) origin: VersionOrigin,
    /// Annotations (#91) as sent, validated in [`provide_common`].
    pub(crate) annotations: &'a [AnnotationEntry],
}

/// The rejection a missing field produced when the deserializer still required
/// it: same `422`, same wording. `retired` made two fields conditional, and
/// conditional fields have to be checked by hand — but a Producer that simply
/// forgot one should not be able to tell that anything about the payload
/// changed.
fn missing_field(field: &str) -> axum::response::Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        format!(
            "Failed to deserialize the JSON body into the target type: missing field `{field}`"
        ),
    )
        .into_response()
}

/// The response header that carries a warning the caller's build should
/// print (ADR-0005/0007 amendments): a declared stream that was not recorded,
/// a catalog that was not read. One header line per warning.
pub const SANSHAIN_WARNING: &str = "Sanshain-Warning";

/// Append every warning as its own `Sanshain-Warning` line, as plain ASCII so
/// every client reads it the same way: a non-ASCII character (a tag name, a
/// YAML error quoting the file) is escaped as `\u{XXXX}`, and control
/// characters — a multi-line YAML error — become spaces so the line survives.
pub fn append_warnings(headers: &mut HeaderMap, warnings: &[String]) {
    for warning in warnings {
        if let Ok(value) = HeaderValue::from_str(&ascii_header_text(warning)) {
            headers.append(SANSHAIN_WARNING, value);
        }
    }
}

/// The header-safe ASCII form of a warning (see [`append_warnings`]).
fn ascii_header_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_control() {
            out.push(' ');
        } else if c.is_ascii() {
            out.push(c);
        } else {
            out.push_str(&format!("\\u{{{:04X}}}", u32::from(c)));
        }
    }
    out
}

pub(crate) async fn provide_common(
    state: &AppState,
    user: Option<axum::Extension<crate::domain::models::User>>,
    caller: Option<axum::Extension<crate::domain::permissions::Actor>>,
    params: ProvideCommon<'_>,
) -> Result<axum::response::Response, AppError> {
    let ProvideCommon {
        api_type,
        producername,
        content,
        content_field,
        stability,
        dry_run,
        trunk,
        tag,
        retired,
        origin,
        annotations,
    } = params;

    if retired {
        // "retired: true and nothing else": a retire publishes no version and
        // names no build state worth keeping.
        if !annotations.is_empty() {
            return Err(AppError::BadRequest(
                "annotations: a retire publishes nothing and carries no annotations".to_string(),
            ));
        }
        return retire_common(
            state,
            user,
            caller,
            RetireCommon {
                api_type,
                producername,
                content,
                stability,
                dry_run,
                trunk,
                tag,
            },
        )
        .await;
    }

    // Absent only on a retire, which returned above. Both fields were required
    // by the deserializer until `retired` made them conditional, and a caller
    // that forgets one is in exactly the situation it was before — so it keeps
    // the answer it had, naming the field the way serde did. Widening a payload
    // must not quietly re-code an error every Producer's CI already handles.
    let (content, stability) = match (content, stability) {
        (Some(content), Some(stability)) => (content, stability),
        (None, _) => return Ok(missing_field(content_field)),
        (_, None) => return Ok(missing_field("stability")),
    };

    let annotations = services::accept_annotations(annotations, services::AnnotatedCall::Provide)?;
    services::refuse_retired_annotation_change(&state.repo, producername, &annotations.system)
        .await?;
    let res = services::provide_spec_with_origin(
        &state.repo,
        services::ProvideSpecParams {
            producername,
            api_type,
            content,
            stability,
            dry_run,
            trunk,
            tag,
            caller: caller.map(|axum::Extension(a)| a),
            require_prior_content_match: false,
        },
        &origin,
        &annotations.version,
    )
    .await?;

    if !dry_run {
        services::record_system_annotations(&state.repo, producername, &annotations.system).await?;
        // Skip both the broadcast and the audit entry for a no-op re-upload (no
        // endpoint changes): nothing changed, so there is nothing for a listener
        // to refetch and nothing worth recording. A same-content promotion is
        // the exception — the endpoints are unchanged but the stability
        // flipped, which listeners (and the graph) do care about. Its audit
        // trail is the VERSION_PROMOTED entry the application layer writes.
        if res.promoted || !res.changes.is_empty() {
            let _ = state.spec_updated_tx.send(());
        }
        if !res.changes.is_empty() {
            let version_str = res.version.to_string();
            // ADR-0005: the audit entry names the recorded stream, so a
            // release graph's history is one filtered query.
            let stream = res.stream.label();
            let branch_id = res.stream.branch.as_ref().map(|b| b.id);
            record_audit_log(
                &state.repo,
                user,
                NewAuditLog {
                    action: "PROVIDE_SPEC",
                    details: &format!(
                        "Provided {:?} spec {} for '{}' as {} (changes: +{}, ~{}, -{})",
                        api_type,
                        res.version,
                        producername,
                        res.stability.as_str(),
                        res.changes.inserts,
                        res.changes.updates,
                        res.changes.deletes
                    ),
                    service: Some(producername),
                    version: Some(&version_str),
                    action_type: Some("WRITE"),
                    diff: None,
                    stream,
                    branch_id,
                },
            )
            .await?;
        } else if let Some(branch) = &res.stream.branch {
            // A no-op provide changes no endpoint, but a *tagged* one still
            // marks the producer's member version in that release graph — a
            // real mutation of the branch, and the one ADR-0005 wants findable
            // by `stream`. (The trunk-marker refresh above stays unaudited on
            // purpose: nightly trunk CI would write a row per producer per
            // night for content nobody changed.)
            let version_str = res.version.to_string();
            record_audit_log(
                &state.repo,
                user,
                NewAuditLog {
                    action: "BRANCH_MEMBER_TAGGED",
                    details: &format!(
                        "Tagged {:?} {} of '{}' into sanshain-branch '{}'",
                        api_type, res.version, producername, branch.name
                    ),
                    service: Some(producername),
                    version: Some(&version_str),
                    action_type: Some("WRITE"),
                    diff: None,
                    stream: Some(&branch.name),
                    branch_id: Some(branch.id),
                },
            )
            .await?;
        }
    }

    let mut headers = HeaderMap::new();
    append_warnings(&mut headers, &res.stream.warnings);
    Ok((StatusCode::ACCEPTED, headers, Json(res)).into_response())
}

/// The retire half of a provide call, split out so the publish path above reads
/// as one story. Everything a publish carries is refused here rather than
/// ignored: a caller that sends a body *and* `retired` has two different
/// intentions in one request, and silently honouring one of them is how a
/// pipeline retires a family it meant to publish.
struct RetireCommon<'a> {
    api_type: ApiType,
    producername: &'a str,
    content: Option<&'a str>,
    stability: Option<Stability>,
    dry_run: bool,
    trunk: bool,
    tag: Option<&'a str>,
}

async fn retire_common(
    state: &AppState,
    user: Option<axum::Extension<crate::domain::models::User>>,
    caller: Option<axum::Extension<crate::domain::permissions::Actor>>,
    params: RetireCommon<'_>,
) -> Result<axum::response::Response, AppError> {
    let RetireCommon {
        api_type,
        producername,
        content,
        stability,
        dry_run,
        trunk,
        tag,
    } = params;

    let contradiction = if content.is_some() {
        Some("a specification body — a retire publishes nothing")
    } else if stability.is_some() {
        Some("`stability` — a retire publishes nothing to declare a stability for")
    } else if trunk {
        Some("`trunk` — a retire closes the family's trunk pins on every stream at once")
    } else if tag.is_some() {
        Some("`tag` — a retire is a fact about the Producer, not about one sanshain-branch")
    } else {
        None
    };
    if let Some(what) = contradiction {
        return Err(AppError::BadRequest(format!(
            "`retired: true` cannot be combined with {what}"
        )));
    }

    let actor = caller.map(|axum::Extension(a)| a);
    let res = services::retire_protocol_family(
        &state.repo,
        producername,
        api_type,
        actor.as_ref(),
        dry_run,
    )
    .await?;

    if !dry_run {
        let _ = state.spec_updated_tx.send(());
        record_audit_log(
            &state.repo,
            user,
            NewAuditLog {
                action: "RETIRE_PROTOCOL",
                details: &format!(
                    "Retired {} for producer '{}'",
                    api_type.as_str(),
                    producername
                ),
                service: Some(producername),
                action_type: Some("WRITE"),
                ..Default::default()
            },
        )
        .await?;
    }

    Ok((StatusCode::ACCEPTED, Json(res)).into_response())
}

pub async fn provide(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    caller: Option<axum::Extension<crate::domain::permissions::Actor>>,
    Json(payload): Json<ProvideRequest>,
) -> Result<impl IntoResponse, AppError> {
    provide_common(
        &state,
        user,
        caller,
        ProvideCommon {
            api_type: ApiType::OpenApi,
            producername: &payload.producername,
            content: payload.openapi_yaml.as_deref(),
            content_field: "openapi_yaml",
            stability: payload.stability,
            dry_run: payload.dry_run,
            trunk: payload.trunk,
            tag: payload.tag.as_deref(),
            retired: payload.retired,
            origin: VersionOrigin {
                build_url: payload.build_url.clone(),
                change_url: payload.change_url.clone(),
                tickets: payload.tickets.clone(),
                note: payload.note.clone(),
                trunk_build: false,
                git_branch: payload.git_branch.clone(),
                git_target_branch: payload.git_target_branch.clone(),
                branch_reading: None,
            },
            annotations: &payload.annotations,
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvideAsyncApiRequest {
    pub producername: String,
    /// See `ProvideRequest::openapi_yaml`.
    pub asyncapi_yaml: Option<String>,
    /// See `ProvideRequest::stability`.
    pub stability: Option<Stability>,
    #[serde(default)]
    pub dry_run: bool,
    /// See `ProvideRequest::trunk`.
    #[serde(default)]
    pub trunk: bool,
    /// See `ProvideRequest::tag`.
    #[serde(default)]
    pub tag: Option<String>,
    /// See `ProvideRequest::retired`.
    #[serde(default)]
    pub retired: bool,
    /// The origin of this build (all optional): where it ran, the change
    /// behind it, the tickets it closes and one line of intent.
    #[serde(default)]
    pub build_url: Option<String>,
    #[serde(default)]
    pub change_url: Option<String>,
    #[serde(default)]
    pub tickets: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// The git branch of the build and, on a pull or merge request build, the
    /// branch it merges into (san-1029). Not `branch`: that stays the
    /// refused 1.x field.
    #[serde(default)]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub git_target_branch: Option<String>,
    /// Annotations (#91): `scope: version` entries are stored with this
    /// version, `scope: system` entries with the Producer.
    #[serde(default)]
    pub annotations: Vec<AnnotationEntry>,
}

pub async fn provide_asyncapi(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    caller: Option<axum::Extension<crate::domain::permissions::Actor>>,
    Json(payload): Json<ProvideAsyncApiRequest>,
) -> Result<impl IntoResponse, AppError> {
    provide_common(
        &state,
        user,
        caller,
        ProvideCommon {
            api_type: ApiType::AsyncApi,
            producername: &payload.producername,
            content: payload.asyncapi_yaml.as_deref(),
            content_field: "asyncapi_yaml",
            stability: payload.stability,
            dry_run: payload.dry_run,
            trunk: payload.trunk,
            tag: payload.tag.as_deref(),
            retired: payload.retired,
            origin: VersionOrigin {
                build_url: payload.build_url.clone(),
                change_url: payload.change_url.clone(),
                tickets: payload.tickets.clone(),
                note: payload.note.clone(),
                trunk_build: false,
                git_branch: payload.git_branch.clone(),
                git_target_branch: payload.git_target_branch.clone(),
                branch_reading: None,
            },
            annotations: &payload.annotations,
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvideProtoRequest {
    pub producername: String,
    /// See `ProvideRequest::openapi_yaml`.
    pub proto_content: Option<String>,
    /// See `ProvideRequest::stability`.
    pub stability: Option<Stability>,
    #[serde(default)]
    pub dry_run: bool,
    /// See `ProvideRequest::trunk`.
    #[serde(default)]
    pub trunk: bool,
    /// See `ProvideRequest::tag`.
    #[serde(default)]
    pub tag: Option<String>,
    /// See `ProvideRequest::retired`.
    #[serde(default)]
    pub retired: bool,
    /// The origin of this build (all optional): where it ran, the change
    /// behind it, the tickets it closes and one line of intent.
    #[serde(default)]
    pub build_url: Option<String>,
    #[serde(default)]
    pub change_url: Option<String>,
    #[serde(default)]
    pub tickets: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// The git branch of the build and, on a pull or merge request build, the
    /// branch it merges into (san-1029). Not `branch`: that stays the
    /// refused 1.x field.
    #[serde(default)]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub git_target_branch: Option<String>,
    /// Annotations (#91): `scope: version` entries are stored with this
    /// version, `scope: system` entries with the Producer.
    #[serde(default)]
    pub annotations: Vec<AnnotationEntry>,
}

pub async fn provide_proto(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    caller: Option<axum::Extension<crate::domain::permissions::Actor>>,
    Json(payload): Json<ProvideProtoRequest>,
) -> Result<impl IntoResponse, AppError> {
    provide_common(
        &state,
        user,
        caller,
        ProvideCommon {
            api_type: ApiType::Proto,
            producername: &payload.producername,
            content: payload.proto_content.as_deref(),
            content_field: "proto_content",
            stability: payload.stability,
            dry_run: payload.dry_run,
            trunk: payload.trunk,
            tag: payload.tag.as_deref(),
            retired: payload.retired,
            origin: VersionOrigin {
                build_url: payload.build_url.clone(),
                change_url: payload.change_url.clone(),
                tickets: payload.tickets.clone(),
                note: payload.note.clone(),
                trunk_build: false,
                git_branch: payload.git_branch.clone(),
                git_target_branch: payload.git_target_branch.clone(),
                branch_reading: None,
            },
            annotations: &payload.annotations,
        },
    )
    .await
}

/// The 2.0 Require query: an exact Pin, nothing else. `deny_unknown_fields`
/// turns 1.x parameters (`branch`, `timeout`, `pull_from_branch`, ...) into a
/// named 400 (query-string errors answer 400; JSON body-shape errors 422).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequireQuery {
    pub consumername: String,
    pub producername: String,
    /// The exact pinned version — no ranges, no "latest", no default.
    pub version: SemVer,
    pub path: String,
    pub method: String,
    #[serde(default)]
    pub dry_run: bool,
    /// ADR-0004: record this pin in the append-only trunk store too.
    #[serde(default)]
    pub trunk: bool,
    /// ADR-0005: the pin updates this sanshain-branch instead of trunk.
    #[serde(default)]
    pub tag: Option<String>,
    /// `openapi` answers an AsyncAPI require as OpenAPI payload schemas.
    #[serde(default)]
    pub format: Option<String>,
    /// Annotations (#91) of the requiring Consumer: a JSON array of
    /// `{scope: "system", name, value}`, the body field's shape in a query.
    #[serde(default)]
    pub annotations: Option<String>,
    /// The client's hash of the Consumer's `requires` section (san-1032).
    #[serde(default)]
    pub requires_hash: Option<String>,
}

/// The `annotations` query parameter of a GET require: the JSON array the
/// body field of the other calls carries.
fn query_annotations(raw: Option<&str>) -> Result<Vec<AnnotationEntry>, AppError> {
    match raw.map(str::trim).filter(|r| !r.is_empty()) {
        None => Ok(Vec::new()),
        Some(raw) => serde_json::from_str(raw).map_err(|e| {
            AppError::BadRequest(format!(
                "annotations: not a JSON array of {{scope, name, value}}: {e}"
            ))
        }),
    }
}

/// Name how a require was answered: the resolution state, the version (always
/// the Pin) and the stability it was actually served from, so a Consumer can
/// see it is building against overwritable content without parsing the body.
fn insert_resolution_headers(headers: &mut HeaderMap, res: &services::RequireResponse) {
    headers.insert(
        "X-Sanshain-Resolution",
        HeaderValue::from_static(res.state.as_str()),
    );
    if let Ok(value) = HeaderValue::from_str(&res.version.to_string()) {
        headers.insert("X-Sanshain-Version", value);
    }
    headers.insert(
        "X-Sanshain-Stability",
        HeaderValue::from_static(res.stability.as_str()),
    );
}

/// A free move (san-1031): a newer version serving every endpoint the
/// Consumer requires of this Pin in the same shape. Not a `Sanshain-Warning`,
/// so a strict build does not fail on it; the clients print it.
fn insert_upgrade_header(headers: &mut HeaderMap, res: &services::RequireResponse) {
    if let Some(upgrade) = res.upgrade
        && let Ok(value) = HeaderValue::from_str(&upgrade.to_string())
    {
        headers.insert("X-Sanshain-Upgrade", value);
    }
}

fn require_response(
    request_headers: &HeaderMap,
    res: services::RequireResponse,
) -> axum::response::Response {
    // The native answer keeps its plain content hash; another format hashes
    // its name in too, so the two never share an ETag.
    let digest = match res.format {
        services::RequireFormat::Native => Sha256::digest(res.yaml.as_bytes()),
        format => Sha256::new()
            .chain_update(format.as_str().as_bytes())
            .chain_update(b"\n")
            .chain_update(res.yaml.as_bytes())
            .finalize(),
    };
    let etag = format!("\"{}\"", hex::encode(digest));
    let etag_value = HeaderValue::from_str(&etag).ok();
    if let Some(ev) = &etag_value
        && request_headers.get("if-none-match") == Some(ev)
    {
        let mut headers = HeaderMap::new();
        append_warnings(&mut headers, &res.stream.warnings);
        insert_upgrade_header(&mut headers, &res);
        return (StatusCode::NOT_MODIFIED, headers).into_response();
    }

    let mut headers = HeaderMap::new();
    append_warnings(&mut headers, &res.stream.warnings);
    insert_upgrade_header(&mut headers, &res);
    if let Some(ev) = etag_value {
        headers.insert("ETag", ev);
    }
    if res.deprecated {
        headers.insert("X-Sanshain-Deprecated", HeaderValue::from_static("true"));
    }
    insert_resolution_headers(&mut headers, &res);
    (headers, res.yaml).into_response()
}

async fn require_common(
    state: &AppState,
    user: Option<axum::Extension<crate::domain::models::User>>,
    query: RequireQuery,
    api_type: ApiType,
    request_headers: HeaderMap,
) -> Result<axum::response::Response, AppError> {
    let format = services::RequireFormat::parse(api_type, query.format.as_deref())?;
    let annotations = services::accept_annotations(
        &query_annotations(query.annotations.as_deref())?,
        services::AnnotatedCall::SystemOnly,
    )?;
    let params = services::RequireEndpointParams {
        consumername: &query.consumername,
        producername: &query.producername,
        version: query.version,
        api_type,
        path: &query.path,
        method: &query.method,
        trunk: query.trunk,
        tag: query.tag.as_deref(),
        format,
        requires_hash: query.requires_hash.as_deref(),
    };
    services::refuse_retired_annotation_change(
        &state.repo,
        &query.consumername,
        &annotations.system,
    )
    .await?;
    let res = if query.dry_run {
        services::require_endpoint_dry_run(&state.repo, params).await?
    } else {
        let res = services::require_endpoint(&state.repo, params).await?;
        services::record_system_annotations(&state.repo, &query.consumername, &annotations.system)
            .await?;
        let version_str = query.version.to_string();
        let stream = res.stream.label();
        let branch_id = res.stream.branch.as_ref().map(|b| b.id);
        let _ = record_audit_log(
            &state.repo,
            user,
            NewAuditLog {
                action: "REQUIRE_SPEC",
                details: &format!(
                    "Consumer '{}' required {:?} {} {} of '{}' at version {} ({})",
                    query.consumername,
                    api_type,
                    query.method,
                    query.path,
                    query.producername,
                    query.version,
                    res.stability.as_str()
                ),
                service: Some(&query.producername),
                version: Some(&version_str),
                action_type: Some("READ"),
                diff: None,
                stream,
                branch_id,
            },
        )
        .await;
        res
    };

    Ok(require_response(&request_headers, res))
}

pub async fn require(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    Query(query): Query<RequireQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    require_common(&state, user, query, ApiType::OpenApi, headers).await
}

pub async fn require_asyncapi(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    Query(query): Query<RequireQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    require_common(&state, user, query, ApiType::AsyncApi, headers).await
}

pub async fn require_proto(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    Query(query): Query<RequireQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    require_common(&state, user, query, ApiType::Proto, headers).await
}

#[derive(Deserialize)]
pub struct BundleEndpoint {
    pub path: String,
    pub method: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequireBundleRequest {
    pub consumername: String,
    pub producername: String,
    /// The exact pinned version — see `RequireQuery::version`.
    pub version: SemVer,
    pub api_type: Option<ApiType>,
    pub endpoints: Vec<BundleEndpoint>,
    #[serde(default)]
    pub dry_run: bool,
    /// See `RequireQuery::trunk`.
    #[serde(default)]
    pub trunk: bool,
    /// See `RequireQuery::tag`.
    #[serde(default)]
    pub tag: Option<String>,
    /// Annotations (#91) of the requiring Consumer, `scope: system` only.
    #[serde(default)]
    pub annotations: Vec<AnnotationEntry>,
    /// See `RequireQuery::requires_hash`.
    #[serde(default)]
    pub requires_hash: Option<String>,
}

/// Query parameters of `POST /require-bundle`. Not `deny_unknown_fields`:
/// the route ignored its query string before `format` existed.
#[derive(Deserialize)]
pub struct RequireBundleQuery {
    /// See `RequireQuery::format`.
    #[serde(default)]
    pub format: Option<String>,
}

pub async fn require_bundle(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    headers: HeaderMap,
    Query(query): Query<RequireBundleQuery>,
    Json(payload): Json<RequireBundleRequest>,
) -> Result<impl IntoResponse, AppError> {
    let api_type = payload.api_type.unwrap_or(ApiType::OpenApi);
    let format = services::RequireFormat::parse(api_type, query.format.as_deref())?;
    let annotations =
        services::accept_annotations(&payload.annotations, services::AnnotatedCall::SystemOnly)?;
    let endpoints: Vec<(String, String)> = payload
        .endpoints
        .into_iter()
        .map(|e| (e.path, e.method))
        .collect();

    let params = services::RequireBundleParams {
        consumername: &payload.consumername,
        producername: &payload.producername,
        version: payload.version,
        api_type,
        endpoints: &endpoints,
        trunk: payload.trunk,
        tag: payload.tag.as_deref(),
        format,
        requires_hash: payload.requires_hash.as_deref(),
    };
    services::refuse_retired_annotation_change(
        &state.repo,
        &payload.consumername,
        &annotations.system,
    )
    .await?;
    let res = if payload.dry_run {
        services::require_bundle_dry_run(&state.repo, params).await?
    } else {
        let res = services::require_bundle(&state.repo, params).await?;
        services::record_system_annotations(
            &state.repo,
            &payload.consumername,
            &annotations.system,
        )
        .await?;
        let version_str = payload.version.to_string();
        let stream = res.stream.label();
        let branch_id = res.stream.branch.as_ref().map(|b| b.id);
        let _ = record_audit_log(
            &state.repo,
            user,
            NewAuditLog {
                action: "REQUIRE_SPEC",
                details: &format!(
                    "Consumer '{}' required a bundle of {} endpoints of '{}' at version {} ({})",
                    payload.consumername,
                    endpoints.len(),
                    payload.producername,
                    payload.version,
                    res.stability.as_str()
                ),
                service: Some(&payload.producername),
                version: Some(&version_str),
                action_type: Some("READ"),
                diff: None,
                stream,
                branch_id,
            },
        )
        .await;
        res
    };

    Ok(require_response(&headers, res))
}

#[derive(Deserialize)]
pub struct ReportQuery {
    /// `dev` (default), `main`, or `<branch>[@rfc3339]` (ADR-0005).
    pub scope: Option<String>,
}

pub async fn report(
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> Result<impl IntoResponse, AppError> {
    // Not audited: this JSON report is fetched to render the graph view in the
    // UI, so auditing it would turn every graph view into an audit entry.
    // Explicit report exports (markdown/isolation) are still audited below.
    let scope = services::ReportScope::parse(query.scope.as_deref())?;
    let res = services::generate_scoped_report(&state.repo, scope).await?;
    Ok(Json(res))
}

pub async fn report_markdown(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    Query(query): Query<ReportQuery>,
) -> Result<impl IntoResponse, AppError> {
    let scope = services::ReportScope::parse(query.scope.as_deref())?;
    let res = services::generate_scoped_report(&state.repo, scope).await?;
    let _ = record_audit_log(
        &state.repo,
        user,
        NewAuditLog {
            action: "REPORT",
            details: "Generated Markdown dependency report",
            action_type: Some("READ"),
            ..Default::default()
        },
    )
    .await;
    Ok((
        [(
            axum::http::header::CONTENT_TYPE,
            "text/markdown; charset=utf-8",
        )],
        services::render_report_markdown(&res),
    ))
}

pub async fn report_isolation(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    Query(query): Query<ReportQuery>,
) -> Result<impl IntoResponse, AppError> {
    let scope = services::ReportScope::parse(query.scope.as_deref())?;
    let res = services::generate_scoped_report(&state.repo, scope).await?;
    let _ = record_audit_log(
        &state.repo,
        user,
        NewAuditLog {
            action: "REPORT",
            details: "Generated Isolation report",
            action_type: Some("READ"),
            ..Default::default()
        },
    )
    .await;
    Ok(services::render_isolation_report(&res))
}

#[derive(Deserialize)]
pub struct ProducerVersionsQuery {
    pub api_type: Option<ApiType>,
}

/// `GET /producers/{producername}/versions` — the version lines of one
/// Producer: version, stability, content hash, timestamps, last provider,
/// endpoint count, and (for snapshots) the use-based expiry. What both the UI
/// views and "what can I upgrade to?" tooling read.
pub async fn producer_versions(
    State(state): State<AppState>,
    Path(producername): Path<String>,
    Query(query): Query<ProducerVersionsQuery>,
) -> Result<impl IntoResponse, AppError> {
    let versions =
        services::list_producer_versions(&state.repo, &producername, query.api_type).await?;
    Ok(Json(versions))
}

/// The most Pins one upgrade plan answers (san-1055).
const MAX_PLANNED_PINS: usize = 200;

/// One require of `sanshain.yaml` in an upgrade plan request (san-1055).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedRequire {
    pub producername: String,
    #[serde(default)]
    pub api_type: Option<ApiType>,
    pub version: SemVer,
    pub endpoints: Vec<BundleEndpoint>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpgradePlanRequest {
    pub requires: Vec<PlannedRequire>,
}

/// `POST /upgrade-plan` (san-1055): per require of a `sanshain.yaml`, the
/// newest version none of its endpoints breaks in and the replacements to
/// follow, for a client's `upgrade` command. Records nothing, so a
/// read-only token may ask.
pub async fn upgrade_plan(
    State(state): State<AppState>,
    Json(payload): Json<UpgradePlanRequest>,
) -> Result<impl IntoResponse, AppError> {
    if payload.requires.len() > MAX_PLANNED_PINS {
        return Err(AppError::BadRequest(format!(
            "an upgrade plan answers at most {MAX_PLANNED_PINS} requires"
        )));
    }
    let requests: Vec<services::PlanRequest> = payload
        .requires
        .into_iter()
        .map(|r| services::PlanRequest {
            producer: r.producername,
            api_type: r.api_type.unwrap_or(ApiType::OpenApi),
            version: r.version,
            endpoints: r
                .endpoints
                .into_iter()
                .map(|e| (e.path, e.method))
                .collect(),
        })
        .collect();
    let plan = services::upgrade_plan(&state.repo, &requests).await?;
    Ok(Json(serde_json::json!({ "plan": plan })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityReportRequest {
    pub producername: String,
    #[serde(default)]
    pub api_type: Option<ApiType>,
    /// The document a provide would send, as text.
    pub content: String,
    /// The stability the provide would declare; `snapshot` when absent.
    #[serde(default)]
    pub stability: Option<Stability>,
}

/// `POST /compatibility-report` (san-1061): what a provide of the document
/// would say, every change that breaks a Consumer of the GA it is compared
/// against, and why the proposal is the number it is. A dry run that records
/// nothing, so a read-only token may ask.
pub async fn compatibility_report(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    Json(payload): Json<CompatibilityReportRequest>,
) -> Result<impl IntoResponse, AppError> {
    let report = services::compatibility_report(
        &state.repo,
        services::CompatibilityRequest {
            producer: &payload.producername,
            api_type: payload.api_type.unwrap_or(ApiType::OpenApi),
            content: &payload.content,
            stability: payload.stability.unwrap_or(Stability::Snapshot),
            reviewer: user.as_ref().map(|u| u.username.as_str()),
        },
    )
    .await?;
    Ok(Json(report))
}

/// The catalog push payload (#46): the system's Backstage `catalog-info.yaml`
/// as text, and whether this is a trunk build (ADR-0004).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogPushRequest {
    pub catalog_info_yaml: String,
    #[serde(default)]
    pub trunk: bool,
    /// The build's Sanshain tag (san-1052): its sanshain-branch keeps the
    /// periphery and the context, the present day does not.
    #[serde(default)]
    pub tag: Option<String>,
    /// Annotations (#91) of the system, `scope: system` only.
    #[serde(default)]
    pub annotations: Vec<AnnotationEntry>,
}

/// `PUT /catalog/{systemname}` — record the system's periphery (#46) and
/// its context (#48). A file Sanshain cannot read answers `200` with
/// `recorded: false` and a `Sanshain-Warning` (ADR-0007 amendment).
pub async fn push_catalog(
    State(state): State<AppState>,
    user: Option<axum::Extension<crate::domain::models::User>>,
    Path(systemname): Path<String>,
    Json(payload): Json<CatalogPushRequest>,
) -> Result<impl IntoResponse, AppError> {
    let annotations =
        services::accept_annotations(&payload.annotations, services::AnnotatedCall::SystemOnly)?;
    let mut result = services::push_catalog_on_stream(
        &state.repo,
        &systemname,
        &payload.catalog_info_yaml,
        payload.trunk,
        payload.tag.as_deref(),
    )
    .await?;
    // The call names the system whether or not its file was readable.
    services::record_catalog_annotations(&state.repo, &mut result, &annotations.system).await?;
    let mut headers = HeaderMap::new();
    append_warnings(&mut headers, &result.warnings);
    // Nothing recorded, nothing to audit — the warning goes to the build.
    // Nothing changed (a nightly rebuild of the same file), nothing to audit
    // either: an unchanged push is no event (#48).
    if !result.recorded || !result.changed {
        return Ok((headers, Json(result)));
    }
    let _ = record_audit_log(
        &state.repo,
        user,
        NewAuditLog {
            action: "CATALOG_PUSHED",
            details: &format!(
                "System '{}' declared {} peripheral resource(s): {}",
                result.system,
                result.resources.len(),
                result.resources.join(", ")
            ),
            service: Some(&result.system),
            action_type: Some("WRITE"),
            stream: result.tag.as_deref().or(result.trunk.then_some("trunk")),
            ..Default::default()
        },
    )
    .await;
    Ok((headers, Json(result)))
}

#[derive(Deserialize)]
pub struct EndpointHistoryQuery {
    pub service: String,
    pub api_type: Option<ApiType>,
    pub path: String,
    pub method: String,
}

pub async fn endpoint_versions(
    State(state): State<AppState>,
    Query(query): Query<EndpointHistoryQuery>,
) -> Result<impl IntoResponse, AppError> {
    let res = services::get_endpoint_history(
        &state.repo,
        &query.service,
        query.api_type.unwrap_or(ApiType::OpenApi),
        &query.path,
        &query.method,
    )
    .await?;
    Ok(Json(res))
}

#[derive(Deserialize)]
pub struct AuditTimelineQuery {
    pub limit: Option<u32>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub action_type: Option<String>,
    pub service: Option<String>,
    pub version: Option<String>,
    /// Exact stream match (ADR-0005): `trunk` or a tag name.
    pub stream: Option<String>,
}

pub async fn audit_timeline(
    State(state): State<AppState>,
    Query(query): Query<AuditTimelineQuery>,
) -> Result<impl IntoResponse, AppError> {
    let limit = query.limit.unwrap_or(50);
    // Resolve a branch name to its identity so a renamed branch answers under
    // its current name; 'trunk' and unknown names keep matching the label.
    let branch_id = match query.stream.as_deref() {
        Some(name) if name != "trunk" => state
            .repo
            .find_branch(name)
            .await
            .ok()
            .flatten()
            .map(|b| b.id),
        _ => None,
    };
    let filter = crate::domain::models::AuditLogFilter {
        from_date: query.from_date,
        to_date: query.to_date,
        action_type: query.action_type,
        service_wildcard: query.service,
        version_wildcard: query.version,
        stream: query.stream,
        branch_id,
        limit,
    };
    let res = state.repo.get_audit_logs(filter).await?;
    Ok(Json(services::with_display_names(&state.repo, res).await?))
}

/// The free, unauthenticated spec validator behind the landing page: runs
/// exactly the provide-side pipeline (version extraction, splitting) with no
/// persistence and no producer context. Always answers 200 with a verdict.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidateRequest {
    pub api_type: ApiType,
    pub content: String,
}

pub async fn validate(Json(payload): Json<ValidateRequest>) -> Result<impl IntoResponse, AppError> {
    Ok(Json(
        services::validate_spec_async(payload.api_type, payload.content).await?,
    ))
}

pub async fn sse_updates(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut receiver = state.spec_updated_tx.subscribe();

    let stream = async_stream::stream! {
        loop {
            match receiver.recv().await {
                Ok(_) => {
                    yield Ok(Event::default().data("updated"));
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    continue;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    break;
                }
            }
        }
    };

    Sse::new(stream).keep_alive(axum::response::sse::KeepAlive::default())
}

pub async fn ws_updates(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: AppState) {
    let mut rx = state.spec_updated_tx.subscribe();

    loop {
        tokio::select! {
            _ = rx.recv() => {
                if socket.send(Message::Text("updated".into())).await.is_err() {
                    break;
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }
}

/// The landing page's public numbers: counts and provides per day, no names.
pub async fn dashboard_stats(State(state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    Ok(Json(
        services::dashboard_stats(&state.repo, chrono::Utc::now()).await?,
    ))
}

/// The latest provides with their Producer and version, for a signed-in caller.
pub async fn dashboard_recent(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    Ok(Json(services::recent_provides(&state.repo).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(headers: &HeaderMap) -> Vec<String> {
        headers
            .get_all(SANSHAIN_WARNING)
            .iter()
            .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
            .collect()
    }

    #[test]
    fn every_warning_is_its_own_ascii_header_line() {
        let mut headers = HeaderMap::new();
        append_warnings(
            &mut headers,
            &[
                "no sanshain-branch 'Größe' - not recorded".to_string(),
                "dash — and emoji 🎉".to_string(),
            ],
        );
        assert_eq!(
            lines(&headers),
            vec![
                "no sanshain-branch 'Gr\\u{00F6}\\u{00DF}e' - not recorded".to_string(),
                "dash \\u{2014} and emoji \\u{1F389}".to_string()
            ]
        );
    }

    #[test]
    fn control_characters_become_spaces_and_no_warning_adds_no_header() {
        let mut headers = HeaderMap::new();
        append_warnings(&mut headers, &[]);
        assert!(headers.is_empty());
        append_warnings(
            &mut headers,
            &["line one\r\nline two\tend\u{85}".to_string()],
        );
        assert_eq!(
            lines(&headers),
            vec!["line one  line two end\\u{0085}".to_string()]
        );
    }
}
