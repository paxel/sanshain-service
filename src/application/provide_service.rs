//! The Provide use-case of the version-line model (ADR-0003): the version and
//! stability rules, promotion, AsyncAPI channel-message contracts, and
//! subscribe harvesting. Split out of spec_service.rs;
//! the read/query use-cases stay there. Refactor only — no behaviour change.

use super::now_iso;
use super::require_service::count_branch_update;
use super::spec_service::{
    content_hash, extract_spec_version, normalize_spec_text, parse_spec_endpoints, resolve_stream,
};
use super::version_rules::{
    check_compatibility, classify_change, diff_endpoints, ga_baseline_for, highest_ga_in_major,
    propose_maintenance_version, propose_version,
};
use super::webhook_service as webhooks;
use crate::asyncapi;
use crate::domain::models::*;
use crate::domain::permissions::{Actor, Permission};
use crate::domain::ports::{NewAuditLog, SpecRepository, UpsertSpecVersion};
use std::collections::HashSet;
use tracing::instrument;

pub struct ProvideSpecParams<'a> {
    pub producername: &'a str,
    pub api_type: ApiType,
    pub content: &'a str,
    /// Declared by the caller: `snapshot` (overwritable) or `ga` (immutable).
    pub stability: Stability,
    pub dry_run: bool,
    /// ADR-0004: this build belongs to the trunk stream — a real provide
    /// (including the idempotent no-op) refreshes the entry's
    /// `trunk_provided_at` marker. No effect on version rules or stability.
    pub trunk: bool,
    /// ADR-0005: this build belongs to the named sanshain-branch — a real
    /// provide marks the producer's member version within it. Mutually
    /// exclusive with `trunk`.
    pub tag: Option<&'a str>,
    /// The resolved caller: the GA gate checks it for
    /// [`Permission::ReleaseGa`], and its username is the single identity used
    /// for audit attribution and the version's `provided_by` credit. `None`
    /// (no authenticated Actor) can never release.
    pub caller: Option<Actor>,
    /// Compare-and-set for promote-by-copy (#28): when `true`, the write only
    /// lands if the stored entry still carries the hash of the exact bytes
    /// being submitted, so a snapshot overwritten between read and release
    /// answers 409 instead of silently going GA with stale bytes.
    /// The expected hash is derived in [`provide_spec`] from `content` itself —
    /// never passed in — so guard and payload cannot drift apart: if a
    /// replica's content cache is stale, the derived hash is stale with it,
    /// the stored row doesn't match, and the release refuses instead of
    /// freezing old bytes.
    pub require_prior_content_match: bool,
}

/// [`provide_spec`] with the origin the build declared: build URL, change
/// URL, tickets and note. A real write replaces the stored origin, an empty
/// one included (the latest Provide wins); the idempotent no-op only fills
/// one in, so CI rebuilding what a developer provided from a laptop adds
/// the references without ever erasing them.
#[instrument(skip_all, fields(producer = %params.producername, api_type = %params.api_type.as_str()))]
pub async fn provide_spec_with_origin(
    repo: &impl SpecRepository,
    params: ProvideSpecParams<'_>,
    origin: &VersionOrigin,
    version_annotations: &[Annotation],
) -> Result<ProvideResponse, AppError> {
    let origin = origin
        .normalized()
        .map_err(|reason| AppError::BadRequest(format!("origin: {reason}")))?;
    provide_spec_inner(repo, params, &origin, version_annotations, Run::Provide).await
}

/// Promote a stored snapshot to GA without re-uploading (#28).
///
/// Definitionally "provide the stored content with `stability: ga`": the call
/// funnels into [`provide_spec`], so the GA gate, promotion semantics,
/// attribution, audit entries and rejection telemetry are all the same as for
/// any release. An already-GA version is the idempotent no-op; an unknown
/// producer or version is a 404.
pub async fn promote_version(
    repo: &impl SpecRepository,
    producername: &str,
    api_type: ApiType,
    version: SemVer,
    caller: Option<Actor>,
) -> Result<ProvideResponse, AppError> {
    let entry = crate::application::admin_service::find_version_entry(
        repo,
        producername,
        api_type,
        version,
    )
    .await?;
    let content = repo
        .get_spec_content(entry.id)
        .await?
        .ok_or_else(|| AppError::NotFound("Version not found".to_string()))?;
    provide_spec(
        repo,
        ProvideSpecParams {
            producername,
            api_type,
            content: &content,
            stability: Stability::Ga,
            dry_run: false,
            // A promotion is a stability flip, not a stream declaration.
            trunk: false,
            tag: None,
            caller,
            require_prior_content_match: true,
        },
    )
    .await
}

/// A version-rule rejection is self-service, but it is also a signal worth
/// counting: the audit gets a `VERSION_REJECTED` entry and the Prometheus
/// exposition a `sanshain_version_rejected_total` counter. Dry runs are
/// previews and record neither. Best-effort — a failed audit write must not
/// turn a clean 409 into a 500.
/// What a version-rule rejection is about — the audit row, the counter and
/// the `provide.rejected` event all read from it.
struct VersionRejection<'a> {
    username: Option<&'a str>,
    producername: &'a str,
    api_type: ApiType,
    version: SemVer,
    reason: &'static str,
    message: &'a str,
    proposed: Option<SemVer>,
}

async fn record_version_rejection(
    repo: &impl SpecRepository,
    dry_run: bool,
    rejection: VersionRejection<'_>,
) {
    if dry_run {
        return;
    }
    let VersionRejection {
        username,
        producername,
        api_type,
        version,
        reason,
        message,
        proposed,
    } = rejection;
    // The producer name becomes a Prometheus label and an audit row, so only
    // Producers that exist are recorded — otherwise any authenticated caller
    // could mint unbounded label cardinality out of made-up names. The check
    // lives here, not at call sites, so no future caller can forget it; and it
    // is best-effort like the rest of this function — a DB hiccup while
    // deciding whether to record must not turn a clean refusal into a 500.
    match repo.find_service(producername).await {
        Ok(Some(_)) => {}
        Ok(None) => return,
        Err(e) => {
            tracing::warn!(
                service = producername,
                "Could not check producer existence for rejection telemetry: {}",
                e
            );
            return;
        }
    }
    metrics::counter!(
        "sanshain_version_rejected_total",
        "reason" => reason,
        "producer" => producername.to_string()
    )
    .increment(1);
    let actor = username.unwrap_or(crate::domain::models::DEV_MODE_ACTOR);
    if let Err(e) = repo
        .insert_audit_log(
            actor,
            NewAuditLog {
                action: "VERSION_REJECTED",
                details: message,
                service: Some(producername),
                version: Some(&version.to_string()),
                action_type: Some("REJECT"),
                ..Default::default()
            },
        )
        .await
    {
        tracing::warn!(
            service = producername,
            "Could not record the version rejection in the audit log: {}",
            e
        );
    }
    // `provide.rejected` (#47): a rejection writes nothing else, so the event
    // has no transaction to join and goes to the outbox on its own —
    // best-effort like the audit entry.
    let data = webhooks::provide_rejected_data(&webhooks::ProvideRejected {
        producer: producername,
        api_type,
        version,
        rule: reason,
        message,
        proposed_version: proposed,
        actor: username,
    });
    let emitted = match webhooks::plan_event(
        repo,
        WebhookEventType::ProvideRejected,
        webhooks::EventAudience::producer(producername),
        data,
    )
    .await
    {
        Ok(Some(event)) => repo
            .insert_webhook_events(&[event])
            .await
            .map_err(Into::into),
        Ok(None) => Ok(()),
        Err(e) => Err(e),
    };
    if let Err(e) = emitted {
        tracing::warn!(
            service = producername,
            "Could not write the provide.rejected webhook event: {}",
            e
        );
    }
}

