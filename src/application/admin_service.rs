use crate::domain::models::*;
use crate::domain::ports::{DropConsumerDependencies, SpecRepository};
use chrono::Utc;
use tracing::instrument;

pub async fn delete_all_services(repo: &impl SpecRepository) -> Result<u64, AppError> {
    // Only the participants this delete removed may lose their periphery and
    // context: a system that pushed its catalog but never required anything
    // is no participant before or after, and must keep them.
    let before = super::catalog_service::participants(repo).await?;
    let deleted = repo.delete_all_services().await?;
    super::catalog_service::close_catalog_of_departed(repo, &before).await?;
    Ok(deleted)
}

pub async fn delete_all_clients(repo: &impl SpecRepository) -> Result<u64, AppError> {
    let before = super::catalog_service::participants(repo).await?;
    let deleted = repo.delete_all_clients().await?;
    super::catalog_service::close_catalog_of_departed(repo, &before).await?;
    Ok(deleted)
}

/// Delete every user who is not an effective administrator. Spared alongside
/// direct/group admins are the configured root usernames, who hold their power
/// through configuration rather than a stored role.
pub async fn delete_all_non_admin_users(
    repo: &impl SpecRepository,
    root_users: &crate::domain::permissions::RootUsers,
) -> Result<u64, AppError> {
    let spare: Vec<String> = root_users.usernames().map(str::to_string).collect();
    Ok(repo.delete_all_non_admin_users(&spare).await?)
}

pub async fn nuke_database(
    repo: &impl SpecRepository,
    keep_user_id: Option<i64>,
) -> Result<(), AppError> {
    repo.nuke_database(keep_user_id).await?;
    Ok(())
}

/// The sanshain-branches whose recorded graph still references this
/// participant (as Consumer or Producer). Surfaced before deleting it, for
/// the same reason [`list_version_dependents`] names branches before a
/// version delete — except the stakes are higher here: the participant's rows
/// cascade out of every branch graph, so those release cuts lose the edges
/// retroactively rather than showing them as dangling. Until that asymmetry
/// is removed, say it out loud.
///
/// Composed from the branch listing rather than a dedicated query: release
/// cuts are few and this runs only on the interactive delete path.
pub async fn list_participant_branch_references(
    repo: &impl SpecRepository,
    name: &str,
    role: ParticipantRole,
) -> Result<Vec<String>, AppError> {
    // A Producer can be present in a release cut through a tagged Provide
    // alone — a hotfix recorded as a member version before anything pins it —
    // so the pin scan is not the whole picture for that role.
    let member_branches = match role {
        ParticipantRole::Producer => match repo.find_service(name).await? {
            Some(sid) => repo
                .list_branch_memberships_for_service(sid)
                .await?
                .into_iter()
                .map(|m| m.branch)
                .collect(),
            None => Vec::new(),
        },
        ParticipantRole::Consumer => Vec::new(),
    };

    let mut referencing = Vec::new();
    for branch in repo.list_branches().await? {
        let pins = repo.list_branch_pins(branch.id, None).await?;
        let touched = pins.iter().any(|p| match role {
            ParticipantRole::Consumer => p.client == name,
            ParticipantRole::Producer => p.service == name,
        }) || member_branches.contains(&branch.name);
        if touched {
            referencing.push(branch.name);
        }
    }
    Ok(referencing)
}

/// Which side of an edge a delete removes. Names are unique per table, not
/// across them — one service commonly appears as both — so matching either
/// column would report release graphs that lose nothing.
#[derive(Clone, Copy)]
pub enum ParticipantRole {
    Consumer,
    Producer,
}

/// A participant's rows cascade out of every graph that references them, and
/// a sanshain-branch is a frozen record — losing edges from a recorded release
/// cut would rewrite history retroactively. So the delete is refused while any
/// branch still references the participant, naming them so the admin knows
/// what to retire first.
///
/// Trunk presence deliberately does *not* block: trunk is the living stream,
/// it already churns and ages out on its TTL, and with trunk CI in use almost
/// every participant appears there — blocking on it would make retiring a
/// decommissioned service impossible. The trunk timeline does lose that
/// participant's closed rows.
async fn refuse_if_a_release_graph_needs_it(
    repo: &impl SpecRepository,
    name: &str,
    role: ParticipantRole,
) -> Result<(), AppError> {
    let branches = list_participant_branch_references(repo, name, role).await?;
    if branches.is_empty() {
        return Ok(());
    }
    Err(AppError::Conflict(format!(
        "'{name}' is part of the recorded graph of sanshain-branch(es) {} — \
         deleting it would remove those edges from release cuts that already \
         happened. Delete the branch(es) first if the record is no longer needed.",
        branches.join(", ")
    )))
}

