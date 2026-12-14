use crate::domain::models::*;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use thiserror::Error;

/// Error type for authentication provider operations.
#[derive(Error, Debug)]
pub enum AuthProviderError {
    #[error("Invalid credentials")]
    InvalidCredentials,
    /// The directory refused the person for a reason it named: no entry
    /// found, or an account status such as locked or disabled.
    #[error("Refused: {}", .0.as_str())]
    Refused(SignInRefusal),
    #[error("Connection failed: {0}")]
    ConnectionFailed(String),
    /// The directory could not be reached at all: the hostname did not
    /// resolve, or no TCP connection came up. Distinct from
    /// [`Self::ConnectionFailed`], which covers everything the directory
    /// itself answered or stalled on; the message already explains itself.
    #[error("{0}")]
    Unreachable(String),
    #[error("Internal error: {0}")]
    Internal(String),
}

/// Port trait for pluggable authentication providers.
pub trait AuthProvider: Send + Sync {
    /// Authenticate a user by username and password.
    fn authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> impl Future<Output = Result<AuthenticatedUser, AuthProviderError>> + Send;

    /// Test connectivity to the auth backend.
    fn test_connection(&self) -> impl Future<Output = Result<(), AuthProviderError>> + Send;
}

/// Port for reading a user's group membership from the directory.
///
/// Separate from [`AuthProvider`] because it answers a different question at a
/// different time: authentication happens once, at login, with the user's
/// password; membership has to be re-read afterwards, without one, or a change
/// in the directory would never take effect.
pub trait DirectoryGroups: Send + Sync {
    fn groups_for(
        &self,
        username: &str,
    ) -> impl Future<Output = Result<Vec<String>, AuthProviderError>> + Send;
}

/// A group found in the directory: its DN, which is how Sanshain stores it
/// (what `memberOf` answers), and its common name to show.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DirectoryGroup {
    pub dn: String,
    pub name: String,
}

/// Port for finding directory groups by name, so an administrator can add a
/// team like `carla` without knowing its DN.
pub trait DirectoryGroupSearch: Send + Sync {
    /// Groups whose common name contains `text`, at most `limit` of them.
    fn find_groups(
        &self,
        text: &str,
        limit: i32,
    ) -> impl Future<Output = Result<Vec<DirectoryGroup>, AuthProviderError>> + Send;
}

/// What an OIDC login round-trip must carry across the redirect: the provider
/// URL to send the browser to, and the CSRF state, nonce and PKCE verifier the
/// callback checks against.
pub struct OidcAuthorizeUrl {
    pub url: String,
    pub state: String,
    pub nonce: String,
    pub pkce_verifier: String,
}

/// The identity a verified ID token resolves to.
pub struct OidcClaims {
    pub username: String,
    /// The `name` claim, the person's name to show.
    pub name: Option<String>,
    pub email: Option<String>,
    pub groups: Vec<String>,
}

/// Port for the OIDC browser-login round-trip (discovery, PKCE
/// authorization-code flow, ID-token verification).
///
/// Separate from [`AuthProvider`] because OIDC never sees a password: the
/// provider authenticates the human and hands back a verified identity.
pub trait OidcFlow: Send + Sync {
    /// Build the provider authorization URL plus the state/nonce/PKCE the
    /// callback verifies against.
    fn authorize_url(
        &self,
        config: &OidcConfig,
    ) -> impl Future<Output = Result<OidcAuthorizeUrl, AppError>> + Send;

    /// Exchange the authorization code for tokens, verify the ID token, and
    /// resolve the identity. A verification failure is an authentication
    /// failure.
    fn exchange_and_verify(
        &self,
        config: &OidcConfig,
        code: String,
        pkce_verifier: String,
        expected_nonce: String,
    ) -> impl Future<Output = Result<OidcClaims, AppError>> + Send;
}

#[derive(Error, Debug)]
pub enum RepositoryError {
    #[error("Not Found")]
    NotFound,
    #[error("Conflict")]
    Conflict,
    #[error("Internal Error: {0}")]
    Internal(String),
}

/// Port for all persistence operations required by the application layer.
pub struct RecordDependencyParams<'a> {
    pub client_id: i64,
    pub spec_version_id: i64,
    pub api_type: ApiType,
    pub path: &'a str,
    pub normalized_path: &'a str,
    pub method: &'a str,
}

/// One trunk pin to record (ADR-0004). The version is by value — the trunk
/// store never references a `spec_versions` row id.
pub struct RecordTrunkPinParams<'a> {
    pub client_id: i64,
    pub service_id: i64,
    pub api_type: ApiType,
    pub version: crate::domain::models::SemVer,
    pub path: &'a str,
    pub normalized_path: &'a str,
    pub method: &'a str,
    pub now_iso: &'a str,
}

/// The dependencies of one Consumer on one Producer to drop (san-1018), in
/// the dev graph (rows deleted) and the main graph (open trunk pins closed,
/// the closed rows stay as timeline). `api_type` narrows it to one API
/// family. `keep` names the endpoints `(normalized_path, method)` that stay:
/// in the dev graph only at `keep_version_id`, in the main graph at any
/// version (a trunk pin's version moves when it is recorded). An empty
/// `keep` drops all of them.
pub struct DropConsumerDependencies<'a> {
    pub consumer: &'a str,
    pub producer: &'a str,
    pub api_type: Option<ApiType>,
    pub keep_version_id: Option<i64>,
    pub keep: &'a [(String, String)],
    pub now_iso: &'a str,
}

pub type EndpointDetails = (i64, String, bool);
pub type EndpointMap = HashMap<(String, String), EndpointDetails>;

/// Everything one successful Provide persists, atomically: the version-line
/// entry (inserted, overwritten, or promoted in place) and its full endpoint
/// set (replaced wholesale). The *decision* whether this write is allowed —
/// GA immutability, promotion, mislabel checks — is the application layer's;
/// the repository persists what it is handed.
pub struct UpsertSpecVersion<'a> {
    pub service_id: i64,
    pub api_type: ApiType,
    pub version: SemVer,
    pub stability: Stability,
    pub content: &'a str,
    pub content_hash: &'a str,
    /// The Actor to credit for this version's content. The application layer
    /// decides: the caller, or — on a same-content promotion — the snapshot's
    /// original provider.
    pub provided_by: &'a str,
    /// Compare-and-set: when `Some`, an overwrite only lands if the stored
    /// row still carries this content hash; a mismatch is a `Conflict`.
    /// `None` skips the check (ordinary provides).
    pub expected_prior_hash: Option<&'a str>,
    pub now_iso: &'a str,
    pub endpoints: Vec<EndpointRecord>,
    /// Webhook events (#47) describing this Provide, written in the same
    /// transaction as the version-line entry so a fact never lacks its event.
    pub outbox: Vec<NewWebhookEvent>,
}