/// What a provide of content the version already holds does to its origin.
/// With nothing stored, the new origin is taken. A trunk build's origin over
/// a branch build's takes over only the build link, which the branch build's
/// Jenkins job deletes after the merge, and fills empty fields; the change
/// link, tickets and note from the branch build stay. The git branch
/// (san-1029) is the one the version was born on: a re-provide only fills an
/// empty one. Anything else leaves the stored origin alone. `None` means:
/// write nothing.
fn origin_for_identical_provide(
    stored: Option<VersionOrigin>,
    incoming: &VersionOrigin,
    trunk: bool,
) -> Option<VersionOrigin> {
    let trunk_link = trunk && incoming.build_url.is_some();
    match stored {
        None => Some(VersionOrigin {
            trunk_build: trunk_link,
            ..incoming.clone()
        }),
        Some(stored) if trunk_link && !stored.trunk_build => Some(VersionOrigin {
            build_url: incoming.build_url.clone(),
            change_url: stored.change_url.or_else(|| incoming.change_url.clone()),
            tickets: if stored.tickets.is_empty() {
                incoming.tickets.clone()
            } else {
                stored.tickets
            },
            note: stored.note.or_else(|| incoming.note.clone()),
            trunk_build: true,
            git_branch: stored.git_branch.or_else(|| incoming.git_branch.clone()),
            git_target_branch: stored
                .git_target_branch
                .or_else(|| incoming.git_target_branch.clone()),
            branch_reading: None,
        }),
        Some(stored) if stored.git_branch.is_none() && incoming.git_branch.is_some() => {
            Some(VersionOrigin {
                git_branch: incoming.git_branch.clone(),
                git_target_branch: stored
                    .git_target_branch
                    .clone()
                    .or_else(|| incoming.git_target_branch.clone()),
                ..stored
            })
        }
        Some(_) => None,
    }
}

/// Whether this provide is on a maintenance branch (san-1030): its git
/// branch's kind or the maintenance pattern says so, or it carries a stream
/// tag. Refusals on one propose patches.
async fn on_maintenance_branch(
    repo: &impl SpecRepository,
    origin: &VersionOrigin,
    tag: Option<&str>,
) -> Result<bool, AppError> {
    Ok(super::git_branch_service::compiled_branch_rules(repo)
        .await?
        .is_maintenance(origin, tag.is_some()))
}

/// A Provide without an origin: what every caller but the HTTP handlers uses.
#[instrument(skip_all)]
pub async fn provide_spec(
    repo: &impl SpecRepository,
    params: ProvideSpecParams<'_>,
) -> Result<ProvideResponse, AppError> {
    provide_spec_inner(repo, params, &VersionOrigin::default(), &[], Run::Provide).await
}

/// What the version rules say about a document a review submits.
#[derive(Debug)]
pub enum ProvideVerdict {
    /// The provide would pass: the dry run's answer.
    Accepted(ProvideResponse),
    /// A version rule or an AsyncAPI message contract refuses it, under the
    /// rule the audit and `provide.rejected` name.
    Rejected {
        rule: &'static str,
        message: String,
        proposed: Option<SemVer>,
    },
}

/// Review a document against its stored version line (#89): the provide's
/// every rule as `reviewer` would meet it, as a dry run, so nothing is
/// stored, audited or sent. The GA gate is not asked: a review answers what
/// the line says, not whether this caller may release. An invalid document
/// or a failing read is the error; a refusal is the verdict.
pub async fn review_provide(
    repo: &impl SpecRepository,
    producername: &str,
    api_type: ApiType,
    content: &str,
    stability: Stability,
    reviewer: Option<&str>,
) -> Result<ProvideVerdict, AppError> {
    let params = ProvideSpecParams {
        producername,
        api_type,
        content,
        stability,
        dry_run: true,
        trunk: false,
        tag: None,
        caller: None,
        require_prior_content_match: false,
    };
    let run = Run::Review { reviewer };
    match provide_spec_inner(repo, params, &VersionOrigin::default(), &[], run).await {
        Ok(response) => Ok(ProvideVerdict::Accepted(response)),
        Err(AppError::VersionConflict {
            message,
            proposed,
            rule,
        }) => Ok(ProvideVerdict::Rejected {
            rule,
            message,
            proposed: Some(proposed),
        }),
        // A dry run writes nothing, so a conflict can only come from the
        // message contracts or the subscription harvest, as in
        // `record_contract_rejection`.
        Err(AppError::Conflict(message) | AppError::BreakingChange(message)) => {
            Ok(ProvideVerdict::Rejected {
                rule: "message_contract_conflict",
                message,
                proposed: None,
            })
        }
        Err(AppError::RuleConflict { message, rule }) => Ok(ProvideVerdict::Rejected {
            rule,
            message,
            proposed: None,
        }),
        Err(e) => Err(e),
    }
}

/// Who a run of the provide rules answers to.
#[derive(Clone, Copy)]
enum Run<'a> {
    /// A provide: the GA gate checks the caller's permissions.
    Provide,
    /// A review: a dry run as `reviewer` meets the line, past the GA gate.
    Review { reviewer: Option<&'a str> },
}