/// What retiring a protocol family did, for the response and the audit trail.
#[derive(serde::Serialize, Debug, Default)]
pub struct RetiredProtocol {
    /// The capability tag cleared, if the family had one (messaging/grpc).
    pub tag_cleared: Option<String>,
    /// Open trunk pins closed — they leave the current main graph but stay as
    /// history (#26B), so the timeline still shows the era it provided.
    pub trunk_pins_closed: u64,
    /// Channel-message contracts released (AsyncAPI) so another Producer may
    /// claim them.
    pub contracts_released: usize,
}

/// A Producer declares it no longer provides an API
/// family — the `retired` flag on its provide call. Retiring the capability,
/// not deleting the history:
/// the auto-tag is cleared, the family's open trunk pins are closed (it leaves
/// the current main graph), and its AsyncAPI channel-message contracts are
/// released so another Producer may claim them. Version lines are kept and
/// existing Consumer pins still resolve; the graph simply stops presenting a
/// service as an active provider of something it no longer offers.
///
/// Retiring is gated like releasing, and for the same reason: it is a
/// deliberate act on a Producer's public standing, not an incidental one. Two
/// roles reach it — a `releaser` (which is what a build pipeline holds, so CI
/// can retire a family the moment `sanshain.yaml` drops it) and a `maintainer`
/// of this particular Producer. Admins and root hold both implicitly. A plain
/// authenticated caller may still provide; it may not retire.
///
/// `dry_run` runs the gate and the Producer lookup and then stops. The returned
/// counts are zero because nothing was retired — a dry run reports that the
/// call *would* be permitted, not what it would have changed.
#[instrument(skip_all)]
pub async fn retire_protocol_family(
    repo: &impl SpecRepository,
    producer: &str,
    api_type: ApiType,
    caller: Option<&crate::domain::permissions::Actor>,
    dry_run: bool,
) -> Result<RetiredProtocol, AppError> {
    use crate::domain::permissions::Permission;

    let permitted = match caller {
        Some(actor) if actor.has_permission(Permission::ReleaseGa) => true,
        Some(actor) => super::authz::require_producer_permission(
            repo,
            actor,
            Permission::ManageProducers,
            producer,
        )
        .await
        .is_ok(),
        None => false,
    };
    if !permitted {
        return Err(AppError::ForbiddenWithReason(format!(
            "retiring an API family of '{producer}' requires the 'releaser' role or a \
             maintainer grant on that Producer — ask an administrator for either"
        )));
    }

    let service_id = repo
        .find_service(producer)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Producer '{producer}' not found")))?;

    let mut result = RetiredProtocol::default();

    if dry_run {
        return Ok(result);
    }

    // The auto-tag the matching provide added (OpenAPI has none).
    let tag = match api_type {
        ApiType::AsyncApi => Some("messaging"),
        ApiType::Proto => Some("grpc"),
        ApiType::OpenApi => None,
    };
    if let Some(tag) = tag {
        repo.remove_service_tag(service_id, tag).await?;
        result.tag_cleared = Some(tag.to_string());
    }

    result.trunk_pins_closed = repo
        .close_trunk_pins_for_service_api(service_id, api_type, &super::now_iso())
        .await?;

    // AsyncAPI contracts this Producer owns are released — no other family has
    // channel contracts, so this is a no-op for OpenAPI/Proto.
    if api_type == ApiType::AsyncApi {
        for contract in repo.list_channel_message_contracts().await? {
            if contract.owner_service_id == service_id {
                repo.delete_channel_message_contract(&contract.channel, &contract.message_name)
                    .await?;
                result.contracts_released = result.contracts_released.saturating_add(1);
            }
        }
    }

    Ok(result)
}

pub async fn delete_producer(repo: &impl SpecRepository, name: &str) -> Result<bool, AppError> {
    refuse_if_a_release_graph_needs_it(repo, name, ParticipantRole::Producer).await?;
    let deleted = repo.delete_producer(name).await?;
    if deleted {
        super::catalog_service::close_catalog_of_departed(repo, &[name.to_string()]).await?;
    }
    Ok(deleted)
}