/// One version-line entry's stored text, rewritten in place by the one-time
/// line-ending/BOM normalization (ADR-0008). Only text and hash move — the
/// row's identity, stability, attribution and timestamps stay as they were.
pub struct RewriteSpecText<'a> {
    pub spec_version_id: i64,
    pub content: &'a str,
    pub content_hash: &'a str,
    /// `(endpoint id, new snippet)` for every snippet that changed.
    pub endpoint_texts: &'a [(i64, String)],
}

/// Content of a new audit-log entry — everything except the acting username,
/// which the caller resolves from the request context.
///
/// `Default` so a call site names only the fields it means: two optional
/// fields added here previously forced `None` into every one of ~40 existing
/// constructions, which is a lot of churn for no meaning.
#[derive(Default)]
pub struct NewAuditLog<'a> {
    pub action: &'a str,
    pub details: &'a str,
    pub service: Option<&'a str>,
    pub version: Option<&'a str>,
    pub action_type: Option<&'a str>,
    pub diff: Option<&'a str>,
    /// The declared stream (ADR-0005): `trunk`, a sanshain-branch's tag
    /// name, or `None` for calls outside the stream model. The *label* the
    /// call was made with — see `branch_id` for the identity.
    pub stream: Option<&'a str>,
    /// The sanshain-branch this entry belongs to, when the stream names one.
    /// Identity, so a rename does not orphan the row and a reused name does
    /// not absorb a dead branch's history. `None` for `trunk` and for calls
    /// outside the stream model.
    pub branch_id: Option<i64>,
}

/// An API token to store: the hash, never the raw token.
#[derive(Clone, Copy, Debug)]
pub struct NewApiToken<'a> {
    pub id: &'a str,
    pub user_id: i64,
    pub name: &'a str,
    pub token_hash: &'a str,
    pub scope: ApiTokenScope,
    pub created_at: &'a str,
    pub expires_at: &'a str,
    /// The administrator issuing it for a service account.
    pub issued_by: Option<&'a str>,
}

/// A hook to store, with its secret in full (the worker signs with it) and
/// the hint the listing shows instead.
#[derive(Clone, Debug)]
pub struct NewWebhook<'a> {
    pub scope: &'a WebhookScope,
    pub url: &'a str,
    pub format: WebhookFormat,
    pub event_types: &'a [WebhookEventType],
    pub producer_glob: Option<&'a str>,
    pub secret: &'a str,
    pub secret_hint: &'a str,
    pub allow_list_exempt: bool,
    pub created_by: &'a str,
    pub created_at: &'a str,
}

/// One outbound webhook POST, as the worker hands it to the sender.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebhookRequest {
    pub url: String,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

/// What came back: the status only — a receiver's body is never read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebhookResponse {
    pub status: u16,
}

/// Port for the outbound HTTP POST of a webhook delivery (#47). A transport
/// error (connect, timeout, TLS) is the `Err` text; any answered status is
/// `Ok`, and the worker decides what it means.
pub trait WebhookSender: Send + Sync {
    fn send(
        &self,
        request: WebhookRequest,
    ) -> impl Future<Output = Result<WebhookResponse, String>> + Send;
}

pub trait SpecRepository: Send + Sync {
    /// Liveness/readiness check against the backing store: runs a trivial query
    /// (`SELECT 1`) to confirm the connection pool can reach the database.
    fn ping(&self) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Persist one Provide atomically: insert the version-line entry, or
    /// overwrite/promote the existing row for the same
    /// `(service, api_type, version)` — keeping its `created_at` and identity —
    /// and replace its endpoint set wholesale. Returns the entry's id.
    fn upsert_spec_version(
        &self,
        params: UpsertSpecVersion<'_>,
    ) -> impl Future<Output = Result<i64, RepositoryError>> + Send;