async fn provide_spec_inner(
    repo: &impl SpecRepository,
    params: ProvideSpecParams<'_>,
    origin: &VersionOrigin,
    version_annotations: &[Annotation],
    run: Run<'_>,
) -> Result<ProvideResponse, AppError> {
    let ProvideSpecParams {
        producername,
        api_type,
        content,
        stability,
        dry_run,
        trunk,
        tag,
        caller,
        require_prior_content_match,
    } = params;
    // One identity: authorization and audit attribution both come from the
    // Actor, so they cannot drift apart. A review has no Actor, only the
    // user the snapshot ownership is checked for, and never writes.
    let (username, dry_run): (Option<&str>, bool) = match run {
        Run::Provide => (caller.as_ref().map(|a| a.username.as_str()), dry_run),
        Run::Review { reviewer } => (reviewer, true),
    };
    // The stream actually recorded — dev only when the declared one cannot
    // be honoured (the warning travels back to the caller instead).
    let stream = resolve_stream(repo, trunk, tag).await?;
    let trunk = stream.trunk;
    let tag_branch = stream.branch.clone();

    // Everything below — hashing, the no-op and GA immutability checks,
    // splitting, contracts and the stored bytes — sees the normalized text
    // only (ADR-0008).
    let content = normalize_spec_text(content);
    let content: &str = &content;

    // Version extraction, hashing and splitting all scan the whole document —
    // CPU work that must not run on the async worker thread.
    let (version, hash, endpoints) = {
        let content = content.to_string();
        let producername = producername.to_string();
        super::run_cpu_bound(move || {
            let version = extract_spec_version(api_type, &content)?;
            let hash = content_hash(&content);
            let endpoints = parse_spec_endpoints(api_type, &content, &producername)?;
            Ok((version, hash, endpoints))
        })
        .await?
    };
    // The one derivation point of the CAS hash (see the field's doc): the
    // guard compares the stored row against the very bytes being written.
    let expected_prior_hash = require_prior_content_match.then_some(hash.as_str());

    // The GA gate (#27): releasing is a permission, snapshots are open to any
    // authenticated caller. Checked after parsing, so the refusal names a real
    // version and malformed documents keep their 400 — and before any write,
    // so an unauthorized attempt cannot even create the service. All GA
    // shapes are gated, including promotions and the idempotent no-op: a 202
    // must never tell a misconfigured CI that its credentials can release.
    if matches!(run, Run::Provide)
        && stability == Stability::Ga
        && !caller
            .as_ref()
            .is_some_and(|a| a.has_permission(Permission::ReleaseGa))
    {
        let message = format!(
            "publishing GA for '{}' requires the 'releaser' role — publish as a snapshot, or ask an administrator to grant the role",
            producername
        );
        record_version_rejection(
            repo,
            dry_run,
            VersionRejection {
                username,
                producername,
                api_type,
                version,
                reason: "ga_requires_releaser",
                message: &message,
                proposed: None,
            },
        )
        .await;
        return Err(AppError::ForbiddenWithReason(message));
    }

    // san-1075: a retired system's identical re-provide answers as before
    // but writes nothing (it would re-mark trunk), and anything else is
    // refused below, after the no-op path.
    let requested_dry_run = dry_run;
    let retired = super::system_retirement_service::is_system_retired(repo, producername).await?;
    let dry_run = dry_run || retired;

    tracing::debug!(
        "Providing {:?} {} for service '{}' as {} (dry_run: {})",
        api_type,
        version,
        producername,
        stability.as_str(),
        dry_run
    );

    let sid = if dry_run {
        repo.find_service(producername).await?.unwrap_or(0)
    } else {
        let sid = repo.ensure_service(producername).await?;
        let auto_tag = match api_type {
            ApiType::AsyncApi => Some("messaging".to_string()),
            ApiType::Proto => Some("grpc".to_string()),
            ApiType::OpenApi => None,
        };
        if let Some(tag) = auto_tag {
            repo.add_service_tags(sid, &[tag]).await?;
        }
        sid
    };

    let line: Vec<SpecVersionMeta> = if sid != 0 {
        repo.list_spec_versions(sid)
            .await?
            .into_iter()
            .filter(|v| v.api_type == api_type)
            .collect()
    } else {
        Vec::new()
    };
    let existing = line.iter().find(|v| v.version == version).cloned();

    // #6/ADR-0006: harvest this AsyncAPI provide's declared subscriptions as
    // version-less consumer edges. Never on provides recorded in a
    // sanshain-branch — branch graphs are cut artifacts (ADR-0005), not where
    // development subscriptions accrue.
    // Computed here (before the no-op fast path) so a byte-identical re-provide
    // still re-flags trunk-ness and reports the harvest. Read-only; on a GA
    // provide the drift check rejects (409) before any write happens.
    let harvest_asyncapi = api_type == ApiType::AsyncApi && tag_branch.is_none();
    let (harvest_inputs, harvest_results) = if harvest_asyncapi {
        match plan_subscription_harvest(repo, content, stability).await {
            Ok(planned) => planned,
            // san-1085: a retired system writes nothing, so its harvest cannot
            // matter; the answer is the no-op or `system_retired` below.
            Err(_) if retired => (Vec::new(), Vec::new()),
            Err(e) => {
                record_contract_rejection(
                    repo,
                    dry_run,
                    username,
                    producername,
                    api_type,
                    version,
                    &e,
                )
                .await;
                return Err(e);
            }
        }
    } else {
        (Vec::new(), Vec::new())
    };

    // Identical content is an idempotent no-op regardless of Actor: CI
    // re-runs of the same commit must never fight. The one exception is a GA
    // Provide for a same-content *snapshot* — that is a promotion, the normal
    // release flow (the released content usually IS the last snapshot), and it
    // must fall through to flip the stability in place.
    if let Some(ref entry) = existing
        && entry.content_hash == hash
        && !(entry.stability == Stability::Snapshot && stability == Stability::Ga)
    {
        // The no-op still counts as "provided": a snapshot a CI re-provides
        // every night is in active use and must not age out of the use-based
        // expiry just because its content never changed. A retired system's
        // no-op counts too (san-1075): otherwise its snapshot ages out and the
        // same build is refused as a change a month later.
        if entry.stability == Stability::Snapshot && !requested_dry_run {
            repo.touch_spec_version_provided(entry.id, &now_iso())
                .await?;
        }
        // A no-op trunk re-provide still says "this is trunk's version" — the
        // nightly trunk CI whose content didn't change is what keeps the
        // marker fresh for the trunk TTL.
        if trunk && !dry_run {
            repo.touch_spec_version_trunk(entry.id, &now_iso()).await?;
        }
        // Likewise a no-op tagged re-provide still marks the member version.
        if let Some(branch) = &tag_branch
            && !dry_run
        {
            repo.record_branch_member_version(branch.id, sid, api_type, version, &now_iso())
                .await?;
            count_branch_update(&branch.name);
        }
        // Content is unchanged, but the `trunk` flag may not be — a nightly
        // trunk CI re-providing yesterday's snapshot bytes must still move its
        // harvested edges into the main graph. Reconcile so the trunk-ness
        // follows this provide, and report the harvest either way.
        if harvest_asyncapi && !dry_run {
            reconcile_harvest(repo, producername, trunk, &harvest_inputs).await?;
        }
        // The bytes are known; the origin may be news (CI rebuilding what a
        // laptop provided, the trunk build after a merge). See
        // `origin_for_identical_provide`.
        if !dry_run && !origin.is_empty() {
            let stored = repo.get_version_origin(entry.id).await?;
            if let Some(merged) = origin_for_identical_provide(stored, origin, trunk) {
                repo.set_version_origin(entry.id, &merged, &now_iso())
                    .await?;
            }
        }
        // Annotations (#91) behave like the origin: the bytes are known, so
        // the build may only fill in names the version does not carry yet.
        if !dry_run {
            repo.upsert_version_annotations(entry.id, version_annotations, true, &now_iso())
                .await?;
        }
        return Ok(ProvideResponse {
            version,
            stability: entry.stability,
            content_hash: hash,
            changes: ProvideChanges::default(),
            promoted: false,
            harvested_subscriptions: harvest_results,
            stream,
        });
    }

    if retired {
        let message = super::system_retirement_service::system_retired_message(producername);
        record_version_rejection(
            repo,
            requested_dry_run,
            VersionRejection {
                username,
                producername,
                api_type,
                version,
                reason: super::system_retirement_service::SYSTEM_RETIRED,
                message: &message,
                proposed: None,
            },
        )
        .await;
        return Err(super::system_retirement_service::system_retired_error(
            producername,
        ));
    }

    match (&existing, stability) {
        // GA permanently claims its number: different content under the same
        // number is the forgot-to-bump mistake, caught at the door.
        (Some(entry), _) if entry.stability == Stability::Ga => {
            let old_content = repo.get_spec_content(entry.id).await?.unwrap_or_default();
            let changes =
                diff_endpoints(&repo.get_endpoints_for_version(entry.id).await?, &endpoints);
            // The level is read against the highest GA of the major, the one
            // the proposal lands above; that is the entry itself unless a
            // newer GA of the major exists.
            // On a maintenance branch (san-1030) the proposal stays in the
            // refused MAJOR.MINOR, so the level is read against the entry
            // itself, not against a newer minor the side line never had.
            let maintenance = on_maintenance_branch(repo, origin, tag).await?;
            let impact = match highest_ga_in_major(&line, version)
                .filter(|g| g.id != entry.id && !maintenance)
            {
                Some(newest) => {
                    let newest_content =
                        repo.get_spec_content(newest.id).await?.unwrap_or_default();
                    let inserts = diff_endpoints(
                        &repo.get_endpoints_for_version(newest.id).await?,
                        &endpoints,
                    )
                    .inserts;
                    classify_change(api_type, &newest_content, content, inserts)
                }
                None => classify_change(api_type, &old_content, content, changes.inserts),
            };
            let proposed = if maintenance {
                propose_maintenance_version(&line, version, impact)
            } else {
                propose_version(&line, version, impact)
            };
            // Bytes differ but no endpoint the splitter sees changed: the
            // difference is almost certainly whitespace or comments (line
            // endings and a BOM were normalized away above) — name that, or
            // the refusal reads as gaslighting to a caller who changed nothing.
            let cosmetic_hint = if changes.inserts == 0
                && changes.updates == 0
                && changes.deletes == 0
            {
                " (no endpoint content changed — the difference may be whitespace or comments; documents are compared byte-for-byte after line endings and a leading BOM are normalized)"
            } else {
                ""
            };
            let message = if stability == Stability::Ga {
                format!(
                    "version {} of {} '{}' is GA and immutable, but the submitted content differs — did you forget to increment info's version? Publish as {} instead{}",
                    version,
                    api_type.as_str(),
                    producername,
                    proposed,
                    cosmetic_hint
                )
            } else {
                format!(
                    "version {} of {} '{}' is GA — a released number can never carry a snapshot again; bump your version to {}{}",
                    version,
                    api_type.as_str(),
                    producername,
                    proposed,
                    cosmetic_hint
                )
            };
            let reason = if stability == Stability::Ga {
                "immutable_ga"
            } else {
                "snapshot_on_ga"
            };
            record_version_rejection(
                repo,
                dry_run,
                VersionRejection {
                    username,
                    producername,
                    api_type,
                    version,
                    reason,
                    message: &message,
                    proposed: Some(proposed),
                },
            )
            .await;
            return Err(AppError::VersionConflict {
                message,
                proposed,
                rule: reason,
            });
        }
        // A snapshot belongs to whoever last provided it: different bytes
        // under its number are accepted from that user alone. Two developers
        // who both picked 1.3.0 would otherwise take turns breaking each
        // other's Consumer builds; the second one is sent to the next free
        // minor. Byte-identical content never reaches here (the no-op above),
        // so CI rebuilding what its developer provided passes; a GA Provide is
        // the Releaser's deliberate act and stays exempt by role. No caller
        // identity (dev mode) means no owners either.
        (Some(entry), Stability::Snapshot)
            if !entry.provided_by.is_empty()
                && username.is_some_and(|actor| actor != entry.provided_by) =>
        {
            let proposed = if on_maintenance_branch(repo, origin, tag).await? {
                propose_maintenance_version(&line, version, Impact::Minor)
            } else {
                propose_version(&line, version, Impact::Minor)
            };
            let message = format!(
                "version {} of {} '{}' is a snapshot provided by '{}' — only they may change it; publish your work as {} instead, or ask an administrator to delete the snapshot",
                version,
                api_type.as_str(),
                producername,
                entry.provided_by,
                proposed
            );
            record_version_rejection(
                repo,
                dry_run,
                VersionRejection {
                    username,
                    producername,
                    api_type,
                    version,
                    reason: "snapshot_owned",
                    message: &message,
                    proposed: Some(proposed),
                },
            )
            .await;
            return Err(AppError::VersionConflict {
                message,
                proposed,
                rule: "snapshot_owned",
            });
        }
        _ => {}
    }

    // Semver honesty: breaking without a major bump is a lie that detonates
    // when a Consumer "safely" repins within the major. A snapshot is held to
    // the same rule against the GA below it (san-1060), so the wrong number
    // is found while it can still be changed for free, not at promotion.
    let patch_lines = super::spec_service::patch_lines_enabled(repo).await?;
    if let Some(baseline) = ga_baseline_for(&line, version, patch_lines)
        && version.major <= baseline.version.major
        && let Some(baseline_content) = repo.get_spec_content(baseline.id).await?
        && let Err(reason) = check_compatibility(api_type, &baseline_content, content)
    {
        let proposed = propose_version(&line, version, Impact::Major);
        let message = format!(
            "version {} of {} '{}' is breaking relative to GA {} but does not bump the major — publish as {} instead: {}",
            version,
            api_type.as_str(),
            producername,
            baseline.version,
            proposed,
            reason
        );
        record_version_rejection(
            repo,
            dry_run,
            VersionRejection {
                username,
                producername,
                api_type,
                version,
                reason: "breaking_without_major",
                message: &message,
                proposed: Some(proposed),
            },
        )
        .await;
        return Err(AppError::VersionConflict {
            message,
            proposed,
            rule: "breaking_without_major",
        });
    }

    // `changes` counts are relative to what this exact version stored before
    // (snapshot overwrite / promotion); a brand-new version reports its whole
    // endpoint set as inserts.
    let changes = match &existing {
        Some(entry) => diff_endpoints(&repo.get_endpoints_for_version(entry.id).await?, &endpoints),
        None => ProvideChanges {
            inserts: endpoints.len(),
            updates: 0,
            deletes: 0,
        },
    };

    // Item #20: message-level channel contracts, GA provides only. A snapshot
    // claiming global topic ownership would let one developer's WIP block
    // another Producer's release.
    let contract_ops = if api_type == ApiType::AsyncApi && stability == Stability::Ga {
        match plan_channel_message_contracts(repo, sid, content).await {
            Ok(ops) => ops,
            Err(e) => {
                record_contract_rejection(
                    repo,
                    dry_run,
                    username,
                    producername,
                    api_type,
                    version,
                    &e,
                )
                .await;
                return Err(e);
            }
        }
    } else {
        Vec::new()
    };

    let promoting = existing.as_ref().map(|e| e.stability) == Some(Stability::Snapshot)
        && stability == Stability::Ga;

    if dry_run {
        return Ok(ProvideResponse {
            version,
            stability,
            content_hash: hash,
            changes,
            promoted: promoting,
            // Harvest was planned before the no-op fast path above.
            harvested_subscriptions: harvest_results,
            stream,
        });
    }

    // Attribution is the authenticated Actor — with one exception: promoting a
    // snapshot with byte-identical content keeps the snapshot's provider, so
    // the human who built it stays on the released version (the audit's
    // VERSION_PROMOTED entry still names the promoting Actor). Different
    // content means the promoter owns what they pushed.
    let credited = if promoting && existing.as_ref().is_some_and(|e| e.content_hash == hash) {
        existing
            .as_ref()
            .map(|e| e.provided_by.clone())
            .unwrap_or_default()
    } else {
        username.unwrap_or("").to_string()
    };
    let endpoint_records: Vec<EndpointRecord> = endpoints
        .into_iter()
        .map(|e| EndpointRecord {
            id: None,
            api_type,
            path: e.path,
            normalized_path: e.normalized_path,
            method: e.method,
            yaml_content: e.yaml_content,
            deprecated: e.deprecated,
        })
        .collect();
    let outbox = plan_provide_events(
        repo,
        ProvideFacts {
            producername,
            api_type,
            version,
            stability,
            promoting,
            stream: &stream,
            username,
            line: &line,
            content,
            endpoints: &endpoint_records,
            origin,
            annotations: version_annotations,
        },
    )
    .await?;
    let record = UpsertSpecVersion {
        service_id: sid,
        api_type,
        version,
        stability,
        content,
        content_hash: &hash,
        provided_by: &credited,
        expected_prior_hash,
        now_iso: &now_iso(),
        endpoints: endpoint_records,
        outbox,
    };
    let entry_id = match repo.upsert_spec_version(record).await {
        Ok(id) => id,
        // A CAS refusal deserves a remedy, not a bare "Conflict" — and an
        // accurate one: the guard has three arms (row released concurrently,
        // row overwritten, row vanished), so re-read to say which happened.
        Err(e) => {
            if matches!(e, crate::domain::ports::RepositoryError::Conflict)
                && expected_prior_hash.is_some()
            {
                // The refusal is already decided; the re-read only makes the
                // message accurate. If it fails — most likely under exactly the
                // write load that caused the conflict — degrade the message
                // rather than escalate the 409 into a 500.
                let message = match repo.find_spec_version(sid, api_type, version).await {
                    Ok(Some(entry)) if entry.stability == Stability::Ga => format!(
                        "version {} was released concurrently — nothing left to do",
                        version
                    ),
                    Ok(Some(_)) => {
                        "the snapshot changed while releasing — reload and promote again"
                            .to_string()
                    }
                    Ok(None) => format!(
                        "version {} was deleted while releasing — nothing left to promote",
                        version
                    ),
                    Err(_) => "the version moved while releasing — reload and retry".to_string(),
                };
                return Err(AppError::Conflict(message));
            }
            return Err(e.into());
        }
    };

    apply_contract_ops(repo, contract_ops).await?;

    // The write landed: the latest Provide's origin is the version's, an
    // empty one included — except a promotion that says nothing (the admin
    // page's Promote to GA): releasing the snapshot keeps its why, like it
    // keeps its provider.
    if !(promoting && origin.is_empty()) {
        let origin = VersionOrigin {
            trunk_build: trunk && origin.build_url.is_some(),
            ..origin.clone()
        };
        repo.set_version_origin(entry_id, &origin, &now_iso())
            .await?;
    }
    // Annotations (#91): each name sent replaces its value; names not sent
    // stay. A promotion that sends none keeps what the snapshot carried.
    repo.upsert_version_annotations(entry_id, version_annotations, false, &now_iso())
        .await?;

    // The write landed; stamp the trunk marker on the (possibly fresh) entry.
    if trunk {
        repo.touch_spec_version_trunk(entry_id, &now_iso()).await?;
    }
    // A tagged provide marks the member version within its branch (ADR-0005).
    if let Some(branch) = &tag_branch {
        repo.record_branch_member_version(branch.id, sid, api_type, version, &now_iso())
            .await?;
        count_branch_update(&branch.name);
    }

    // Promotion is a state change worth its own audit entry even when the
    // content is byte-identical to the snapshot it releases.
    if promoting && let Some(actor) = username {
        let details = format!(
            "Promoted {} {} of '{}' to GA — the number is permanently claimed",
            api_type.as_str(),
            version,
            producername
        );
        if let Err(e) = repo
            .insert_audit_log(
                actor,
                NewAuditLog {
                    action: "VERSION_PROMOTED",
                    details: &details,
                    service: Some(producername),
                    version: Some(&version.to_string()),
                    action_type: Some("WRITE"),
                    ..Default::default()
                },
            )
            .await
        {
            tracing::warn!(
                service = producername,
                "Could not record the promotion in the audit log: {}",
                e
            );
        }
    }

    tracing::info!(
        service = producername,
        version = %version,
        "Provided {:?} spec {} as {} (changes: +{} ~{} -{})",
        api_type,
        version,
        stability.as_str(),
        changes.inserts,
        changes.updates,
        changes.deletes
    );

    // #6/ADR-0006: reconcile the harvested subscription set for this Producer.
    // Always for an AsyncAPI (non-tag) provide, even with no subscriptions —
    // an empty set retracts every subscription the Producer previously declared.
    if harvest_asyncapi {
        reconcile_harvest(repo, producername, trunk, &harvest_inputs).await?;
    }

    Ok(ProvideResponse {
        version,
        stability,
        content_hash: hash,
        changes,
        promoted: promoting,
        harvested_subscriptions: harvest_results,
        stream,
    })
}

