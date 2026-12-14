//! What a system's Backstage `catalog-info.yaml` says about it, pushed by
//! its build: the Peripheral Resources outside Sanshain it depends on (#46),
//! drawn in the network graph, and its context — owner, description, source
//! location and links (#48) — shown on its node and its page — and the
//! Backstage system it belongs to, which fills an empty domain (ADR-0010).

use super::webhook_service as webhooks;
use super::{now_iso, run_cpu_bound};
use crate::domain::models::*;
use crate::domain::ports::SpecRepository;
use tracing::instrument;

/// Record the periphery and the context the system's `catalog-info.yaml`
/// declares, replacing what the system pushed before. The periphery always
/// updates the dev set; a trunk push updates the trunk set too (the dev view
/// is all activity, trunk included). The context (#48) is one present-day
/// fact per system and so is written by a trunk push only (san-1051), as is
/// the domain its Backstage system fills: a build of an old release must not
/// turn its ancient `catalog-info.yaml` into today's. A file Sanshain cannot read as the
/// system's Component records nothing — not even "no periphery", so the
/// previous set and context stay — and answers `recorded: false` with the
/// reason as a warning: the graph is informational and never fails a build
/// (ADR-0007 amendment).
pub async fn push_catalog(
    repo: &impl SpecRepository,
    system: &str,
    catalog_info_yaml: &str,
    trunk: bool,
) -> Result<CatalogPushResult, AppError> {
    push_catalog_on_stream(repo, system, catalog_info_yaml, trunk, None).await
}

/// [`push_catalog`] with the build's Sanshain tag (san-1052). A push on an
/// existing sanshain-branch writes the dev set and that branch's periphery
/// and context, never the present day. An unknown tag, or a tag with trunk,
/// is recorded in dev only with a warning, as provides and requires are
/// (ADR-0005).
#[instrument(skip_all, fields(system = %system, trunk, tag))]
pub async fn push_catalog_on_stream(
    repo: &impl SpecRepository,
    system: &str,
    catalog_info_yaml: &str,
    trunk: bool,
    tag: Option<&str>,
) -> Result<CatalogPushResult, AppError> {
    let tag = tag.map(str::trim).filter(|t| !t.is_empty());
    let stream = super::spec_service::resolve_stream(repo, trunk, tag).await?;
    let trunk = stream.trunk;
    let branch = stream.branch;
    let mut stream_warnings = stream.warnings;
    let system = system.trim().to_string();
    if system.is_empty() {
        return Err(AppError::BadRequest(
            "a catalog push needs a non-empty system name".to_string(),
        ));
    }
    let yaml = catalog_info_yaml.to_string();
    let parse_for = system.clone();
    let parsed =
        run_cpu_bound(move || Ok(crate::backstage::read_component(&yaml, &parse_for))).await?;
    // san-1075: a retired system's catalog records nothing. A push that says
    // what is already stored answers as always, writing nothing; any other is
    // answered `recorded: false` with the reason, not refused: the catalog is
    // informational and never fails a build (ADR-0007).
    if super::system_retirement_service::is_system_retired(repo, &system).await? {
        let tag = branch.as_ref().map(|b| b.name.clone());
        if let Ok(component) = &parsed
            && catalog_unchanged(repo, &system, trunk, branch.as_ref(), component).await?
        {
            return Ok(CatalogPushResult {
                system,
                trunk,
                tag,
                resources: component.resources.clone(),
                components: component.components.clone(),
                recorded: true,
                warnings: stream_warnings,
                changed: false,
            });
        }
        stream_warnings.push(format!(
            "'{system}' is retired: its catalog is not recorded"
        ));
        return Ok(CatalogPushResult {
            system,
            trunk,
            tag,
            resources: Vec::new(),
            components: Vec::new(),
            recorded: false,
            warnings: stream_warnings,
            changed: false,
        });
    }
    let component = match parsed {
        Ok(component) => component,
        Err(e) => {
            // `catalog.recorded` with `recorded: false` (#47): nothing else
            // is written, so the event goes to the outbox on its own.
            let warning = e.to_string();
            let data = webhooks::catalog_recorded_data(&system, trunk, false, Some(&warning), 0);
            if let Some(event) = catalog_event(repo, &system, data).await? {
                repo.insert_webhook_events(&[event]).await?;
            }
            stream_warnings.push(warning);
            return Ok(CatalogPushResult {
                system,
                trunk,
                tag: branch.map(|b| b.name),
                resources: Vec::new(),
                components: Vec::new(),
                recorded: false,
                warnings: stream_warnings,
                changed: false,
            });
        }
    };
    let now = now_iso();
    // `catalog.recorded` (#47) rides the periphery's transaction.
    let data =
        webhooks::catalog_recorded_data(&system, trunk, true, None, component.resources.len());
    let outbox = catalog_event(repo, &system, data)
        .await?
        .into_iter()
        .collect();
    // `component:` refs ride the periphery set (ADR-0010): the report drops
    // the ones a Sanshain system answers for, the rest draw as missing.
    let refs: Vec<String> = component
        .resources
        .iter()
        .chain(component.components.iter())
        .cloned()
        .collect();
    let periphery_changed = repo
        .reconcile_periphery(
            &system,
            trunk,
            branch.as_ref().map(|b| b.id),
            &refs,
            &now,
            outbox,
        )
        .await?;
    let (context_changed, domain_changed) = match &branch {
        Some(branch) => (
            repo.upsert_branch_system_context(branch.id, &system, &component.context, &now)
                .await?,
            false,
        ),
        None if trunk => (
            repo.upsert_system_context(&system, &component.context, &now)
                .await?,
            fill_domain_from_system(repo, &system, component.system.as_deref()).await?,
        ),
        None => (false, false),
    };
    metrics::counter!("sanshain_catalog_pushes_total").increment(1);
    Ok(CatalogPushResult {
        system,
        trunk,
        tag: branch.map(|b| b.name),
        resources: component.resources,
        components: component.components,
        recorded: true,
        warnings: stream_warnings,
        changed: periphery_changed || context_changed || domain_changed,
    })
}