pub async fn delete_consumer(repo: &impl SpecRepository, name: &str) -> Result<bool, AppError> {
    refuse_if_a_release_graph_needs_it(repo, name, ParticipantRole::Consumer).await?;
    let deleted = repo.delete_consumer(name).await?;
    if deleted {
        super::catalog_service::close_catalog_of_departed(repo, &[name.to_string()]).await?;
    }
    Ok(deleted)
}

/// Remove every dependency of a Consumer on one Producer, in the dev graph
/// and the main graph (san-1018): for a Producer the Consumer no longer
/// requires, which no later require replaces. Trunk pins are closed, so the
/// timeline keeps them. Answers how many dependencies were removed; `NotFound`
/// when the Consumer holds none on that Producer.
pub async fn remove_consumer_dependencies(
    repo: &impl SpecRepository,
    consumer: &str,
    producer: &str,
) -> Result<u64, AppError> {
    let now = super::now_iso();
    let removed = repo
        .drop_consumer_dependencies(DropConsumerDependencies {
            consumer,
            producer,
            api_type: None,
            keep_version_id: None,
            keep: &[],
            now_iso: &now,
        })
        .await?;
    if removed == 0 {
        return Err(AppError::NotFound(format!(
            "Consumer '{consumer}' has no dependency on '{producer}'"
        )));
    }
    Ok(removed)
}

pub async fn list_producers(repo: &impl SpecRepository) -> Result<Vec<String>, AppError> {
    Ok(repo.list_producers().await?)
}

/// Resolve a version-line entry by name. Shared by everything that addresses
/// a version on the admin surface.
pub async fn find_version_entry(
    repo: &impl SpecRepository,
    producer: &str,
    api_type: ApiType,
    version: SemVer,
) -> Result<SpecVersionMeta, AppError> {
    let service_id = repo
        .find_service(producer)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Producer '{}' not found", producer)))?;
    repo.find_spec_version(service_id, api_type, version)
        .await?
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "Producer '{}' has no {} version {}",
                producer,
                api_type.as_str(),
                version
            ))
        })
}

/// The Consumers pinned to a version plus the sanshain-branches referencing
/// it. ADR-0005: release graphs are part of the informed-delete picture — a
/// warning, never a block. Deleting anyway leaves them visibly dangling; a
/// later re-provide heals them.
async fn version_dependents(
    repo: &impl SpecRepository,
    entry: &SpecVersionMeta,
) -> Result<Vec<String>, AppError> {
    let mut dependents = repo.list_version_dependents(entry.id).await?;
    for branch in repo
        .list_branches_referencing(entry.service_id, entry.api_type, entry.version)
        .await?
    {
        dependents.push(format!("sanshain-branch '{branch}'"));
    }
    Ok(dependents)
}

/// The Consumers currently pinned to a version — surfaced *before* a
/// delete-version is confirmed, because deleting a depended-on version means
/// those builds hard-fail. Visible, not hidden.
pub async fn list_version_dependents(
    repo: &impl SpecRepository,
    producer: &str,
    api_type: ApiType,
    version: SemVer,
) -> Result<Vec<String>, AppError> {
    let entry = find_version_entry(repo, producer, api_type, version).await?;
    version_dependents(repo, &entry).await
}

/// The sole escape hatch from GA immutability (ADR-0003): delete the version
/// outright, freeing its number. Deliberately *delete*, not edit — content
/// immutability stays absolute. Returns the Consumers that were pinned to it.
pub async fn delete_version(
    repo: &impl SpecRepository,
    producer: &str,
    api_type: ApiType,
    version: SemVer,
) -> Result<Vec<String>, AppError> {
    let entry = find_version_entry(repo, producer, api_type, version).await?;
    let dependents = version_dependents(repo, &entry).await?;
    repo.delete_spec_version(entry.id).await?;
    Ok(dependents)
}