/// An AsyncAPI message-contract refusal (a PUB message owned by another
/// Producer with a different schema, or a SUB expectation the contract
/// cannot satisfy) is a version-rule rejection like the others: audit row,
/// counter and `provide.rejected` under the rule `message_contract_conflict`.
/// Other errors (a malformed document) are not rejections.
async fn record_contract_rejection(
    repo: &impl SpecRepository,
    dry_run: bool,
    username: Option<&str>,
    producername: &str,
    api_type: ApiType,
    version: SemVer,
    error: &AppError,
) {
    let message = match error {
        AppError::Conflict(message) | AppError::BreakingChange(message) => message,
        _ => return,
    };
    record_version_rejection(
        repo,
        dry_run,
        VersionRejection {
            username,
            producername,
            api_type,
            version,
            reason: "message_contract_conflict",
            message,
            proposed: None,
        },
    )
    .await;
}

/// What a successful Provide is about, for its webhook events (#47).
struct ProvideFacts<'a> {
    producername: &'a str,
    api_type: ApiType,
    version: SemVer,
    stability: Stability,
    promoting: bool,
    stream: &'a ResolvedStream,
    username: Option<&'a str>,
    line: &'a [SpecVersionMeta],
    content: &'a str,
    endpoints: &'a [EndpointRecord],
    origin: &'a VersionOrigin,
    /// The version annotations (#91) this Provide sent.
    annotations: &'a [Annotation],
}