/// Whether a push would change nothing on its stream (san-1075): the same
/// periphery in dev and in the stream's set, the same context where the
/// stream keeps one, and no empty domain to fill.
async fn catalog_unchanged(
    repo: &impl SpecRepository,
    system: &str,
    trunk: bool,
    branch: Option<&BranchInfo>,
    component: &crate::backstage::CatalogComponent,
) -> Result<bool, AppError> {
    let mut wanted: Vec<String> = component
        .resources
        .iter()
        .chain(component.components.iter())
        .cloned()
        .collect();
    wanted.sort();
    wanted.dedup();
    let mut tracks = vec![PeripheryTrack::Dev];
    match branch {
        Some(branch) => tracks.push(PeripheryTrack::Branch(branch.id)),
        None if trunk => tracks.push(PeripheryTrack::Trunk),
        None => {}
    }
    for track in tracks {
        let mut held: Vec<String> = repo
            .list_periphery(track, None)
            .await?
            .into_iter()
            .filter(|edge| edge.system == system)
            .map(|edge| edge.resource)
            .collect();
        held.sort();
        held.dedup();
        if held != wanted {
            return Ok(false);
        }
    }
    let same_context = |stored: Option<&SystemContext>| match stored {
        Some(stored) => *stored == component.context,
        None => component.context == SystemContext::default(),
    };
    match branch {
        Some(branch) => {
            let contexts = repo.list_branch_system_contexts(branch.id).await?;
            Ok(same_context(contexts.get(system)))
        }
        None if trunk => {
            let stored = repo.get_system_context(system).await?;
            Ok(same_context(stored.as_ref())
                && !would_fill_domain(repo, system, component.system.as_deref()).await?)
        }
        None => Ok(true),
    }
}

/// Whether [`fill_domain_from_system`] would write: a Producer of that name
/// with no domain, and a Backstage system to fill it with.
async fn would_fill_domain(
    repo: &impl SpecRepository,
    system: &str,
    backstage_system: Option<&str>,
) -> Result<bool, AppError> {
    if backstage_system.is_none() {
        return Ok(false);
    }
    Ok(repo
        .list_producers_detailed()
        .await?
        .into_iter()
        .find(|p| p.name == system)
        .is_some_and(|p| p.domain.as_deref().is_none_or(|d| d.trim().is_empty())))
}