/// Every Producer's version-line entries, decorated with endpoint counts and
/// snapshot expiry — shared by the producers listing and the per-Producer
/// versions endpoint.
async fn producer_versions_map(
    repo: &impl SpecRepository,
) -> Result<std::collections::HashMap<String, Vec<ProducerVersionInfo>>, AppError> {
    let max_age_days = get_snapshot_max_age_days(repo).await?;

    let mut versions_by_service: std::collections::HashMap<String, Vec<ProducerVersionInfo>> =
        std::collections::HashMap::new();
    let origins = super::git_branch_service::list_read_version_origins(repo).await?;
    let annotations = repo.list_version_annotations().await?;
    for (service_name, meta, endpoint_count) in repo.list_all_spec_versions().await? {
        // Use-based expiry: a snapshot dies only when neither provided nor
        // required for the window, so the surfaced TTL counts from whichever
        // of the two happened last. GA never expires.
        let expires_at = if meta.stability == Stability::Snapshot && max_age_days > 0 {
            let last_use = meta
                .last_required_at
                .as_deref()
                .filter(|r| *r > meta.updated_at.as_str())
                .unwrap_or(meta.updated_at.as_str());
            chrono::DateTime::parse_from_rfc3339(last_use)
                .ok()
                .and_then(|t| t.checked_add_signed(super::days(max_age_days)))
                .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        } else {
            None
        };
        versions_by_service
            .entry(service_name)
            .or_default()
            .push(ProducerVersionInfo {
                api_type: meta.api_type,
                version: meta.version,
                stability: meta.stability,
                content_hash: meta.content_hash,
                provided_by: meta.provided_by,
                created_at: meta.created_at,
                updated_at: meta.updated_at,
                last_required_at: meta.last_required_at,
                endpoint_count,
                expires_at,
                trunk_provided_at: meta.trunk_provided_at,
                origin: origins.get(&meta.id).cloned().unwrap_or_default(),
                annotations: annotations.get(&meta.id).cloned().unwrap_or_default(),
                ancestor: None,
            });
    }

    // One timeline per line: API types grouped, newest version first.
    for versions in versions_by_service.values_mut() {
        versions.sort_by(|a, b| {
            a.api_type
                .as_str()
                .cmp(b.api_type.as_str())
                .then_with(|| b.version.cmp(&a.version))
        });
    }
    Ok(versions_by_service)
}

/// The version lines of one Producer, optionally narrowed to one API type.
pub async fn list_producer_versions(
    repo: &impl SpecRepository,
    producer: &str,
    api_type: Option<ApiType>,
) -> Result<Vec<ProducerVersionInfo>, AppError> {
    repo.find_service(producer)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Producer '{}' not found", producer)))?;
    let mut versions = producer_versions_map(repo)
        .await?
        .remove(producer)
        .unwrap_or_default();
    if let Some(api_type) = api_type {
        versions.retain(|v| v.api_type == api_type);
    }
    Ok(versions)
}

/// The version list of the Producer page (san-1073): [`list_producer_versions`]
/// with each version's ancestor in its line, by the patch lines setting, so
/// the page draws the lanes and picks the diff without repeating the rule.
pub async fn list_producer_version_lines(
    repo: &impl SpecRepository,
    producer: &str,
    api_type: Option<ApiType>,
) -> Result<Vec<ProducerVersionInfo>, AppError> {
    let mut versions = list_producer_versions(repo, producer, api_type).await?;
    let patch_lines = super::spec_service::patch_lines_enabled(repo).await?;
    let lines: Vec<(ApiType, SemVer)> = versions.iter().map(|v| (v.api_type, v.version)).collect();
    for v in &mut versions {
        let line = lines
            .iter()
            .filter(|(api_type, _)| *api_type == v.api_type)
            .map(|(_, version)| *version);
        v.ancestor = super::version_rules::ancestor_version(line, v.version, patch_lines);
    }
    Ok(versions)
}

#[instrument(skip_all)]
pub async fn list_producers_detailed(
    repo: &impl SpecRepository,
    user_id: Option<i64>,
) -> Result<Vec<ProducerSummary>, AppError> {
    let mut services = repo.list_producers_detailed().await?;
    let mut versions_by_service = producer_versions_map(repo).await?;

    for svc in &mut services {
        svc.versions = versions_by_service.remove(&svc.name).unwrap_or_default();
    }

    if let Some(uid) = user_id {
        let favorites = repo.get_user_favorites(uid, "service").await?;
        for svc in &mut services {
            if favorites.contains(&svc.name) {
                svc.is_favorite = true;
            }
        }
        services.sort_by_key(|b| std::cmp::Reverse(b.is_favorite));
    }
    Ok(services)
}