/// The outbox rows a Provide writes with its version-line entry (#47):
/// `version.published` always, with the classification against the previous
/// GA on a GA release; `version.deprecated` when it marks an element
/// deprecated that the previous GA did not have deprecated. Read-only here
/// — the rows land in the Provide's own transaction.
async fn plan_provide_events(
    repo: &impl SpecRepository,
    facts: ProvideFacts<'_>,
) -> Result<Vec<NewWebhookEvent>, AppError> {
    if !webhooks::emission_enabled() {
        return Ok(Vec::new());
    }
    let audience = webhooks::EventAudience::producer(facts.producername);
    let published_to =
        webhooks::fan_out(repo, WebhookEventType::VersionPublished, audience).await?;
    let patch_lines = super::spec_service::patch_lines_enabled(repo).await?;
    let baseline = ga_baseline_for(facts.line, facts.version, patch_lines);
    // The classification is a full diff against the previous GA — computed
    // only when a hook will actually see it.
    let compatibility = match (&baseline, facts.stability, published_to.is_empty()) {
        (Some(baseline), Stability::Ga, false) => match repo.get_spec_content(baseline.id).await? {
            Some(old) => {
                let (api_type, new, inserts) = (
                    facts.api_type,
                    facts.content.to_string(),
                    facts.endpoints.len(),
                );
                let impact = super::run_cpu_bound(move || {
                    Ok(classify_change(api_type, &old, &new, inserts))
                })
                .await?;
                Some((baseline.version, impact))
            }
            None => None,
        },
        _ => None,
    };
    let mut events = Vec::new();
    // The branch reading (san-1029) travels with the origin, as on the pages.
    let mut origin = facts.origin.clone();
    if !published_to.is_empty() {
        super::git_branch_service::compiled_branch_rules(repo)
            .await?
            .read_origin(&mut origin);
    }
    let published = webhooks::version_published_data(&webhooks::VersionPublished {
        producer: facts.producername,
        api_type: facts.api_type,
        version: facts.version,
        stability: facts.stability,
        promoted: facts.promoting,
        stream: facts.stream,
        actor: facts.username,
        compatibility,
        origin: &origin,
        annotations: facts.annotations,
    });
    events.extend(webhooks::event_for(
        WebhookEventType::VersionPublished,
        Some(facts.producername),
        published,
        published_to,
    ));
    let previous = match &baseline {
        Some(baseline) => Some(repo.get_endpoints_for_version(baseline.id).await?),
        None => None,
    };
    let (elements, whole) = webhooks::newly_deprecated(facts.endpoints, previous.as_deref());
    if !elements.is_empty() {
        let data = webhooks::version_deprecated_data(
            facts.producername,
            facts.api_type,
            facts.version,
            facts.stability,
            &elements,
            whole,
        );
        events.extend(
            webhooks::plan_event(repo, WebhookEventType::VersionDeprecated, audience, data).await?,
        );
    }
    Ok(events)
}