/// `spec.system` names the Backstage system the Component belongs to — the
/// graph's natural cluster. It fills a Producer's domain once, when none is
/// set; a domain an administrator typed stays whatever the next push says
/// (ADR-0010). A pure Consumer has no domain, so nothing happens for it.
/// Answers whether the domain changed.
async fn fill_domain_from_system(
    repo: &impl SpecRepository,
    system: &str,
    backstage_system: Option<&str>,
) -> Result<bool, AppError> {
    let Some(domain) = backstage_system else {
        return Ok(false);
    };
    if repo.find_service(system).await?.is_none() {
        return Ok(false);
    }
    let Some(producer) = repo
        .list_producers_detailed()
        .await?
        .into_iter()
        .find(|p| p.name == system)
    else {
        return Ok(false);
    };
    if producer
        .domain
        .as_deref()
        .is_some_and(|d| !d.trim().is_empty())
    {
        return Ok(false);
    }
    repo.update_producer_metadata(system, producer.icon.as_deref(), Some(domain))
        .await?;
    Ok(true)
}

/// The outbox row of a catalog push (#47): the system's own hooks — as a
/// Producer and as a Consumer, the push is about the system whatever its
/// role — plus the global ones. Not the system's Consumers: a catalog push
/// is about the system, not about what it provides.
async fn catalog_event(
    repo: &impl SpecRepository,
    system: &str,
    data: serde_json::Value,
) -> Result<Option<NewWebhookEvent>, AppError> {
    webhooks::plan_event(
        repo,
        WebhookEventType::CatalogRecorded,
        webhooks::EventAudience {
            producer: Some(system),
            consumers: &[system],
            follow_edges: false,
        },
        data,
    )
    .await
}

/// A Producer's context (#48), `None` inside when no push described it;
/// `NotFound` when there is no such Producer.
#[instrument(skip_all, fields(name = %name))]
pub async fn producer_context(
    repo: &impl SpecRepository,
    name: &str,
) -> Result<ParticipantContext, AppError> {
    if repo.find_service(name).await?.is_none() {
        return Err(AppError::NotFound(format!("Service not found: {name}")));
    }
    participant_context(repo, name).await
}

/// A Consumer's context (#48); `NotFound` when there is no such Consumer.
#[instrument(skip_all, fields(name = %name))]
pub async fn consumer_context(
    repo: &impl SpecRepository,
    name: &str,
) -> Result<ParticipantContext, AppError> {
    if !repo.list_consumers().await?.iter().any(|c| c == name) {
        return Err(AppError::NotFound(format!("Client not found: {name}")));
    }
    participant_context(repo, name).await
}

async fn participant_context(
    repo: &impl SpecRepository,
    name: &str,
) -> Result<ParticipantContext, AppError> {
    Ok(ParticipantContext {
        name: name.to_string(),
        context: repo.get_system_context(name).await?,
        annotations: repo.get_system_annotations(name).await?,
    })
}

/// Clear a system's information (#92): its catalog context and its system
/// annotations go, its current periphery and missing-component edges close
/// (dev and trunk; the timeline keeps them, sanshain-branch copies stay
/// untouched). The next build's push sets everything again. `NotFound` for
/// a name that is neither a Producer nor a Consumer.
#[instrument(skip_all, fields(system = %name))]
pub async fn clear_system_information(
    repo: &impl SpecRepository,
    name: &str,
) -> Result<(), AppError> {
    if !participants(repo).await?.iter().any(|p| p == name) {
        return Err(AppError::NotFound(format!(
            "no system '{name}': it is neither a Producer nor a Consumer"
        )));
    }
    repo.reconcile_periphery(name, true, None, &[], &now_iso(), Vec::new())
        .await?;
    repo.delete_system_context(name).await?;
    repo.delete_system_annotations(name).await?;
    Ok(())
}

/// Every Producer and Consumer name — who counts as a participant.
#[instrument(skip_all)]
pub(crate) async fn participants(repo: &impl SpecRepository) -> Result<Vec<String>, AppError> {
    let mut names = repo.list_producers().await?;
    names.extend(repo.list_consumers().await?);
    names.sort();
    names.dedup();
    Ok(names)
}