pub async fn update_producer_metadata(
    repo: &impl SpecRepository,
    service_name: &str,
    icon: Option<&str>,
    domain: Option<&str>,
) -> Result<(), AppError> {
    repo.update_producer_metadata(service_name, icon, domain)
        .await?;
    Ok(())
}

/// Whether a provide on the admin page creates its Producer, which then is
/// someone else's API and gets marked external (#65). A dry run creates
/// nothing.
#[tracing::instrument(skip(repo))]
pub async fn provide_creates_producer(
    repo: &impl SpecRepository,
    producername: &str,
    dry_run: bool,
) -> Result<bool, AppError> {
    Ok(!dry_run && repo.find_service(producername).await?.is_none())
}

/// Mark a Producer as external (not maintained by the company) or not.
#[tracing::instrument(skip(repo))]
pub async fn set_producer_external(
    repo: &impl SpecRepository,
    service_name: &str,
    external: bool,
) -> Result<(), AppError> {
    if !repo.set_producer_external(service_name, external).await? {
        return Err(AppError::NotFound(format!(
            "Producer '{service_name}' not found"
        )));
    }
    Ok(())
}

pub async fn list_consumers(
    repo: &impl SpecRepository,
    user_id: Option<i64>,
) -> Result<Vec<String>, AppError> {
    let mut clients = repo.list_consumers().await?;
    if let Some(uid) = user_id {
        let favorites = repo.get_user_favorites(uid, "client").await?;
        clients.sort_by(|a, b| {
            let a_fav = favorites.contains(a);
            let b_fav = favorites.contains(b);
            b_fav.cmp(&a_fav)
        });
    }
    Ok(clients)
}

/// An endpoint a Consumer requires, with the one line the Producer wrote
/// about it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ListedConsumerEndpoint {
    #[serde(flatten)]
    pub endpoint: ConsumerEndpointInfo,
    /// The operation's `summary` or the first sentence of its `description`;
    /// none when the pinned version no longer serves the endpoint.
    pub summary: Option<String>,
}

pub async fn list_consumer_endpoints(
    repo: &impl SpecRepository,
    client_name: &str,
) -> Result<Vec<ListedConsumerEndpoint>, AppError> {
    Ok(repo
        .list_consumer_endpoints(client_name)
        .await?
        .into_iter()
        .map(|endpoint| ListedConsumerEndpoint {
            summary: endpoint.yaml_content.as_deref().and_then(|snippet| {
                crate::descriptions::endpoint_summary(endpoint.api_type, snippet)
            }),
            endpoint,
        })
        .collect())
}

/// Upper bound for every *_max_age_days setting (~100 years): far beyond any
/// real retention need, and small enough that the chrono duration math on the
/// cleanup and report paths can never overflow (chrono panics on overflow).
pub const MAX_AGE_DAYS_LIMIT: u64 = 36_500;

fn validate_max_age_days(days: u64) -> Result<(), AppError> {
    if days > MAX_AGE_DAYS_LIMIT {
        return Err(AppError::BadRequest(format!(
            "days must be at most {MAX_AGE_DAYS_LIMIT}"
        )));
    }
    Ok(())
}

pub async fn get_snapshot_max_age_days(repo: &impl SpecRepository) -> Result<u64, AppError> {
    let val = repo
        .get_setting("snapshot_max_age_days")
        .await?
        .unwrap_or("30".to_string());
    // The clamp covers values stored before the setter validated.
    Ok(val.parse().unwrap_or(30).min(MAX_AGE_DAYS_LIMIT))
}

pub async fn set_snapshot_max_age_days(
    repo: &impl SpecRepository,
    days: u64,
) -> Result<(), AppError> {
    validate_max_age_days(days)?;
    repo.set_setting("snapshot_max_age_days", &days.to_string())
        .await?;
    Ok(())
}

/// The ticket URL template: where a ticket id of a version's origin links
/// to, with `{id}` for the id (`https://jira.acme.corp/browse/{id}`). `None`
/// shows ids as plain text.
pub async fn get_ticket_url_template(
    repo: &impl SpecRepository,
) -> Result<Option<String>, AppError> {
    Ok(repo
        .get_setting("ticket_url_template")
        .await?
        .filter(|t| !t.trim().is_empty()))
}