/// Reconcile the harvested subscription set for this Producer (#6/ADR-0006):
/// resolve its client id and hand the declared set to the store, which closes
/// what was dropped and (re)opens what is declared.
async fn reconcile_harvest(
    repo: &impl SpecRepository,
    producername: &str,
    trunk: bool,
    inputs: &[HarvestedSubInput],
) -> Result<(), AppError> {
    let client_id = repo.ensure_client(producername).await?;
    repo.reconcile_harvested_subscriptions(client_id, producername, trunk, inputs, &now_iso())
        .await?;
    Ok(())
}

/// Apply planned channel-message-contract mutations.
async fn apply_contract_ops(
    repo: &impl SpecRepository,
    ops: Vec<ContractOp>,
) -> Result<(), AppError> {
    for op in ops {
        match op {
            ContractOp::Upsert(contract) => {
                repo.upsert_channel_message_contract(&contract).await?;
            }
            ContractOp::Delete {
                channel,
                message_name,
            } => {
                repo.delete_channel_message_contract(&channel, &message_name)
                    .await?;
            }
        }
    }
    Ok(())
}

enum ContractOp {
    Upsert(ChannelMessageContract),
    Delete {
        channel: String,
        message_name: String,
    },
}

/// Plan the harvest of a Producer's declared AsyncAPI subscriptions (#6,
/// ADR-0006): for each SUB, resolve the PUB owner against the GA contract store
/// (owner by value; a vanished owner is treated as unfulfilled) and check the
/// expectation is satisfiable. Read-only — returns the reconcile inputs and the
/// response entries. On a **GA** provide an unsatisfiable expectation is fatal
/// (the provide is rejected with `409` before it is written); on a snapshot it
/// is advisory and carried in the result's `drift`.
async fn plan_subscription_harvest(
    repo: &impl SpecRepository,
    content: &str,
    stability: Stability,
) -> Result<(Vec<HarvestedSubInput>, Vec<HarvestedSubscriptionResult>), AppError> {
    let subs = asyncapi::extract_sub_messages(content).map_err(AppError::BadRequest)?;
    let mut inputs = Vec::with_capacity(subs.len());
    let mut results = Vec::with_capacity(subs.len());
    for sub in &subs {
        let contract = repo
            .get_channel_message_contract(&sub.channel, &sub.message_name)
            .await?;
        let (owner_service_id, owner_name) = match &contract {
            Some(c) => match repo.get_service_name_by_id(c.owner_service_id).await? {
                Some(name) => (Some(c.owner_service_id), Some(name)),
                // Owner vanished but a contract row lingers — treat as unfulfilled.
                None => (None, None),
            },
            None => (None, None),
        };
        let drift = match &contract {
            Some(c) => {
                match asyncapi::check_expectation_satisfied(&c.payload_yaml, &sub.payload_yaml) {
                    Ok(()) => None,
                    Err(reason) => {
                        let detail = format!(
                            "channel '{}' message '{}': {}",
                            sub.channel, sub.message_name, reason
                        );
                        if stability == Stability::Ga {
                            return Err(AppError::Conflict(format!(
                                "AsyncAPI subscription expectation is not satisfiable by the current contract — {detail}"
                            )));
                        }
                        Some(detail)
                    }
                }
            }
            None => None,
        };
        inputs.push(HarvestedSubInput {
            channel: sub.channel.clone(),
            message_name: sub.message_name.clone(),
            owner_service_id,
            owner_name: owner_name.clone(),
        });
        results.push(HarvestedSubscriptionResult {
            channel: sub.channel.clone(),
            message_name: sub.message_name.clone(),
            owner: owner_name,
            drift,
        });
    }
    Ok((inputs, results))
}