    /// Rewrite one entry's document, content hash and endpoint snippets in
    /// place, atomically, without touching anything else on the row
    /// (ADR-0008's one-time normalization).
    fn rewrite_spec_text(
        &self,
        params: RewriteSpecText<'_>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// The version-line entry for `(service, api_type, version)`, if any.
    fn find_spec_version(
        &self,
        service_id: i64,
        api_type: ApiType,
        version: SemVer,
    ) -> impl Future<Output = Result<Option<SpecVersionMeta>, RepositoryError>> + Send;

    /// Every version-line entry of one Producer, all API types.
    fn list_spec_versions(
        &self,
        service_id: i64,
    ) -> impl Future<Output = Result<Vec<SpecVersionMeta>, RepositoryError>> + Send;

    /// Every version-line entry instance-wide, with its Producer's name and
    /// its endpoint count. Feeds the producers listing and the graph.
    fn list_all_spec_versions(
        &self,
    ) -> impl Future<Output = Result<Vec<(String, SpecVersionMeta, i64)>, RepositoryError>> + Send;

    /// The full provided document stored for a version-line entry.
    fn get_spec_content(
        &self,
        spec_version_id: i64,
    ) -> impl Future<Output = Result<Option<String>, RepositoryError>> + Send;

    /// Delete one version-line entry (endpoints and dependencies cascade).
    /// Returns whether it existed.
    fn delete_spec_version(
        &self,
        spec_version_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Record that a version was successfully required (use-based snapshot
    /// expiry counts requires as use).
    fn touch_spec_version_required(
        &self,
        spec_version_id: i64,
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Record that a version was re-provided with identical content — the
    /// idempotent no-op still counts as "provided" for use-based snapshot
    /// expiry, so only `updated_at` moves.
    fn touch_spec_version_provided(
        &self,
        spec_version_id: i64,
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Stamp the entry as trunk's current version (ADR-0004): a real
    /// trunk-flagged Provide — including the idempotent no-op — refreshes
    /// `trunk_provided_at` — and records the version as trunk's member version
    /// of its line (append-only: a different version closes the open record
    /// and inserts; the same version refreshes its `last_provided_at`).
    fn touch_spec_version_trunk(
        &self,
        spec_version_id: i64,
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    // --- Version origin: what the providing build said about why ---

    /// Replace a version's origin; an empty one removes the row.
    fn set_version_origin(
        &self,
        spec_version_id: i64,
        origin: &VersionOrigin,
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// One version's origin, `None` when no build said anything.
    fn get_version_origin(
        &self,
        spec_version_id: i64,
    ) -> impl Future<Output = Result<Option<VersionOrigin>, RepositoryError>> + Send;

    /// Every stored origin, by version-line entry id.
    fn list_version_origins(
        &self,
    ) -> impl Future<Output = Result<BTreeMap<i64, VersionOrigin>, RepositoryError>> + Send;

    // --- Annotations (#91): project-declared entries the build fills in ---

    /// Store a version's annotations per name: each name sent replaces its
    /// value, names not sent stay. With `only_missing`, a name already set
    /// keeps its value (the no-op re-provide only fills in).
    fn upsert_version_annotations(
        &self,
        spec_version_id: i64,
        annotations: &[Annotation],
        only_missing: bool,
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// One version's annotations, sorted by name.
    fn get_version_annotations(
        &self,
        spec_version_id: i64,
    ) -> impl Future<Output = Result<Vec<Annotation>, RepositoryError>> + Send;

    /// Every version's annotations, by version-line entry id.
    fn list_version_annotations(
        &self,
    ) -> impl Future<Output = Result<BTreeMap<i64, Vec<Annotation>>, RepositoryError>> + Send;

    /// Every snapshot of a Product (san-1033), in no particular order.
    fn list_product_snapshots(
        &self,
        product_id: i64,
    ) -> impl Future<Output = Result<Vec<ProductSnapshot>, RepositoryError>> + Send;

    /// Insert a Product snapshot, or replace the one of its chart version
    /// with its members.
    fn save_product_snapshot(
        &self,
        product_id: i64,
        snapshot: &ProductSnapshot,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Move a Product snapshot to another chart version (san-1045). `false`
    /// when the Product has no snapshot of `from`; the caller makes sure `to`
    /// is free.
    fn rename_product_snapshot(
        &self,
        product_id: i64,
        from: &str,
        to: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Record a Pin under a Consumer's require-set hash (san-1032): a hash
    /// seen for the first time gets the Consumer's next number. Returns the
    /// number.
    fn record_require_set(
        &self,
        consumer: &str,
        hash: &str,
        pin: &RequireSetPin,
        now_iso: &str,
    ) -> impl Future<Output = Result<i64, RepositoryError>> + Send;

    /// A Consumer's require-set versions, ascending, each with its Pins.
    fn list_require_sets(
        &self,
        consumer: &str,
    ) -> impl Future<Output = Result<Vec<RequireSet>, RepositoryError>> + Send;

    /// Store a system's annotations per name, the latest call winning.
    fn upsert_system_annotations(
        &self,
        system: &str,
        annotations: &[Annotation],
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// One system's annotations, sorted by name.
    fn get_system_annotations(
        &self,
        system: &str,
    ) -> impl Future<Output = Result<Vec<Annotation>, RepositoryError>> + Send;

    /// Every system's annotations, by system name.
    fn list_system_annotations(
        &self,
    ) -> impl Future<Output = Result<BTreeMap<String, Vec<Annotation>>, RepositoryError>> + Send;

    /// Remove a system's annotations.
    fn delete_system_annotations(
        &self,
        system: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Retire a system by name (san-1075). In one transaction: record it,
    /// close its own open trunk pins (where it is the Consumer) and its open
    /// trunk member versions, and clear its trunk version markers. Pins of
    /// other Consumers on it stay; history stays. Answers whether it was not
    /// retired before (a second retire changes nothing).
    fn retire_system(
        &self,
        name: &str,
        retired_by: &str,
        now_iso: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Un-retire a system. Answers whether it was retired.
    fn unretire_system(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Every retired system, by name.
    fn list_retired_systems(
        &self,
    ) -> impl Future<Output = Result<Vec<RetiredSystem>, RepositoryError>> + Send;

    /// Record trunk pins, append-only (ADR-0004/0005): per pin key, a
    /// different version closes the open record and inserts a new one; the
    /// same version only refreshes the open record's `last_required_at`.
    /// Nothing is ever overwritten or deleted — closed records are the
    /// timeline.
    fn record_trunk_pins(
        &self,
        pins: Vec<RecordTrunkPinParams<'_>>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Drop a Consumer's dependencies on one Producer (san-1018), see
    /// [`DropConsumerDependencies`]. Returns how many dev rows were deleted
    /// plus how many trunk pins were closed.
    fn drop_consumer_dependencies(
        &self,
        drop: DropConsumerDependencies<'_>,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    /// The current trunk pin set — one entry per open record, joined to
    /// client/service names. The main graph's edges.
    fn list_current_trunk_pins(
        &self,
    ) -> impl Future<Output = Result<Vec<TrunkPinInfo>, RepositoryError>> + Send;

    /// Create a sanshain-branch record (ADR-0005). `Conflict` when the name
    /// is already taken by a live branch.
    fn insert_branch(
        &self,
        name: &str,
        created_at: &str,
        created_by: &str,
        source: &str,
        as_of: &str,
        outbox: Vec<NewWebhookEvent>,
    ) -> impl Future<Output = Result<i64, RepositoryError>> + Send;

    fn find_branch(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<BranchInfo>, RepositoryError>> + Send;

    fn list_branches(
        &self,
    ) -> impl Future<Output = Result<Vec<BranchInfo>, RepositoryError>> + Send;

    /// Copy the trunk graph as it was at `as_of` into the branch as its
    /// initial open rows (`valid_from = now_iso`). A row was current at
    /// `as_of` iff `valid_from <= as_of` and (`valid_to` is NULL or
    /// `valid_to > as_of`).
    fn copy_trunk_graph_to_branch(
        &self,
        branch_id: i64,
        as_of: &str,
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Same as [`SpecRepository::copy_trunk_graph_to_branch`], sourcing from
    /// another branch's graph at `as_of`.
    fn copy_branch_graph_to_branch(
        &self,
        target_branch_id: i64,
        source_branch_id: i64,
        as_of: &str,
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// A branch's pin set: the rows current at `at`, or the open rows when
    /// `at` is `None`.
    fn list_branch_pins(
        &self,
        branch_id: i64,
        at: Option<&str>,
    ) -> impl Future<Output = Result<Vec<TrunkPinInfo>, RepositoryError>> + Send;

    /// The trunk pin set as it was at `at` (rows current at that instant).
    fn list_trunk_pins_at(
        &self,
        at: &str,
    ) -> impl Future<Output = Result<Vec<TrunkPinInfo>, RepositoryError>> + Send;

    /// Every open and close event of a graph's stores — its pins, its member
    /// versions and its periphery — ascending by instant. `None` = trunk;
    /// `Some` = a branch. The timeline's marks and what they say (ADR-0005,
    /// san-1067).
    fn list_graph_changes(
        &self,
        branch_id: Option<i64>,
    ) -> impl Future<Output = Result<Vec<GraphChange>, RepositoryError>> + Send;

    /// Reverse lookup (ADR-0005): every (api_type, version, branch) a
    /// producer is referenced by across all branches' open records.
    fn list_branch_memberships_for_service(
        &self,
        service_id: i64,
    ) -> impl Future<Output = Result<Vec<BranchMembership>, RepositoryError>> + Send;

    /// Names of branches whose graph or member versions reference this
    /// (service, api_type, version) by value in an open record — surfaced in
    /// the delete-version warning (ADR-0005).
    fn list_branches_referencing(
        &self,
        service_id: i64,
        api_type: ApiType,
        version: SemVer,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Trunk TTL cleanup (ADR-0004/0005): close open trunk pins not
    /// re-required since the cutoff, clear stale trunk version markers and
    /// close trunk member versions not provided since. Rows are closed, never deleted — history is the timeline. Returns how
    /// many pins were closed.
    fn close_expired_trunk_data(
        &self,
        cutoff_iso: &str,
        now_iso: &str,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    /// Rename a branch — identity is the id, so membership, timeline and
    /// audit stamps survive. `Conflict` when the new name is already live.
    fn rename_branch(
        &self,
        branch_id: i64,
        new_name: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Delete a branch and (cascading) its graph rows; frees the name.
    fn delete_branch(
        &self,
        branch_id: i64,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Record pins on a branch's graph, with exactly the append semantics of
    /// [`SpecRepository::record_trunk_pins`] — the hotfix act (ADR-0005).
    fn record_branch_pins(
        &self,
        branch_id: i64,
        pins: Vec<RecordTrunkPinParams<'_>>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Mark the producer's member version within a branch (tag-flagged
    /// Provide): a different version closes the open record and inserts; the
    /// same version refreshes nothing (already current). Append-only.
    fn record_branch_member_version(
        &self,
        branch_id: i64,
        service_id: i64,
        api_type: ApiType,
        version: SemVer,
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Delete snapshot entries that were neither provided nor required since
    /// the cutoff — GA entries are never age-culled. Returns how many died.
    fn delete_expired_snapshots(
        &self,
        cutoff_iso: &str,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    /// Names of the Consumers currently recorded as depending on a version —
    /// shown before a delete-version is confirmed.
    fn list_version_dependents(
        &self,
        spec_version_id: i64,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Ensure a service exists and return its ID.
    fn ensure_service(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<i64, RepositoryError>> + Send;

    /// Find a service by name (read-only, does not create). Returns None if not found.
    fn find_service(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<i64>, RepositoryError>> + Send;

    /// Get a service name by its ID. Returns None if not found.
    fn get_service_name_by_id(
        &self,
        service_id: i64,
    ) -> impl Future<Output = Result<Option<String>, RepositoryError>> + Send;

    /// Fetch all endpoints of one version-line entry.
    fn get_endpoints_for_version(
        &self,
        spec_version_id: i64,
    ) -> impl Future<Output = Result<Vec<EndpointRecord>, RepositoryError>> + Send;

    /// Ensure a client exists and return its ID.
    fn ensure_client(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<i64, RepositoryError>> + Send;

    /// Find an endpoint of a version-line entry by path and method (lenient
    /// path matching via the normalized path). Returns
    /// (endpoint_id, yaml_content, deprecated).
    fn find_endpoint(
        &self,
        spec_version_id: i64,
        api_type: ApiType,
        path: &str,
        method: &str,
    ) -> impl Future<Output = Result<Option<(i64, String, bool)>, RepositoryError>> + Send;

    /// Find multiple endpoints of a version-line entry by path and method.
    /// Returns a map of (path, method) to (endpoint_id, yaml_content).
    fn find_endpoints_bulk(
        &self,
        spec_version_id: i64,
        api_type: ApiType,
        endpoints: &[(String, String)],
    ) -> impl Future<Output = Result<EndpointMap, RepositoryError>> + Send;

    /// Record a client dependency on an endpoint.
    fn record_dependency(
        &self,
        params: RecordDependencyParams,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Record multiple client dependencies at once, with the webhook events
    /// (#47) describing the require in the same transaction.
    fn record_dependencies_bulk(
        &self,
        params: Vec<RecordDependencyParams>,
        outbox: Vec<NewWebhookEvent>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Get the full, instance-wide dependency report.
    fn get_report(&self) -> impl Future<Output = Result<DependencyReport, RepositoryError>> + Send;

    /// Delete all services and their versions, endpoints, and related dependencies.
    fn delete_all_services(&self) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    /// Delete all clients and their dependencies.
    fn delete_all_clients(&self) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    /// Delete all users who are not *effective* administrators — spared are
    /// users with a direct `admin` grant, users holding `admin` through a
    /// stored group membership, and the configuration-held root usernames in
    /// `spare_usernames` (who need no stored grant at all).
    fn delete_all_non_admin_users(
        &self,
        spare_usernames: &[String],
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    /// Nuke the entire database: delete all data from all tables (except settings and the calling admin user).
    fn nuke_database(
        &self,
        keep_user_id: Option<i64>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Delete a service and all its versions, endpoints, and related dependencies.
    fn delete_producer(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Delete a client and all its dependencies.
    fn delete_consumer(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// List all services.
    fn list_producers(&self) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// List all services with metadata (icon, domain). Version lines are
    /// populated by the application layer from `list_all_spec_versions`.
    fn list_producers_detailed(
        &self,
    ) -> impl Future<Output = Result<Vec<ProducerSummary>, RepositoryError>> + Send;

    /// Update service metadata (icon, domain).
    fn update_producer_metadata(
        &self,
        service_name: &str,
        icon: Option<&str>,
        domain: Option<&str>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Mark a Producer as external or not. Answers whether it exists.
    fn set_producer_external(
        &self,
        service_name: &str,
        external: bool,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// List all clients.
    fn list_consumers(&self) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Every endpoint a client is recorded as depending on, with the pinned
    /// version and its current stability.
    fn list_consumer_endpoints(
        &self,
        client_name: &str,
    ) -> impl Future<Output = Result<Vec<ConsumerEndpointInfo>, RepositoryError>> + Send;

    /// Endpoints across all Producers matching `search` (see
    /// [`EndpointSearch`]), ordered by Producer, API type, version, path and
    /// method. Feeds the MCP `find_endpoint` tool.
    fn search_endpoints(
        &self,
        search: &EndpointSearch,
    ) -> impl Future<Output = Result<Vec<EndpointSearchHit>, RepositoryError>> + Send;

    // --- Auth ---

    /// Count total users.
    fn user_count(&self) -> impl Future<Output = Result<i64, RepositoryError>> + Send;

    /// Find a user by username.
    fn find_user(
        &self,
        username: &str,
    ) -> impl Future<Output = Result<Option<User>, RepositoryError>> + Send;

    /// Create a new user.
    fn create_user(
        &self,
        username: &str,
        password_hash: &str,
        approved: bool,
    ) -> impl Future<Output = Result<User, RepositoryError>> + Send;

    /// Update a user's password hash.
    fn update_password(
        &self,
        user_id: i64,
        new_hash: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// List all users (id, username, approved).
    fn list_users(&self) -> impl Future<Output = Result<Vec<User>, RepositoryError>> + Send;

    /// Approve a user by ID.
    fn approve_user(
        &self,
        user_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Delete a user by ID.
    fn delete_user(
        &self,
        user_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Create a session for a user, returning the session with a generated token.
    fn create_session(
        &self,
        user_id: i64,
        expires_at: &str,
    ) -> impl Future<Output = Result<Session, RepositoryError>> + Send;

    /// Create a session for a user with a specific token.
    fn create_session_with_token(
        &self,
        user_id: i64,
        token: &str,
        expires_at: &str,
    ) -> impl Future<Output = Result<Session, RepositoryError>> + Send;

    /// Validate a session token, returning the user and session if valid and not expired.
    fn validate_session(
        &self,
        token: &str,
    ) -> impl Future<Output = Result<Option<(User, Session)>, RepositoryError>> + Send;

    /// Delete a session (logout).
    fn delete_session(
        &self,
        token: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Record that `user_id` just signed in through `method`.
    fn record_user_sign_in(
        &self,
        user_id: i64,
        method: SignInMethod,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Set the name shown for `user_id`; `None` clears it.
    fn set_display_name(
        &self,
        user_id: i64,
        display_name: Option<&str>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Set the Gravatar key of `user_id`; `None` clears it.
    fn set_avatar_hash(
        &self,
        user_id: i64,
        avatar_hash: Option<&str>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Set the Gravatar key of the address `user_id` chose; `None` clears it.
    fn set_own_avatar_hash(
        &self,
        user_id: i64,
        own_avatar_hash: Option<&str>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Record the directory ID of `user_id`.
    fn set_directory_id(
        &self,
        user_id: i64,
        directory_id: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// The user carrying this directory ID, if any.
    fn find_user_by_directory_id(
        &self,
        directory_id: &str,
    ) -> impl Future<Output = Result<Option<User>, RepositoryError>> + Send;

    /// Give `user_id` a new username.
    fn rename_user(
        &self,
        user_id: i64,
        username: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Fold `from` into `into` in one transaction: roles, group memberships,
    /// maintainerships, favourites, API tokens and sessions move over (what
    /// `into` has already stays), then `from` is deleted.
    fn merge_user_into(
        &self,
        from: i64,
        into: i64,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Every stored user profile.
    fn list_user_profiles(
        &self,
    ) -> impl Future<Output = Result<Vec<UserProfile>, RepositoryError>> + Send;

    /// One user's stored profile; `None` when nothing was stored for them yet.
    fn get_user_profile(
        &self,
        user_id: i64,
    ) -> impl Future<Output = Result<Option<UserProfile>, RepositoryError>> + Send;

    /// Record how the session behind `token` signed in.
    fn set_session_sign_in(
        &self,
        token: &str,
        method: SignInMethod,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// How the session behind `token` signed in: `None` for an unknown token
    /// or a session started before this was recorded.
    fn session_sign_in(
        &self,
        token: &str,
    ) -> impl Future<Output = Result<Option<SignInMethod>, RepositoryError>> + Send;

    /// Remove sessions and API tokens whose `expires_at` has passed. Validation
    /// already refuses them, so this reclaims storage and keeps the credential
    /// tables from being an ever-growing record of every login. Returns how
    /// many rows went.
    fn delete_expired_credentials(
        &self,
        now_iso: &str,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    /// Get a setting value by key.
    fn get_setting(
        &self,
        key: &str,
    ) -> impl Future<Output = Result<Option<String>, RepositoryError>> + Send;

    /// Set a setting value.
    fn set_setting(
        &self,
        key: &str,
        value: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    // --- API Tokens ---

    /// Create an API token (stores the hash, not the raw token).
    fn create_api_token(
        &self,
        token: NewApiToken<'_>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// List all API tokens for a user (never includes raw token).
    fn list_api_tokens(
        &self,
        user_id: i64,
    ) -> impl Future<Output = Result<Vec<ApiToken>, RepositoryError>> + Send;

    /// Delete an API token by ID (only if owned by user_id). Returns whether a
    /// token was actually deleted, so the caller can answer 404 rather than
    /// reporting success for a token that never existed.
    ///
    /// Deliberately does *not* return the token's name: audit entries for token
    /// revocation must not record it (a name its creator considered private
    /// cannot be redacted from a permanent audit log afterwards), so the name
    /// is not handed to callers who might log it.
    fn delete_api_token(
        &self,
        token_id: &str,
        user_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Validate an API token hash, returning the token's identity if it exists
    /// and is not expired. Does not stamp `last_used_at` — that is
    /// [`touch_api_token`](Self::touch_api_token), which the application layer
    /// calls at most once a minute per token.
    fn validate_api_token(
        &self,
        token_hash: &str,
    ) -> impl Future<Output = Result<Option<ApiTokenIdentity>, RepositoryError>> + Send;

    /// Record that the token was used at `used_at` (ISO instant).
    fn touch_api_token(
        &self,
        token_id: &str,
        used_at: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Delete dependency rows whose `last_seen_at` is older than the given cutoff ISO timestamp.
    /// Returns the number of deleted rows.
    fn delete_stale_dependencies(
        &self,
        cutoff_iso: &str,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    // --- Roles and Groups ---

    /// Grant a role to a user. Granting a role already held is a no-op.
    fn grant_user_role(
        &self,
        user_id: i64,
        role: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Revoke a role from a user. Returns whether a grant was actually removed.
    fn revoke_user_role(
        &self,
        user_id: i64,
        role: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Roles granted directly to a user, ignoring any held via a group.
    fn list_user_roles(
        &self,
        user_id: i64,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Every role name a user holds from stored grants — directly, or through a
    /// group whose membership Sanshain stores.
    ///
    /// Directory-sourced groups are deliberately absent: their membership is not
    /// stored, so it is resolved above the repository where the directory can be
    /// consulted.
    fn effective_stored_roles(
        &self,
        user_id: i64,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Create a group, or return the existing one with the same name and source.
    fn create_group(
        &self,
        name: &str,
        source: GroupSource,
    ) -> impl Future<Output = Result<Group, RepositoryError>> + Send;

    /// Rename a group. Returns whether the group existed.
    fn rename_group(
        &self,
        group_id: i64,
        name: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Delete a group along with its membership and role grants. Returns whether
    /// the group existed.
    fn delete_group(
        &self,
        group_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// All groups, of every source.
    fn list_groups(&self) -> impl Future<Output = Result<Vec<Group>, RepositoryError>> + Send;

    /// Replace a group's role grants with exactly `roles`.
    fn set_group_roles(
        &self,
        group_id: i64,
        roles: &[String],
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Roles granted to a group.
    fn list_group_roles(
        &self,
        group_id: i64,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Add a user to a group. Adding an existing member is a no-op.
    fn add_group_member(
        &self,
        group_id: i64,
        user_id: i64,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Remove a user from a group. Returns whether they were a member.
    fn remove_group_member(
        &self,
        group_id: i64,
        user_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Ids of the users stored as members of a group. Empty for a
    /// directory-sourced group, which stores no membership.
    fn list_group_member_ids(
        &self,
        group_id: i64,
    ) -> impl Future<Output = Result<Vec<i64>, RepositoryError>> + Send;

    // --- Maintainer Scope ---

    /// Assign a user as maintainer of a Producer. Reassigning is a no-op.
    fn add_user_maintainer(
        &self,
        service_id: i64,
        user_id: i64,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Remove a user's maintainership. Returns whether they held it.
    fn remove_user_maintainer(
        &self,
        service_id: i64,
        user_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Assign a group as maintainer of a Producer. Reassigning is a no-op.
    fn add_group_maintainer(
        &self,
        service_id: i64,
        group_id: i64,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Remove a group's maintainership. Returns whether it held it.
    fn remove_group_maintainer(
        &self,
        service_id: i64,
        group_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Users assigned directly as maintainers of a Producer.
    fn list_user_maintainer_ids(
        &self,
        service_id: i64,
    ) -> impl Future<Output = Result<Vec<i64>, RepositoryError>> + Send;

    /// Groups assigned as maintainers of a Producer.
    fn list_group_maintainer_ids(
        &self,
        service_id: i64,
    ) -> impl Future<Output = Result<Vec<i64>, RepositoryError>> + Send;

    /// Names of every Producer any of `group_ids` maintains. Used to expand a
    /// caller's directory groups into the Producers they confer.
    fn list_group_maintained_producers(
        &self,
        group_ids: &[i64],
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Every (producer name, maintainer user id) pair, instance-wide. Feeds
    /// the aggregate maintainers listing in one query instead of one per
    /// Producer.
    fn list_all_user_maintainers(
        &self,
    ) -> impl Future<Output = Result<Vec<(String, i64)>, RepositoryError>> + Send;

    /// Every (producer name, maintainer group id) pair, instance-wide.
    fn list_all_group_maintainers(
        &self,
    ) -> impl Future<Output = Result<Vec<(String, i64)>, RepositoryError>> + Send;

    /// Whether a user maintains a Producer, directly or through a group whose
    /// membership Sanshain stores.
    ///
    /// Directory-sourced groups are resolved above the repository, where the
    /// directory can be consulted, and combined with this answer.
    fn maintains_producer(
        &self,
        user_id: i64,
        service_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Names of the Producers a user maintains, directly or through a stored
    /// group membership.
    fn list_maintained_producers(
        &self,
        user_id: i64,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    // --- Products (#76, ADR-0011) ---

    /// Create a Product with no members. `Conflict` when a Product of that
    /// name exists; a system of that name is no conflict.
    fn create_product(
        &self,
        name: &str,
        now_iso: &str,
    ) -> impl Future<Output = Result<Product, RepositoryError>> + Send;

    /// Delete a Product with its members and Product Maintainer grants. The
    /// member systems are untouched. Returns whether it existed.
    fn delete_product(
        &self,
        product_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Every Product with its members, sorted by name.
    fn list_products(&self) -> impl Future<Output = Result<Vec<Product>, RepositoryError>> + Send;

    /// One Product by name, with its members.
    fn find_product(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<Product>, RepositoryError>> + Send;

    /// Add a member. A system that is a member already keeps its row and
    /// origin. Returns whether a row was added.
    fn add_product_member(
        &self,
        product_id: i64,
        system: &str,
        origin: ProductMemberOrigin,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Remove a member, whatever its origin. Returns whether it was one.
    fn remove_product_member(
        &self,
        product_id: i64,
        system: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Apply a chart's system names as one unit: every listed system becomes
    /// a `helm` member (inserted, or switched from `manual`), every `helm`
    /// member not listed is removed, `manual` members not listed stay.
    fn apply_product_import(
        &self,
        product_id: i64,
        systems: &[String],
    ) -> impl Future<Output = Result<ProductImportChanges, RepositoryError>> + Send;

    /// Assign a user as Product Maintainer. Reassigning is a no-op.
    fn add_product_user_maintainer(
        &self,
        product_id: i64,
        user_id: i64,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Remove a user's Product maintainership. Returns whether they held it.
    fn remove_product_user_maintainer(
        &self,
        product_id: i64,
        user_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Assign a group as Product Maintainer. Reassigning is a no-op.
    fn add_product_group_maintainer(
        &self,
        product_id: i64,
        group_id: i64,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Remove a group's Product maintainership. Returns whether it held it.
    fn remove_product_group_maintainer(
        &self,
        product_id: i64,
        group_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Users assigned directly as Product Maintainers, by id.
    fn list_product_user_maintainer_ids(
        &self,
        product_id: i64,
    ) -> impl Future<Output = Result<Vec<i64>, RepositoryError>> + Send;

    /// Groups assigned as Product Maintainers, by id.
    fn list_product_group_maintainer_ids(
        &self,
        product_id: i64,
    ) -> impl Future<Output = Result<Vec<i64>, RepositoryError>> + Send;

    /// Whether a user maintains a Product, directly or through a group whose
    /// membership Sanshain stores. Directory groups are resolved above.
    fn maintains_product(
        &self,
        user_id: i64,
        product_id: i64,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Names of the Products a user maintains, directly or through a stored
    /// group membership, sorted.
    fn list_maintained_products(
        &self,
        user_id: i64,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Names of every Product any of `group_ids` maintains, sorted. Expands
    /// a caller's directory groups.
    fn list_group_maintained_products(
        &self,
        group_ids: &[i64],
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    // --- Service Tags ---

    /// Set tags for a service (replaces existing tags). Tags are additive with existing ones.
    fn add_service_tags(
        &self,
        service_id: i64,
        tags: &[String],
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Get all service tags as a map of service_name -> Vec<tag>.
    fn get_all_service_tags(
        &self,
    ) -> impl Future<Output = Result<HashMap<String, Vec<String>>, RepositoryError>> + Send;

    /// Remove one capability tag from a service — the retire-protocol act (#7):
    /// a Producer that no longer provides a family sheds its `messaging`/`grpc`
    /// label so the graph stops presenting it as an active provider.
    fn remove_service_tag(
        &self,
        service_id: i64,
        tag: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Close a Producer's open trunk pins for one API family (#7 retire): they
    /// leave the current main graph while the closed rows survive as timeline
    /// history (the pins are by value, see #26B). The family's open trunk
    /// member version is closed too. Returns how many pins were closed.
    fn close_trunk_pins_for_service_api(
        &self,
        service_id: i64,
        api_type: ApiType,
        now_iso: &str,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    // --- Audit Logs ---

    /// Insert an audit log record
    fn insert_audit_log(
        &self,
        username: &str,
        log: NewAuditLog<'_>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Get audit log records with filtering
    fn get_audit_logs(
        &self,
        filter: AuditLogFilter,
    ) -> impl Future<Output = Result<Vec<AuditLogEntry>, RepositoryError>> + Send;

    /// Get the recent audit log records, ordered by timestamp DESC
    fn get_recent_audit_logs(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<AuditLogEntry>, RepositoryError>> + Send;

    // --- User Favorites ---

    /// Get user favorites by item type ('service' or 'client')
    fn get_user_favorites(
        &self,
        user_id: i64,
        item_type: &str,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    /// Add a user favorite
    fn add_user_favorite(
        &self,
        user_id: i64,
        item_type: &str,
        item_name: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Remove a user favorite
    fn remove_user_favorite(
        &self,
        user_id: i64,
        item_type: &str,
        item_name: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    // --- AsyncAPI Channel Message Contracts (item #20) ---

    /// Get the message-level channel contract for `(channel, message)`, if any.
    fn get_channel_message_contract(
        &self,
        channel: &str,
        message_name: &str,
    ) -> impl Future<Output = Result<Option<ChannelMessageContract>, RepositoryError>> + Send;

    /// Insert or replace a channel message contract (owner service and payload).
    fn upsert_channel_message_contract(
        &self,
        contract: &ChannelMessageContract,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Delete the channel message contract for `(channel, message)`.
    fn delete_channel_message_contract(
        &self,
        channel: &str,
        message_name: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// List all channel message contracts (sorted by channel, message).
    fn list_channel_message_contracts(
        &self,
    ) -> impl Future<Output = Result<Vec<ChannelMessageContract>, RepositoryError>> + Send;

    // --- Harvested AsyncAPI subscriptions (item #6, ADR-0006) ---

    /// Reconcile a Producer's harvested AsyncAPI subscriptions to exactly
    /// `subs`, append-only: a subscription no longer present is closed; a new
    /// or changed one (different owner or trunk-ness) closes the old open row
    /// and opens a fresh one; an unchanged one is left. Manual requires in the
    /// pin stores are never touched — harvested edges live only here.
    fn reconcile_harvested_subscriptions(
        &self,
        client_id: i64,
        client_name: &str,
        trunk: bool,
        subs: &[HarvestedSubInput],
        now_iso: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// The current (open) harvested subscription edges — version-less consumer
    /// edges for the graph/report, sorted for determinism.
    fn list_current_harvested_subscriptions(
        &self,
    ) -> impl Future<Output = Result<Vec<HarvestedSubscription>, RepositoryError>> + Send;

    // --- Periphery from Backstage catalog-info (#46) ---

    /// Reconcile a system's periphery to exactly `resources`, append-only
    /// (ADR-0005): a resource no longer listed is closed, a new one opened, an
    /// unchanged one left. Always the dev set; with `trunk` the trunk set too,
    /// with `branch` that sanshain-branch's set (san-1052), in the same
    /// transaction. Answers whether any row was closed or opened.
    fn reconcile_periphery(
        &self,
        system: &str,
        trunk: bool,
        branch: Option<i64>,
        resources: &[String],
        now_iso: &str,
        outbox: Vec<NewWebhookEvent>,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    // --- Context from Backstage catalog-info (#48) ---

    /// Replace a system's context (owner, description, source location,
    /// links) with `context`, creating the row when none exists. Answers
    /// whether the stored context differs from before — an identical push
    /// changes nothing.
    fn upsert_system_context(
        &self,
        system: &str,
        context: &SystemContext,
        now_iso: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// One system's context, `None` when no push described it.
    fn get_system_context(
        &self,
        system: &str,
    ) -> impl Future<Output = Result<Option<SystemContext>, RepositoryError>> + Send;

    /// Every system's context, by name.
    fn list_system_contexts(
        &self,
    ) -> impl Future<Output = Result<BTreeMap<String, SystemContext>, RepositoryError>> + Send;

    /// Replace a system's context in one sanshain-branch (san-1052), written
    /// by a catalog push on that Sanshain tag. Answers whether it changed.
    fn upsert_branch_system_context(
        &self,
        branch_id: i64,
        system: &str,
        context: &SystemContext,
        now_iso: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Every system context a sanshain-branch holds, by name (san-1052).
    fn list_branch_system_contexts(
        &self,
        branch_id: i64,
    ) -> impl Future<Output = Result<BTreeMap<String, SystemContext>, RepositoryError>> + Send;

    /// Forget a system's context — when it has no role left.
    fn delete_system_context(
        &self,
        system: &str,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// The periphery edges of one set — current, or as it was at `at` —
    /// sorted by system and resource.
    fn list_periphery(
        &self,
        track: PeripheryTrack,
        at: Option<&str>,
    ) -> impl Future<Output = Result<Vec<PeripheralDependency>, RepositoryError>> + Send;

    /// The member versions of trunk or a branch — the open records, or the
    /// records current at `at` — sorted by producer and API type. Trunk's
    /// store is written by [`SpecRepository::touch_spec_version_trunk`].
    fn list_member_versions(
        &self,
        track: MemberTrack,
        at: Option<&str>,
    ) -> impl Future<Output = Result<Vec<MemberVersion>, RepositoryError>> + Send;

    // --- Webhooks (#47, ADR-0009) ---

    /// Write events to the outbox on their own — for facts that have no
    /// transaction of their own to join (a rejection, an unreadable catalog
    /// push). Each event's fan-out rows are written with it.
    fn insert_webhook_events(
        &self,
        events: &[NewWebhookEvent],
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;

    /// Names of the Consumers with a current require edge on a Producer, in
    /// the dev or the trunk graph — the fan-out of that Producer's events.
    fn list_current_consumers_of(
        &self,
        service_id: i64,
    ) -> impl Future<Output = Result<Vec<String>, RepositoryError>> + Send;

    fn create_webhook(
        &self,
        hook: NewWebhook<'_>,
    ) -> impl Future<Output = Result<i64, RepositoryError>> + Send;

    /// Every hook of one scope, or every hook at all (`None`), by id.
    fn list_webhooks(
        &self,
        scope: Option<&WebhookScope>,
    ) -> impl Future<Output = Result<Vec<Webhook>, RepositoryError>> + Send;

    fn get_webhook(
        &self,
        id: i64,
    ) -> impl Future<Output = Result<Option<Webhook>, RepositoryError>> + Send;

    /// Apply a patch. Answers whether the hook existed.
    fn update_webhook(
        &self,
        id: i64,
        patch: &WebhookPatch,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    fn rotate_webhook_secret(
        &self,
        id: i64,
        secret: &str,
        secret_hint: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Delete a hook and its deliveries. Answers whether it existed.
    fn delete_webhook(&self, id: i64)
    -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// The newest `limit` deliveries of one hook.
    fn list_webhook_deliveries(
        &self,
        hook_id: i64,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<WebhookDelivery>, RepositoryError>> + Send;

    fn get_webhook_delivery(
        &self,
        delivery_id: i64,
    ) -> impl Future<Output = Result<Option<WebhookDelivery>, RepositoryError>> + Send;

    /// Redeliver: back to `pending`, due at `now_iso`, attempt count kept,
    /// `redelivered_at` stamped. Only a settled row (`delivered`/`dead`) or
    /// one that is due — not one a worker currently holds under its lease —
    /// is reset; answers whether it was.
    fn reset_webhook_delivery(
        &self,
        delivery_id: i64,
        now_iso: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Claim up to `limit` deliveries due at `now_iso` whose hook is not
    /// paused, moving their `next_attempt_at` to `lease_until_iso` so no other
    /// worker pass — in this or another replica — claims them meanwhile
    /// (`FOR UPDATE SKIP LOCKED` on PostgreSQL, the single writer on SQLite).
    fn claim_due_webhook_deliveries(
        &self,
        now_iso: &str,
        lease_until_iso: &str,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<DueWebhookDelivery>, RepositoryError>> + Send;

    /// Record how a claimed delivery's attempt ended — only while the row
    /// still carries this worker's lease (`next_attempt_at ==
    /// lease_until_iso`); a worker whose lease expired and whose row another
    /// pass re-claimed answers `false` and changes nothing.
    fn record_webhook_attempt(
        &self,
        delivery_id: i64,
        now_iso: &str,
        outcome: &WebhookAttemptOutcome,
        lease_until_iso: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;

    /// Deliveries still to be made (`pending` or `failed`) — the backlog gauge.
    fn count_pending_webhook_deliveries(
        &self,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;

    /// Remove delivered and dead deliveries last updated before the cutoff,
    /// and outbox events older than it that no delivery references any more.
    /// Returns how many deliveries went.
    fn delete_old_webhook_data(
        &self,
        cutoff_iso: &str,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;
}

/// Seals and opens the secrets Sanshain stores but has to send on (san-1078):
/// the LDAP bind password, the OIDC client secret and the webhook secrets.
/// Implemented in infrastructure with the key from `SANSHAIN_SECRET_KEY`.
pub trait SecretCipher: Send + Sync {
    /// The sealed form of `plain`, a fresh nonce each time.
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String>;
    /// The plain text of what [`SecretCipher::seal`] gave, or an error when
    /// it was sealed with another key or is damaged.
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String>;
}