/// Set (or, with a blank value, clear) the ticket URL template. It must be
/// an absolute `http(s)` URL without whitespace that names `{id}` once at
/// least, at most 2048 characters: anything else is refused by name.
pub async fn set_ticket_url_template(
    repo: &impl SpecRepository,
    template: Option<&str>,
) -> Result<Option<String>, AppError> {
    let template = template.map(str::trim).filter(|t| !t.is_empty());
    if let Some(t) = template {
        if t.chars().count() > 2048 {
            return Err(AppError::BadRequest(
                "the ticket URL template is longer than 2048 characters".to_string(),
            ));
        }
        if !(t.starts_with("https://") || t.starts_with("http://"))
            || t.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(AppError::BadRequest(
                "the ticket URL template must be an absolute http(s) URL".to_string(),
            ));
        }
        if !t.contains("{id}") {
            return Err(AppError::BadRequest(
                "the ticket URL template must contain {id}, the place of the ticket id".to_string(),
            ));
        }
    }
    repo.set_setting("ticket_url_template", template.unwrap_or(""))
        .await?;
    Ok(template.map(str::to_string))
}

/// Use-based snapshot expiry: a snapshot neither provided nor required for
/// `snapshot_max_age_days` is abandoned work and dies. GA is never age-culled.
#[instrument(skip_all)]
pub async fn cleanup_expired_snapshots(repo: &impl SpecRepository) -> Result<u64, AppError> {
    let days = get_snapshot_max_age_days(repo).await?;
    if days == 0 {
        return Ok(0);
    }
    let cutoff = super::before(Utc::now(), super::days(days));
    Ok(repo.delete_expired_snapshots(&cutoff.to_rfc3339()).await?)
}

pub async fn get_dependency_max_age_days(repo: &impl SpecRepository) -> Result<u64, AppError> {
    let val = repo
        .get_setting("dependency_max_age_days")
        .await?
        .unwrap_or("30".to_string());
    Ok(val.parse().unwrap_or(30).min(MAX_AGE_DAYS_LIMIT))
}

pub async fn set_dependency_max_age_days(
    repo: &impl SpecRepository,
    days: u64,
) -> Result<(), AppError> {
    validate_max_age_days(days)?;
    repo.set_setting("dependency_max_age_days", &days.to_string())
        .await?;
    Ok(())
}

#[instrument(skip_all)]
pub async fn cleanup_stale_dependencies(repo: &impl SpecRepository) -> Result<u64, AppError> {
    let days = get_dependency_max_age_days(repo).await?;
    if days == 0 {
        return Ok(0);
    }
    let cutoff = super::before(Utc::now(), super::days(days));
    Ok(repo.delete_stale_dependencies(&cutoff.to_rfc3339()).await?)
}

/// Trunk TTL (ADR-0004): month-scale, independent of the much shorter dev
/// expiry. 0 disables the cleanup.
pub async fn get_trunk_max_age_days(repo: &impl SpecRepository) -> Result<u64, AppError> {
    let val = repo
        .get_setting("trunk_max_age_days")
        .await?
        .unwrap_or("90".to_string());
    Ok(val.parse().unwrap_or(90).min(MAX_AGE_DAYS_LIMIT))
}

pub async fn set_trunk_max_age_days(repo: &impl SpecRepository, days: u64) -> Result<(), AppError> {
    validate_max_age_days(days)?;
    repo.set_setting("trunk_max_age_days", &days.to_string())
        .await?;
    Ok(())
}

/// Expired sessions and API tokens are already refused by validation, so this
/// reclaims storage rather than changing who can log in. Without it the
/// credential tables grow forever — a record of every login the service ever
/// issued, kept indefinitely for no operational purpose.
#[instrument(skip_all)]
pub async fn cleanup_expired_credentials(repo: &impl SpecRepository) -> Result<u64, AppError> {
    Ok(repo.delete_expired_credentials(&super::now_iso()).await?)
}