/// Plan the channel-message-contract changes for a GA AsyncAPI provide.
///
/// For every named PUB message in the submitted document:
/// - no contract yet → insert, owned by this service;
/// - owned by this service (or by a service that no longer exists) → this
///   service (re)owns it, after the owner-widen payload compatibility check;
/// - owned by a *different* live service → accepted only if the payload schema
///   is semantically identical, otherwise rejected `409` naming the owner.
///
/// Messages this service currently owns but no longer provides are planned for
/// deletion. Performs no writes — it only reads and returns the planned ops.
async fn plan_channel_message_contracts(
    repo: &impl SpecRepository,
    service_id: i64,
    content: &str,
) -> Result<Vec<ContractOp>, AppError> {
    let messages = asyncapi::extract_pub_messages(content).map_err(AppError::BadRequest)?;

    let mut ops = Vec::new();
    let mut provided: HashSet<(String, String)> = HashSet::new();

    for msg in &messages {
        provided.insert((msg.channel.clone(), msg.message_name.clone()));

        let existing = repo
            .get_channel_message_contract(&msg.channel, &msg.message_name)
            .await?;

        let owner_alive = match &existing {
            Some(c) => repo
                .get_service_name_by_id(c.owner_service_id)
                .await?
                .is_some(),
            None => false,
        };

        match existing {
            None => ops.push(ContractOp::Upsert(new_contract(msg, service_id))),
            Some(_) if !owner_alive => ops.push(ContractOp::Upsert(new_contract(msg, service_id))),
            Some(contract) if contract.owner_service_id == service_id => {
                if let Err(reason) =
                    asyncapi::check_payload_compatible(&contract.payload_yaml, &msg.payload_yaml)
                {
                    return Err(AppError::BreakingChange(format!(
                        "Incompatible change to owned AsyncAPI message '{}' on channel '{}': {}",
                        msg.message_name, msg.channel, reason
                    )));
                }
                ops.push(ContractOp::Upsert(new_contract(msg, service_id)));
            }
            Some(contract) => {
                if !asyncapi::payloads_equal(&contract.payload_yaml, &msg.payload_yaml) {
                    let owner = repo
                        .get_service_name_by_id(contract.owner_service_id)
                        .await?
                        .unwrap_or_else(|| "another service".to_string());
                    return Err(AppError::Conflict(format!(
                        "AsyncAPI message '{}' on channel '{}' is owned by service '{}' with a different schema; align the schema or rename your message",
                        msg.message_name, msg.channel, owner
                    )));
                }
            }
        }
    }

    for contract in repo.list_channel_message_contracts().await? {
        if contract.owner_service_id == service_id
            && !provided.contains(&(contract.channel.clone(), contract.message_name.clone()))
        {
            ops.push(ContractOp::Delete {
                channel: contract.channel,
                message_name: contract.message_name,
            });
        }
    }

    Ok(ops)
}