/// Close the dev and trunk periphery, and forget the context (#48), of every
/// `candidate` that is no longer a Producer or a Consumer, so a deleted
/// system leaves no stray node behind. Callers pass only names that *were*
/// participants before their delete. The periphery is closed, not deleted:
/// the timeline keeps it, and a sanshain-branch's copy is never touched
/// (ADR-0005 #26B). The context has no timeline, so its row goes.
#[instrument(skip_all)]
pub(crate) async fn close_catalog_of_departed(
    repo: &impl SpecRepository,
    candidates: &[String],
) -> Result<(), AppError> {
    let remaining = participants(repo).await?;
    let now = now_iso();
    for system in candidates {
        if !remaining.contains(system) {
            repo.reconcile_periphery(system, true, None, &[], &now, Vec::new())
                .await?;
            repo.delete_system_context(system).await?;
            repo.delete_system_annotations(system).await?;
            // san-1075: a deleted name is no longer retired; a new system of
            // that name starts live.
            repo.unretire_system(system).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::mock_repo::MockRepo;

    fn catalog(name: &str, depends_on: &[&str]) -> String {
        let refs: String = depends_on.iter().map(|r| format!("    - {r}\n")).collect();
        format!(
            "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: {name}\nspec:\n  dependsOn:\n{refs}"
        )
    }

    /// san-1075: a retired system's push that says what is stored is answered
    /// as always, writing nothing; any other records nothing and says why.
    #[tokio::test]
    async fn a_retired_systems_push_answers_as_usual_only_when_nothing_changes() {
        let repo = MockRepo::new();
        let yaml = format!(
            "{}metadata:\n  name: orders\n  description: Takes orders.\n",
            catalog("orders", &["orders-db"]).replace("metadata:\n  name: orders\n", "")
        );
        assert!(
            push_catalog(&repo, "orders", &yaml, true)
                .await
                .unwrap()
                .recorded
        );
        repo.retire_system("orders", "root", "2026-12-14T00:00:00Z")
            .await
            .unwrap();

        for trunk in [true, false] {
            let same = push_catalog(&repo, "orders", &yaml, trunk).await.unwrap();
            assert!(same.recorded, "trunk={trunk}");
            assert!(same.warnings.is_empty(), "{:?}", same.warnings);
            assert!(!same.changed);
            assert_eq!(
                same.resources,
                vec!["resource:default/orders-db".to_string()]
            );
        }

        let other = push_catalog(&repo, "orders", &catalog("orders", &["other-db"]), true)
            .await
            .unwrap();
        assert!(!other.recorded);
        assert_eq!(
            other.warnings,
            vec!["'orders' is retired: its catalog is not recorded".to_string()]
        );
        // Nothing of it was written.
        let trunk = repo
            .list_periphery(PeripheryTrack::Trunk, None)
            .await
            .unwrap();
        assert_eq!(trunk.len(), 1);
        assert_eq!(trunk[0].resource, "resource:default/orders-db");
        // The same context with another description is a change too.
        let described = yaml.replace("Takes orders.", "Takes returns.");
        assert!(
            !push_catalog(&repo, "orders", &described, true)
                .await
                .unwrap()
                .recorded
        );
        // A plain push carries no context: only the periphery counts.
        assert!(
            push_catalog(&repo, "orders", &described, false)
                .await
                .unwrap()
                .recorded
        );
    }

    #[tokio::test]
    async fn a_dev_push_records_the_dev_set_only() {
        let repo = MockRepo::new();
        let result = push_catalog(&repo, "orders", &catalog("orders", &["orders-db"]), false)
            .await
            .unwrap();
        assert_eq!(
            result,
            CatalogPushResult {
                system: "orders".to_string(),
                trunk: false,
                tag: None,
                resources: vec!["resource:default/orders-db".to_string()],
                components: Vec::new(),
                recorded: true,
                warnings: Vec::new(),
                changed: true,
            }
        );
        let dev = repo
            .list_periphery(PeripheryTrack::Dev, None)
            .await
            .unwrap();
        assert_eq!(
            dev,
            vec![PeripheralDependency {
                system: "orders".to_string(),
                resource: "resource:default/orders-db".to_string(),
            }]
        );
        let trunk = repo
            .list_periphery(PeripheryTrack::Trunk, None)
            .await
            .unwrap();
        assert!(trunk.is_empty());
    }

    #[tokio::test]
    async fn a_trunk_push_records_trunk_and_dev() {
        let repo = MockRepo::new();
        push_catalog(&repo, "orders", &catalog("orders", &["orders-db"]), true)
            .await
            .unwrap();
        for track in [PeripheryTrack::Dev, PeripheryTrack::Trunk] {
            let set = repo.list_periphery(track, None).await.unwrap();
            assert_eq!(set.len(), 1, "{track:?}");
            assert_eq!(set[0].resource, "resource:default/orders-db");
        }
    }

    #[tokio::test]
    async fn a_push_replaces_the_previous_set_and_keeps_history() {
        let repo = MockRepo::new();
        push_catalog(
            &repo,
            "orders",
            &catalog("orders", &["old-db", "cache"]),
            true,
        )
        .await
        .unwrap();
        push_catalog(
            &repo,
            "orders",
            &catalog("orders", &["new-db", "cache"]),
            true,
        )
        .await
        .unwrap();
        let current: Vec<String> = repo
            .list_periphery(PeripheryTrack::Trunk, None)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.resource)
            .collect();
        assert_eq!(
            current,
            vec![
                "resource:default/cache".to_string(),
                "resource:default/new-db".to_string(),
            ]
        );
        // The replaced resource is closed, not deleted.
        let rows = repo.periphery.lock().unwrap();
        let old: Vec<_> = rows
            .iter()
            .filter(|r| r.resource == "resource:default/old-db")
            .collect();
        assert_eq!(old.len(), 2);
        assert!(old.iter().all(|r| r.valid_to.is_some()));
    }

    #[tokio::test]
    async fn an_empty_depends_on_clears_the_set() {
        let repo = MockRepo::new();
        push_catalog(&repo, "orders", &catalog("orders", &["orders-db"]), false)
            .await
            .unwrap();
        let empty =
            "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: orders\n";
        let result = push_catalog(&repo, "orders", empty, false).await.unwrap();
        assert!(result.resources.is_empty());
        assert!(
            repo.list_periphery(PeripheryTrack::Dev, None)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_mismatched_component_records_nothing_and_warns() {
        let repo = MockRepo::new();
        let result = push_catalog(&repo, "orders", &catalog("billing", &["db"]), false)
            .await
            .unwrap();
        assert!(!result.recorded);
        assert!(result.resources.is_empty());
        assert_eq!(result.warnings.len(), 1);
        assert!(
            result.warnings[0].contains("no Component named 'orders'"),
            "{:?}",
            result.warnings
        );
        assert!(repo.periphery.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_unreadable_file_keeps_the_previous_periphery() {
        let repo = MockRepo::new();
        push_catalog(&repo, "orders", &catalog("orders", &["orders-db"]), true)
            .await
            .unwrap();
        for bad in [
            "key: [unclosed",
            "just a string",
            &catalog("billing", &["x"]),
        ] {
            let result = push_catalog(&repo, "orders", bad, true).await.unwrap();
            assert!(!result.recorded, "{bad}");
            assert_eq!(result.warnings.len(), 1, "{bad}");
        }
        for track in [PeripheryTrack::Dev, PeripheryTrack::Trunk] {
            let set = repo.list_periphery(track, None).await.unwrap();
            assert_eq!(set.len(), 1, "{track:?}");
            assert_eq!(set[0].resource, "resource:default/orders-db");
        }
        let rows = repo.periphery.lock().unwrap();
        assert!(rows.iter().all(|r| r.valid_to.is_none()));
    }

    #[tokio::test]
    async fn only_candidates_without_a_role_lose_their_periphery() {
        let repo = MockRepo::new();
        repo.ensure_service("users").await.unwrap();
        for system in ["users", "gone", "catalog-only"] {
            push_catalog(&repo, system, &catalog(system, &["db"]), true)
                .await
                .unwrap();
        }
        // `catalog-only` was never a participant, so it is no candidate.
        close_catalog_of_departed(&repo, &["users".to_string(), "gone".to_string()])
            .await
            .unwrap();
        for track in [PeripheryTrack::Dev, PeripheryTrack::Trunk] {
            let systems: Vec<String> = repo
                .list_periphery(track, None)
                .await
                .unwrap()
                .into_iter()
                .map(|p| p.system)
                .collect();
            assert_eq!(
                systems,
                vec!["catalog-only".to_string(), "users".to_string()],
                "{track:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_push_records_the_context_and_an_identical_push_changes_nothing() {
        let repo = MockRepo::new();
        let described = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: orders\n  description: Orders.\nspec:\n  owner: team-orders\n";
        let first = push_catalog(&repo, "orders", described, true)
            .await
            .unwrap();
        assert!(first.recorded && first.changed);
        assert_eq!(
            repo.get_system_context("orders").await.unwrap(),
            Some(SystemContext {
                owner: Some(SystemOwner {
                    kind: "group".to_string(),
                    name: "team-orders".to_string(),
                }),
                description: Some("Orders.".to_string()),
                ..SystemContext::default()
            })
        );
        let again = push_catalog(&repo, "orders", described, true)
            .await
            .unwrap();
        assert!(again.recorded && !again.changed);
        // A push without the fields replaces the context with an empty one.
        let bare = push_catalog(&repo, "orders", &catalog("orders", &[]), true)
            .await
            .unwrap();
        assert!(bare.changed);
        assert_eq!(
            repo.get_system_context("orders").await.unwrap(),
            Some(SystemContext::default())
        );
    }

    #[tokio::test]
    async fn only_a_trunk_push_writes_the_present_day_context() {
        let repo = MockRepo::new();
        let today = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: orders\n  description: Today.\n";
        let ancient = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: orders\n  description: Ancient.\n";
        push_catalog(&repo, "orders", ancient, false).await.unwrap();
        assert_eq!(repo.get_system_context("orders").await.unwrap(), None);
        push_catalog(&repo, "orders", today, true).await.unwrap();
        let old_release = push_catalog(&repo, "orders", ancient, false).await.unwrap();
        assert!(old_release.recorded);
        assert_eq!(
            repo.get_system_context("orders")
                .await
                .unwrap()
                .and_then(|c| c.description),
            Some("Today.".to_string())
        );
    }

    #[tokio::test]
    async fn an_unreadable_file_keeps_the_previous_context() {
        let repo = MockRepo::new();
        let described = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: orders\n  description: Orders.\n";
        push_catalog(&repo, "orders", described, true)
            .await
            .unwrap();
        push_catalog(&repo, "orders", &catalog("billing", &[]), true)
            .await
            .unwrap();
        assert_eq!(
            repo.get_system_context("orders")
                .await
                .unwrap()
                .and_then(|c| c.description),
            Some("Orders.".to_string())
        );
    }

    #[tokio::test]
    async fn the_context_of_a_departed_participant_is_forgotten() {
        let repo = MockRepo::new();
        repo.ensure_service("users").await.unwrap();
        for system in ["users", "gone"] {
            push_catalog(&repo, system, &catalog(system, &["db"]), true)
                .await
                .unwrap();
        }
        close_catalog_of_departed(&repo, &["users".to_string(), "gone".to_string()])
            .await
            .unwrap();
        let remaining: Vec<String> = repo
            .list_system_contexts()
            .await
            .unwrap()
            .into_keys()
            .collect();
        assert_eq!(remaining, vec!["users".to_string()]);
    }

    #[tokio::test]
    async fn producer_and_consumer_context_answer_404_for_unknown_names() {
        let repo = MockRepo::new();
        repo.ensure_service("orders").await.unwrap();
        assert!(matches!(
            producer_context(&repo, "ghost").await,
            Err(AppError::NotFound(_))
        ));
        assert!(matches!(
            consumer_context(&repo, "orders").await,
            Err(AppError::NotFound(_))
        ));
        assert_eq!(
            producer_context(&repo, "orders").await.unwrap(),
            ParticipantContext {
                name: "orders".to_string(),
                context: None,
                annotations: Vec::new(),
            }
        );
    }

    #[tokio::test]
    async fn clearing_a_system_drops_its_information_and_refuses_unknown_names() {
        let repo = MockRepo::new();
        repo.ensure_service("orders").await.unwrap();
        push_catalog(&repo, "orders", &catalog("orders", &["orders-db"]), true)
            .await
            .unwrap();
        repo.upsert_system_annotations(
            "orders",
            &[Annotation {
                name: "ci".to_string(),
                value: "x".to_string(),
            }],
            "2026-11-08T00:00:00Z",
        )
        .await
        .unwrap();
        clear_system_information(&repo, "orders").await.unwrap();
        assert!(
            repo.get_system_annotations("orders")
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(repo.get_system_context("orders").await.unwrap(), None);
        for track in [PeripheryTrack::Dev, PeripheryTrack::Trunk] {
            assert!(repo.list_periphery(track, None).await.unwrap().is_empty());
        }
        assert!(matches!(
            clear_system_information(&repo, "ghost").await,
            Err(AppError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn a_blank_system_name_is_refused() {
        let repo = MockRepo::new();
        assert!(matches!(
            push_catalog(&repo, "  ", &catalog("orders", &[]), false).await,
            Err(AppError::BadRequest(_))
        ));
    }
}