/// Close trunk pins and clear trunk markers not refreshed within the TTL —
/// they leave the *current* view; the closed rows stay as history (ADR-0005).
#[instrument(skip_all)]
pub async fn cleanup_stale_trunk_data(repo: &impl SpecRepository) -> Result<u64, AppError> {
    let days = get_trunk_max_age_days(repo).await?;
    if days == 0 {
        return Ok(0);
    }
    let now = Utc::now();
    let cutoff =
        super::before(now, super::days(days)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let now = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    Ok(repo.close_expired_trunk_data(&cutoff, &now).await?)
}

pub async fn get_user_favorites(
    repo: &impl SpecRepository,
    user_id: i64,
) -> Result<UserFavoritesResponse, AppError> {
    let services = repo.get_user_favorites(user_id, "service").await?;
    let clients = repo.get_user_favorites(user_id, "client").await?;
    Ok(UserFavoritesResponse { services, clients })
}

pub async fn add_user_favorite(
    repo: &impl SpecRepository,
    user_id: i64,
    item_type: &str,
    item_name: &str,
) -> Result<(), AppError> {
    if item_type != "service" && item_type != "client" {
        return Err(AppError::BadRequest(
            "Invalid item type. Must be 'service' or 'client'".to_string(),
        ));
    }
    repo.add_user_favorite(user_id, item_type, item_name)
        .await?;
    Ok(())
}

pub async fn remove_user_favorite(
    repo: &impl SpecRepository,
    user_id: i64,
    item_type: &str,
    item_name: &str,
) -> Result<(), AppError> {
    if item_type != "service" && item_type != "client" {
        return Err(AppError::BadRequest(
            "Invalid item type. Must be 'service' or 'client'".to_string(),
        ));
    }
    repo.remove_user_favorite(user_id, item_type, item_name)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::mock_repo::MockRepo;

    #[tokio::test]
    async fn the_version_list_names_each_ancestor_by_the_patch_lines_setting() {
        let repo = MockRepo::new();
        let sid = repo.ensure_service("svc").await.unwrap();
        for (version, api_type) in [
            ("2.5.0", ApiType::OpenApi),
            ("2.5.1", ApiType::OpenApi),
            ("2.6.0", ApiType::OpenApi),
            ("1.0.0", ApiType::Proto),
        ] {
            repo.upsert_spec_version(crate::domain::ports::UpsertSpecVersion {
                outbox: Vec::new(),
                service_id: sid,
                api_type,
                version: version.parse().unwrap(),
                stability: Stability::Ga,
                content: "x",
                content_hash: "sha256:x",
                provided_by: "ci",
                expected_prior_hash: None,
                now_iso: "2026-01-01T00:00:00Z",
                endpoints: vec![],
            })
            .await
            .unwrap();
        }
        let ancestors = |list: Vec<ProducerVersionInfo>| {
            list.into_iter()
                .map(|v| (v.version.to_string(), v.ancestor.map(|a| a.to_string())))
                .collect::<Vec<_>>()
        };
        let straight = ancestors(
            list_producer_version_lines(&repo, "svc", Some(ApiType::OpenApi))
                .await
                .unwrap(),
        );
        assert!(straight.contains(&("2.6.0".into(), Some("2.5.1".into()))));
        super::super::spec_service::set_patch_lines(&repo, true)
            .await
            .unwrap();
        let forked = ancestors(
            list_producer_version_lines(&repo, "svc", None)
                .await
                .unwrap(),
        );
        assert!(forked.contains(&("2.6.0".into(), Some("2.5.0".into()))));
        assert!(forked.contains(&("2.5.1".into(), Some("2.5.0".into()))));
        assert!(forked.contains(&("2.5.0".into(), None)));
        // Each API type is a line of its own.
        assert!(forked.contains(&("1.0.0".into(), None)));
        // The plain listing (public API, MCP) carries no ancestors.
        assert!(
            list_producer_versions(&repo, "svc", None)
                .await
                .unwrap()
                .iter()
                .all(|v| v.ancestor.is_none())
        );
    }

    #[tokio::test]
    async fn test_list_services() {
        let repo = MockRepo::new();
        repo.ensure_service("svc-a").await.unwrap();
        repo.ensure_service("svc-b").await.unwrap();
        let svcs = list_producers(&repo).await.unwrap();
        assert_eq!(svcs.len(), 2);
    }

    #[tokio::test]
    async fn only_a_real_provide_of_an_unknown_name_creates_a_producer() {
        let repo = MockRepo::new();
        repo.ensure_service("known").await.unwrap();
        assert!(provide_creates_producer(&repo, "new", false).await.unwrap());
        assert!(!provide_creates_producer(&repo, "new", true).await.unwrap());
        assert!(
            !provide_creates_producer(&repo, "known", false)
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn marking_external_sets_and_clears_the_flag_and_refuses_unknown_producers() {
        let repo = MockRepo::new();
        repo.ensure_service("stripe").await.unwrap();
        set_producer_external(&repo, "stripe", true).await.unwrap();
        let external = |svcs: Vec<ProducerSummary>| {
            svcs.into_iter()
                .find(|s| s.name == "stripe")
                .map(|s| s.external)
        };
        assert_eq!(
            external(list_producers_detailed(&repo, None).await.unwrap()),
            Some(true)
        );
        set_producer_external(&repo, "stripe", false).await.unwrap();
        assert_eq!(
            external(list_producers_detailed(&repo, None).await.unwrap()),
            Some(false)
        );
        assert!(matches!(
            set_producer_external(&repo, "nobody", true).await,
            Err(AppError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn test_delete_service() {
        let repo = MockRepo::new();
        repo.ensure_service("svc").await.unwrap();
        assert!(delete_producer(&repo, "svc").await.unwrap());
        assert!(!delete_producer(&repo, "svc").await.unwrap());
    }

    #[tokio::test]
    async fn max_age_settings_reject_and_clamp_absurd_values() {
        let repo = MockRepo::new();
        for result in [
            set_snapshot_max_age_days(&repo, MAX_AGE_DAYS_LIMIT + 1).await,
            set_dependency_max_age_days(&repo, MAX_AGE_DAYS_LIMIT + 1).await,
            set_trunk_max_age_days(&repo, MAX_AGE_DAYS_LIMIT + 1).await,
        ] {
            assert!(matches!(result, Err(AppError::BadRequest(_))));
        }
        set_trunk_max_age_days(&repo, MAX_AGE_DAYS_LIMIT)
            .await
            .unwrap();
        assert_eq!(
            get_trunk_max_age_days(&repo).await.unwrap(),
            MAX_AGE_DAYS_LIMIT
        );

        // A value stored before the setter validated is clamped on read, so
        // the chrono duration math on the report/cleanup paths cannot panic.
        repo.set_setting("snapshot_max_age_days", "999999999999999")
            .await
            .unwrap();
        assert_eq!(
            get_snapshot_max_age_days(&repo).await.unwrap(),
            MAX_AGE_DAYS_LIMIT
        );
    }

    #[tokio::test]
    async fn test_cleanup_expired_snapshots_disabled() {
        let repo = MockRepo::new();
        set_snapshot_max_age_days(&repo, 0).await.unwrap();
        let count = cleanup_expired_snapshots(&repo).await.unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn test_cleanup_stale_dependencies_disabled() {
        let repo = MockRepo::new();
        let count = cleanup_stale_dependencies(&repo).await.unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn test_delete_version_unknown_is_not_found() {
        let repo = MockRepo::new();
        repo.ensure_service("svc").await.unwrap();
        let err = delete_version(&repo, "svc", ApiType::OpenApi, "1.0.0".parse().unwrap())
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::NotFound(_)));
    }

    #[tokio::test]
    async fn test_favorites_sorting() {
        let repo = MockRepo::new();
        repo.ensure_service("svc-a").await.unwrap();
        repo.ensure_service("svc-b").await.unwrap();
        repo.ensure_service("svc-c").await.unwrap();

        repo.ensure_client("client-a").await.unwrap();
        repo.ensure_client("client-b").await.unwrap();
        repo.ensure_client("client-c").await.unwrap();

        let svcs = list_producers_detailed(&repo, None).await.unwrap();
        assert_eq!(svcs[0].name, "svc-a");
        assert_eq!(svcs[1].name, "svc-b");
        assert_eq!(svcs[2].name, "svc-c");

        let clients = list_consumers(&repo, None).await.unwrap();
        assert_eq!(clients[0], "client-a");

        add_user_favorite(&repo, 42, "service", "svc-b")
            .await
            .unwrap();
        add_user_favorite(&repo, 42, "client", "client-c")
            .await
            .unwrap();

        let svcs_fav = list_producers_detailed(&repo, Some(42)).await.unwrap();
        assert_eq!(svcs_fav[0].name, "svc-b");
        assert!(svcs_fav[0].is_favorite);

        let clients_fav = list_consumers(&repo, Some(42)).await.unwrap();
        assert_eq!(clients_fav[0], "client-c");

        remove_user_favorite(&repo, 42, "service", "svc-b")
            .await
            .unwrap();
        let svcs_removed = list_producers_detailed(&repo, Some(42)).await.unwrap();
        assert_eq!(svcs_removed[0].name, "svc-a");
    }
}