fn new_contract(msg: &asyncapi::PubMessage, service_id: i64) -> ChannelMessageContract {
    ChannelMessageContract {
        channel: msg.channel.clone(),
        message_name: msg.message_name.clone(),
        owner_service_id: service_id,
        payload_yaml: msg.payload_yaml.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(build: Option<&str>, change: Option<&str>, trunk_build: bool) -> VersionOrigin {
        VersionOrigin {
            build_url: build.map(str::to_string),
            change_url: change.map(str::to_string),
            tickets: Vec::new(),
            note: None,
            trunk_build,
            ..VersionOrigin::default()
        }
    }

    #[test]
    fn a_re_provide_keeps_the_branch_the_version_was_born_on() {
        let born = VersionOrigin {
            git_branch: Some("feature/master/login".to_string()),
            ..origin(Some("https://ci/branch/9"), None, false)
        };
        let trunk = VersionOrigin {
            git_branch: Some("master".to_string()),
            ..origin(Some("https://ci/main/41"), None, false)
        };
        let merged = origin_for_identical_provide(Some(born.clone()), &trunk, true).unwrap();
        assert_eq!(merged.git_branch.as_deref(), Some("feature/master/login"));
        assert_eq!(merged.build_url.as_deref(), Some("https://ci/main/41"));
        // A plain re-provide from another branch writes nothing.
        assert_eq!(
            origin_for_identical_provide(Some(born), &trunk, false),
            None
        );
    }

    #[test]
    fn a_re_provide_fills_an_empty_branch_and_keeps_the_rest() {
        let stored = VersionOrigin {
            note: Some("laptop".to_string()),
            ..origin(None, Some("https://git/pr/3"), false)
        };
        let incoming = VersionOrigin {
            git_branch: Some("feature/master/login".to_string()),
            git_target_branch: Some("master".to_string()),
            ..origin(Some("https://ci/branch/9"), None, false)
        };
        let merged = origin_for_identical_provide(Some(stored), &incoming, false).unwrap();
        assert_eq!(merged.git_branch.as_deref(), Some("feature/master/login"));
        assert_eq!(merged.git_target_branch.as_deref(), Some("master"));
        assert_eq!(merged.note.as_deref(), Some("laptop"));
        assert_eq!(merged.build_url, None, "only the branch is filled");
    }

    #[test]
    fn the_trunk_build_takes_over_only_the_build_link_of_a_branch_origin() {
        let branch = VersionOrigin {
            tickets: vec!["ORD-7".to_string()],
            note: Some("Ship it".to_string()),
            ..origin(Some("https://ci/branch/9"), Some("https://git/pr/3"), false)
        };
        let trunk = VersionOrigin {
            tickets: vec!["OTHER-1".to_string()],
            ..origin(
                Some("https://ci/main/41"),
                Some("https://git/commit/abc"),
                false,
            )
        };
        let merged = origin_for_identical_provide(Some(branch), &trunk, true).unwrap();
        assert_eq!(merged.build_url.as_deref(), Some("https://ci/main/41"));
        assert_eq!(
            merged.change_url.as_deref(),
            Some("https://git/pr/3"),
            "the PR stays"
        );
        assert_eq!(merged.tickets, vec!["ORD-7".to_string()]);
        assert_eq!(merged.note.as_deref(), Some("Ship it"));
        assert!(merged.trunk_build);

        // Empty fields are filled from the trunk build.
        let bare = origin(Some("https://ci/branch/9"), None, false);
        let merged = origin_for_identical_provide(Some(bare), &trunk, true).unwrap();
        assert_eq!(merged.change_url.as_deref(), Some("https://git/commit/abc"));
        assert_eq!(merged.tickets, vec!["OTHER-1".to_string()]);
    }

    #[test]
    fn a_trunk_origin_stays_and_a_branch_never_replaces_one() {
        let stored = origin(Some("https://ci/main/41"), None, true);
        let branch = origin(Some("https://ci/branch/10"), None, false);
        assert_eq!(
            origin_for_identical_provide(Some(stored.clone()), &branch, false),
            None
        );
        let trunk_again = origin(Some("https://ci/main/42"), None, false);
        assert_eq!(
            origin_for_identical_provide(Some(stored), &trunk_again, true),
            None
        );
        // A trunk build without a build link has nothing to take over.
        let branch_stored = origin(Some("https://ci/branch/9"), None, false);
        let linkless = origin(None, Some("https://git/commit/abc"), false);
        assert_eq!(
            origin_for_identical_provide(Some(branch_stored), &linkless, true),
            None
        );
    }

    const V1: &str = "openapi: 3.0.0\ninfo:\n  title: t\n  version: 1.0.0\npaths:\n  /a:\n    get:\n      responses:\n        '200': { description: ok }\n  /b:\n    get:\n      responses:\n        '200': { description: ok }\n";

    async fn provide(
        repo: &crate::application::mock_repo::MockRepo,
        content: &str,
        stability: Stability,
        caller: Actor,
    ) {
        provide_spec(
            repo,
            ProvideSpecParams {
                producername: "svc",
                api_type: ApiType::OpenApi,
                content,
                stability,
                dry_run: false,
                trunk: false,
                tag: None,
                caller: Some(caller),
                require_prior_content_match: false,
            },
        )
        .await
        .unwrap();
    }

    async fn review(
        repo: &crate::application::mock_repo::MockRepo,
        content: &str,
        stability: Stability,
        reviewer: &str,
    ) -> ProvideVerdict {
        review_provide(
            repo,
            "svc",
            ApiType::OpenApi,
            content,
            stability,
            Some(reviewer),
        )
        .await
        .unwrap()
    }

    fn rejected(verdict: ProvideVerdict) -> (&'static str, String, Option<SemVer>) {
        match verdict {
            ProvideVerdict::Rejected {
                rule,
                message,
                proposed,
            } => (rule, message, proposed),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_review_names_the_rule_a_ga_breaks_without_the_releaser_role() {
        let repo = crate::application::mock_repo::MockRepo::new();
        provide(&repo, V1, Stability::Ga, Actor::test_releaser()).await;

        let changed = V1.replace("/b:", "/c:");
        let (rule, message, proposed) =
            rejected(review(&repo, &changed, Stability::Ga, "nobody").await);
        assert_eq!(rule, "immutable_ga");
        assert!(message.contains("GA and immutable"), "{message}");
        assert_eq!(proposed.map(|v| v.to_string()).as_deref(), Some("2.0.0"));

        let dropped = V1
            .replace("version: 1.0.0", "version: 1.1.0")
            .replace("/b:", "/c:");
        let (rule, _, proposed) = rejected(review(&repo, &dropped, Stability::Ga, "nobody").await);
        assert_eq!(rule, "breaking_without_major");
        assert_eq!(proposed.map(|v| v.to_string()).as_deref(), Some("2.0.0"));

        let (rule, _, _) = rejected(review(&repo, &changed, Stability::Snapshot, "nobody").await);
        assert_eq!(rule, "snapshot_on_ga");
    }

    #[tokio::test]
    async fn a_review_meets_snapshot_ownership_as_its_reviewer_and_stores_nothing() {
        let repo = crate::application::mock_repo::MockRepo::new();
        provide(
            &repo,
            V1,
            Stability::Snapshot,
            Actor::test_releaser_named("alice"),
        )
        .await;
        let changed = V1.replace("/b:", "/c:");

        let (rule, message, proposed) =
            rejected(review(&repo, &changed, Stability::Snapshot, "bob").await);
        assert_eq!(rule, "snapshot_owned");
        assert!(message.contains("provided by 'alice'"), "{message}");
        assert_eq!(proposed.map(|v| v.to_string()).as_deref(), Some("1.1.0"));

        let ProvideVerdict::Accepted(own) =
            review(&repo, &changed, Stability::Snapshot, "alice").await
        else {
            panic!("the owner may overwrite her snapshot");
        };
        assert_eq!(own.changes.inserts, 1);
        assert_eq!(own.changes.deletes, 1);

        let ProvideVerdict::Accepted(promotion) = review(&repo, V1, Stability::Ga, "nobody").await
        else {
            panic!("identical bytes as GA are a promotion");
        };
        assert!(promotion.promoted);

        let new_version = V1.replace("version: 1.0.0", "version: 3.0.0");
        let ProvideVerdict::Accepted(fresh) =
            review(&repo, &new_version, Stability::Ga, "nobody").await
        else {
            panic!("a new number is free");
        };
        assert_eq!(fresh.changes.inserts, 2);

        let sid = repo.find_service("svc").await.unwrap().unwrap();
        let line = repo.list_spec_versions(sid).await.unwrap();
        assert_eq!(line.len(), 1, "a review stores nothing: {line:?}");
        assert_eq!(line[0].stability, Stability::Snapshot);
        assert_eq!(line[0].provided_by, "alice");
        let audit = repo.audit_logs.lock().unwrap();
        assert!(
            audit.iter().all(|l| l.action != "VERSION_REJECTED"),
            "a review audits nothing: {audit:?}"
        );
    }

    #[tokio::test]
    async fn a_review_names_a_message_contract_another_producer_owns() {
        let repo = crate::application::mock_repo::MockRepo::new();
        let doc = |payload: &str| {
            format!(
                "asyncapi: 2.6.0\ninfo: {{ title: t, version: 1.0.0 }}\nchannels:\n  orders:\n    publish:\n      message:\n        name: OrderPlaced\n        payload: {payload}\n"
            )
        };
        let owned = doc("{ type: object }");
        provide_spec(
            &repo,
            ProvideSpecParams {
                producername: "shop",
                api_type: ApiType::AsyncApi,
                content: &owned,
                stability: Stability::Ga,
                dry_run: false,
                trunk: false,
                tag: None,
                caller: Some(Actor::test_releaser()),
                require_prior_content_match: false,
            },
        )
        .await
        .unwrap();
        let other = doc("{ type: string }");
        let verdict = review_provide(
            &repo,
            "billing",
            ApiType::AsyncApi,
            &other,
            Stability::Ga,
            Some("nobody"),
        )
        .await
        .unwrap();
        let (rule, message, proposed) = rejected(verdict);
        assert_eq!(rule, "message_contract_conflict");
        assert!(message.contains("owned by service 'shop'"), "{message}");
        assert_eq!(proposed, None);
    }

    #[tokio::test]
    async fn a_review_of_an_invalid_document_is_the_error() {
        let repo = crate::application::mock_repo::MockRepo::new();
        let err = review_provide(
            &repo,
            "svc",
            ApiType::OpenApi,
            "openapi: 3.0.0\ninfo:\n  title: t\npaths: {}\n",
            Stability::Ga,
            None,
        )
        .await
        .unwrap_err();
        assert!(matches!(err, AppError::BadRequest(_)), "{err:?}");
        assert_eq!(repo.find_service("svc").await.unwrap(), None);
    }

    #[test]
    fn an_empty_slot_takes_the_origin_marked_by_the_build_it_came_from() {
        let incoming = origin(Some("https://ci/main/41"), None, false);
        assert!(
            origin_for_identical_provide(None, &incoming, true)
                .unwrap()
                .trunk_build
        );
        assert!(
            !origin_for_identical_provide(None, &incoming, false)
                .unwrap()
                .trunk_build
        );
    }
}
