use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use moka::future::Cache;

use crate::domain::models::*;
use crate::domain::ports::{
    DropConsumerDependencies, EndpointMap, NewApiToken, NewAuditLog, NewWebhook,
    RecordDependencyParams, RecordTrunkPinParams, RepositoryError, RewriteSpecText, SpecRepository,
    UpsertSpecVersion,
};
use crate::infrastructure::database::DatabaseRepo;

/// (spec_version_id, api_type, normalized_path, method)
type EndpointKey = (i64, ApiType, String, String);
/// (service_id, api_type, version-string)
type SpecVersionKey = (i64, ApiType, String);

#[derive(Clone)]
pub struct CachedSpecRepository {
    inner: Box<DatabaseRepo>,
    // Spec data (60% of budget)
    endpoint_cache: Cache<EndpointKey, Arc<(i64, String, bool)>>,
    version_endpoints_cache: Cache<i64, Arc<Vec<EndpointRecord>>>,
    spec_content_cache: Cache<i64, Arc<String>>,
    // Reports (20%)
    report_cache: Cache<String, Arc<DependencyReport>>,
    services_cache: Cache<String, Arc<Vec<ProducerSummary>>>,
    // ID / metadata lookups (10%)
    service_id_cache: Cache<String, i64>,
    spec_version_cache: Cache<SpecVersionKey, Arc<SpecVersionMeta>>,
    // Listings (10%)
    services_list_cache: Cache<String, Arc<Vec<String>>>,
    clients_list_cache: Cache<String, Arc<Vec<String>>>,
    // Authorisation (entry-count bounded, short TTL)
    effective_roles_cache: Cache<i64, Arc<Vec<String>>>,
    // Settings (entry-count bounded, short TTL)
    settings_cache: Cache<String, Arc<Option<String>>>,
    // Groups and their role grants (entry-count bounded, short TTL) — read per
    // authenticated request for directory-backed users (roles_from_directory)
    groups_list_cache: Cache<(), Arc<Vec<Group>>>,
    group_roles_cache: Cache<i64, Arc<Vec<String>>>,
    // Stats
    hits: Arc<AtomicU64>,
    misses: Arc<AtomicU64>,
    memory_limit_mb: Arc<AtomicU64>,
}

fn mb_to_bytes(mb: u64) -> u64 {
    mb.saturating_mul(1024 * 1024)
}

/// Cache weight of an entry in bytes: its parts summed, saturating instead of
/// overflowing, capped at what moka's `u32` weight can carry.
fn weight(parts: impl IntoIterator<Item = usize>) -> u32 {
    let bytes = parts.into_iter().fold(0, usize::saturating_add);
    u32::try_from(bytes).unwrap_or(u32::MAX)
}

/// `count` items of `each` bytes, saturating.
fn times(count: usize, each: usize) -> usize {
    count.saturating_mul(each)
}

/// Safety net for the effective-roles cache: writes that bypass this
/// repository (direct SQL) take effect within this window. Writes *through*
/// the repository invalidate immediately and never wait on it.
const EFFECTIVE_ROLES_TTL_SECS: u64 = 10;

/// Safety net for the settings cache, same contract as
/// [`EFFECTIVE_ROLES_TTL_SECS`]: `set_setting` through this repository
/// invalidates immediately; the TTL bounds how long a write from *another
/// instance* sharing the database (or direct SQL) can go unnoticed here.
const SETTINGS_TTL_SECS: u64 = 10;

/// Safety net for the data caches (resolved endpoints, endpoint lists per
/// version, spec content, reports, Producer and Consumer lists, version
/// metadata), same contract as [`EFFECTIVE_ROLES_TTL_SECS`]: a Provide through
/// this repository invalidates immediately; the TTL bounds how long a write on
/// *another replica* sharing the database can go unnoticed here. The window is
/// part of the multi-replica contract in `site/operator/deployment.html` (Scaling).
const DATA_TTL_SECS: u64 = 10;

struct RepoCaches {
    endpoint_cache: Cache<EndpointKey, Arc<(i64, String, bool)>>,
    version_endpoints_cache: Cache<i64, Arc<Vec<EndpointRecord>>>,
    spec_content_cache: Cache<i64, Arc<String>>,
    report_cache: Cache<String, Arc<DependencyReport>>,
    services_cache: Cache<String, Arc<Vec<ProducerSummary>>>,
    service_id_cache: Cache<String, i64>,
    spec_version_cache: Cache<SpecVersionKey, Arc<SpecVersionMeta>>,
    services_list_cache: Cache<String, Arc<Vec<String>>>,
    clients_list_cache: Cache<String, Arc<Vec<String>>>,
    effective_roles_cache: Cache<i64, Arc<Vec<String>>>,
    settings_cache: Cache<String, Arc<Option<String>>>,
    groups_list_cache: Cache<(), Arc<Vec<Group>>>,
    group_roles_cache: Cache<i64, Arc<Vec<String>>>,
}

impl CachedSpecRepository {
    pub fn new(inner: DatabaseRepo, memory_limit_mb: u64) -> Self {
        Self::with_data_ttl(inner, memory_limit_mb, Duration::from_secs(DATA_TTL_SECS))
    }

    /// Like [`Self::new`], with the data caches' time to live overridden.
    /// Production uses [`DATA_TTL_SECS`] through `new`; tests use a short
    /// value to exercise the multi-replica safety net without waiting 10 s.
    pub fn with_data_ttl(inner: DatabaseRepo, memory_limit_mb: u64, data_ttl: Duration) -> Self {
        let caches = Self::build_caches(memory_limit_mb, data_ttl);
        Self {
            inner: Box::new(inner),
            endpoint_cache: caches.endpoint_cache,
            version_endpoints_cache: caches.version_endpoints_cache,
            spec_content_cache: caches.spec_content_cache,
            report_cache: caches.report_cache,
            services_cache: caches.services_cache,
            service_id_cache: caches.service_id_cache,
            spec_version_cache: caches.spec_version_cache,
            services_list_cache: caches.services_list_cache,
            clients_list_cache: caches.clients_list_cache,
            effective_roles_cache: caches.effective_roles_cache,
            settings_cache: caches.settings_cache,
            groups_list_cache: caches.groups_list_cache,
            group_roles_cache: caches.group_roles_cache,
            hits: Arc::new(AtomicU64::new(0)),
            misses: Arc::new(AtomicU64::new(0)),
            memory_limit_mb: Arc::new(AtomicU64::new(memory_limit_mb)),
        }
    }

    fn build_caches(memory_limit_mb: u64, data_ttl: Duration) -> RepoCaches {
        let total = mb_to_bytes(memory_limit_mb);
        let spec_budget = total.saturating_mul(60) / 100;
        let report_budget = total.saturating_mul(20) / 100;
        let id_budget = total.saturating_mul(10) / 100;
        let list_budget = total.saturating_mul(10) / 100;

        // Spec data caches (60%)
        let endpoint_cache = Cache::builder()
            .max_capacity(spec_budget / 3)
            .time_to_live(data_ttl)
            .weigher(|_k: &EndpointKey, v: &Arc<(i64, String, bool)>| weight([v.1.len(), 80]))
            .build();

        let version_endpoints_cache = Cache::builder()
            .max_capacity(spec_budget / 3)
            .time_to_live(data_ttl)
            .weigher(|_k: &i64, v: &Arc<Vec<EndpointRecord>>| {
                let entries = v.iter().map(|e| {
                    weight([
                        e.path.len(),
                        e.normalized_path.len(),
                        e.method.len(),
                        e.yaml_content.len(),
                        80,
                    ]) as usize
                });
                weight(entries.chain([24]))
            })
            .build();

        let spec_content_cache = Cache::builder()
            .max_capacity(spec_budget / 3)
            .time_to_live(data_ttl)
            .weigher(|_k: &i64, v: &Arc<String>| weight([v.len(), 40]))
            .build();

        // Report caches (20%)
        let report_cache = Cache::builder()
            .max_capacity(report_budget / 2)
            .time_to_live(data_ttl)
            .weigher(|_k: &String, v: &Arc<DependencyReport>| {
                weight([
                    times(v.unused_endpoints.len(), 120),
                    times(v.missing_endpoints.len(), 150),
                    times(v.dependency_graph.len(), 150),
                    times(v.service_tags.len(), 60),
                    80,
                ])
            })
            .build();

        let services_cache = Cache::builder()
            .max_capacity(report_budget / 2)
            .time_to_live(data_ttl)
            .weigher(|_k: &String, v: &Arc<Vec<ProducerSummary>>| {
                let summaries = v.iter().map(|s| {
                    weight([
                        s.name.len(),
                        times(s.versions.len(), 160),
                        s.icon.as_ref().map_or(0, |i| i.len()),
                        s.domain.as_ref().map_or(0, |d| d.len()),
                        100,
                    ]) as usize
                });
                weight(summaries.chain([24]))
            })
            .build();

        // ID / metadata lookup caches (10%)
        let service_id_cache = Cache::builder()
            .max_capacity(id_budget / 2)
            .time_to_live(data_ttl)
            .weigher(|k: &String, _v: &i64| weight([k.len(), 32]))
            .build();

        let spec_version_cache = Cache::builder()
            .max_capacity(id_budget / 2)
            .time_to_live(data_ttl)
            .weigher(|k: &SpecVersionKey, v: &Arc<SpecVersionMeta>| {
                weight([k.2.len(), v.content_hash.len(), v.provided_by.len(), 160])
            })
            .build();

        // Listing caches (10%)
        let services_list_cache = Cache::builder()
            .max_capacity(list_budget / 2)
            .time_to_live(data_ttl)
            .weigher(|_k: &String, v: &Arc<Vec<String>>| {
                weight(v.iter().flat_map(|s| [s.len(), 24]).chain([24]))
            })
            .build();

        let clients_list_cache = Cache::builder()
            .max_capacity(list_budget / 2)
            .time_to_live(data_ttl)
            .weigher(|_k: &String, v: &Arc<Vec<String>>| {
                weight(v.iter().flat_map(|s| [s.len(), 24]).chain([24]))
            })
            .build();

        // Stored roles are consulted on every authenticated request, which made
        // them the one uncached query on the hot path. Every grant, revocation
        // and membership change through this repository invalidates explicitly,
        // so a revocation still bites immediately; the TTL only bounds how long
        // an edit made directly against the database can go unnoticed.
        let effective_roles_cache = Cache::builder()
            .max_capacity(10_000)
            .time_to_live(std::time::Duration::from_secs(EFFECTIVE_ROLES_TTL_SECS))
            .build();

        // Settings (auth_mode, dev_mode, …) are read by the auth middleware on
        // every request but change only through admin actions. Absent settings
        // are cached too (as None) — the most-read keys are often never set.
        let settings_cache = Cache::builder()
            .max_capacity(1_000)
            .time_to_live(std::time::Duration::from_secs(SETTINGS_TTL_SECS))
            .build();

        // `roles_from_directory` walks all groups and each group's roles on
        // every authenticated request for directory-backed users — an N+1 on
        // the auth path when read from the database. Same contract as the
        // effective-roles cache: writes through this repository invalidate
        // immediately, the TTL bounds writes made elsewhere.
        let groups_list_cache = Cache::builder()
            .max_capacity(10)
            .time_to_live(std::time::Duration::from_secs(EFFECTIVE_ROLES_TTL_SECS))
            .build();

        let group_roles_cache = Cache::builder()
            .max_capacity(10_000)
            .time_to_live(std::time::Duration::from_secs(EFFECTIVE_ROLES_TTL_SECS))
            .build();

        RepoCaches {
            endpoint_cache,
            version_endpoints_cache,
            spec_content_cache,
            report_cache,
            services_cache,
            service_id_cache,
            spec_version_cache,
            services_list_cache,
            clients_list_cache,
            effective_roles_cache,
            settings_cache,
            groups_list_cache,
            group_roles_cache,
        }
    }

    pub async fn cache_stats(&self) -> CacheStats {
        // Run maintenance tasks to get accurate stats
        self.endpoint_cache.run_pending_tasks().await;
        self.version_endpoints_cache.run_pending_tasks().await;
        self.spec_content_cache.run_pending_tasks().await;
        self.report_cache.run_pending_tasks().await;
        self.services_cache.run_pending_tasks().await;
        self.service_id_cache.run_pending_tasks().await;
        self.spec_version_cache.run_pending_tasks().await;
        self.services_list_cache.run_pending_tasks().await;
        self.clients_list_cache.run_pending_tasks().await;
        self.effective_roles_cache.run_pending_tasks().await;
        self.settings_cache.run_pending_tasks().await;
        self.groups_list_cache.run_pending_tasks().await;
        self.group_roles_cache.run_pending_tasks().await;

        let hits = self.hits.load(Ordering::Relaxed);
        let misses = self.misses.load(Ordering::Relaxed);
        let total = hits.saturating_add(misses);
        let hit_rate = if total > 0 {
            hits as f64 / total as f64 * 100.0
        } else {
            0.0
        };
        let limit_mb = self.memory_limit_mb.load(Ordering::Relaxed);

        let estimated_bytes = [
            self.endpoint_cache.weighted_size(),
            self.version_endpoints_cache.weighted_size(),
            self.spec_content_cache.weighted_size(),
            self.report_cache.weighted_size(),
            self.services_cache.weighted_size(),
            self.service_id_cache.weighted_size(),
            self.spec_version_cache.weighted_size(),
            self.services_list_cache.weighted_size(),
            self.clients_list_cache.weighted_size(),
        ]
        .into_iter()
        .fold(0, u64::saturating_add);

        let entry_count = [
            self.endpoint_cache.entry_count(),
            self.version_endpoints_cache.entry_count(),
            self.spec_content_cache.entry_count(),
            self.report_cache.entry_count(),
            self.services_cache.entry_count(),
            self.service_id_cache.entry_count(),
            self.spec_version_cache.entry_count(),
            self.services_list_cache.entry_count(),
            self.clients_list_cache.entry_count(),
        ]
        .into_iter()
        .fold(0, u64::saturating_add);

        CacheStats {
            enabled: limit_mb > 0,
            memory_limit_mb: limit_mb,
            estimated_memory_used_bytes: estimated_bytes,
            entry_count,
            hit_count: hits,
            miss_count: misses,
            hit_rate_percent: hit_rate,
        }
    }

    pub fn rebuild_caches(&self, new_limit_mb: u64) {
        self.memory_limit_mb.store(new_limit_mb, Ordering::Relaxed);
        // Invalidate all existing caches
        self.endpoint_cache.invalidate_all();
        self.version_endpoints_cache.invalidate_all();
        self.spec_content_cache.invalidate_all();
        self.report_cache.invalidate_all();
        self.services_cache.invalidate_all();
        self.service_id_cache.invalidate_all();
        self.spec_version_cache.invalidate_all();
        self.services_list_cache.invalidate_all();
        self.clients_list_cache.invalidate_all();
        self.settings_cache.invalidate_all();
        self.groups_list_cache.invalidate_all();
        self.group_roles_cache.invalidate_all();
        self.hits.store(0, Ordering::Relaxed);
        self.misses.store(0, Ordering::Relaxed);
    }

    pub fn inner(&self) -> &DatabaseRepo {
        &self.inner
    }

    pub fn backend_name(&self) -> &'static str {
        self.inner.backend_name()
    }

    fn is_disabled(&self) -> bool {
        self.memory_limit_mb.load(Ordering::Relaxed) == 0
    }

    fn record_hit(&self) {
        self.hits.fetch_add(1, Ordering::Relaxed);
    }

    fn record_miss(&self) {
        self.misses.fetch_add(1, Ordering::Relaxed);
    }

    /// Clear everything derived from stored spec versions. Moka offers no
    /// partial-key invalidation, so a write to any version-line entry clears
    /// these caches wholesale — correctness over cleverness.
    fn invalidate_spec_caches(&self) {
        self.spec_version_cache.invalidate_all();
        self.version_endpoints_cache.invalidate_all();
        self.endpoint_cache.invalidate_all();
        self.spec_content_cache.invalidate_all();
        self.report_cache.invalidate_all();
    }

    fn invalidate_all_caches(&self) {
        self.invalidate_spec_caches();
        self.service_id_cache.invalidate_all();
        self.services_list_cache.invalidate_all();
        self.services_cache.invalidate_all();
        self.clients_list_cache.invalidate_all();
        self.effective_roles_cache.invalidate_all();
        self.settings_cache.invalidate_all();
        self.groups_list_cache.invalidate_all();
        self.group_roles_cache.invalidate_all();
    }
}

impl SpecRepository for CachedSpecRepository {
    // --- Spec versions: cached reads with write-through invalidation ---

    async fn ping(&self) -> Result<(), RepositoryError> {
        self.inner.ping().await
    }

    async fn upsert_spec_version(
        &self,
        params: UpsertSpecVersion<'_>,
    ) -> Result<i64, RepositoryError> {
        let result = self.inner.upsert_spec_version(params).await;
        if !self.is_disabled() {
            // Invalidate on failure too: a Conflict means another replica moved
            // the row past what this process has cached, and the application
            // layer re-reads to diagnose the refusal — that re-read must see
            // the row as the database refused it, not the stale cached state
            // that made the write look viable.
            self.invalidate_spec_caches();
        }
        result
    }

    async fn rewrite_spec_text(&self, params: RewriteSpecText<'_>) -> Result<(), RepositoryError> {
        let result = self.inner.rewrite_spec_text(params).await;
        if !self.is_disabled() {
            self.invalidate_spec_caches();
        }
        result
    }

    async fn find_spec_version(
        &self,
        service_id: i64,
        api_type: ApiType,
        version: SemVer,
    ) -> Result<Option<SpecVersionMeta>, RepositoryError> {
        let key = (service_id, api_type, version.to_string());
        if !self.is_disabled()
            && let Some(cached) = self.spec_version_cache.get(&key).await
        {
            self.record_hit();
            return Ok(Some((*cached).clone()));
        }
        self.record_miss();
        let result = self
            .inner
            .find_spec_version(service_id, api_type, version)
            .await?;
        if !self.is_disabled()
            && let Some(ref meta) = result
        {
            self.spec_version_cache
                .insert(key, Arc::new(meta.clone()))
                .await;
        }
        Ok(result)
    }

    async fn list_spec_versions(
        &self,
        service_id: i64,
    ) -> Result<Vec<SpecVersionMeta>, RepositoryError> {
        self.inner.list_spec_versions(service_id).await
    }

    async fn list_all_spec_versions(
        &self,
    ) -> Result<Vec<(String, SpecVersionMeta, i64)>, RepositoryError> {
        self.inner.list_all_spec_versions().await
    }

    async fn get_spec_content(
        &self,
        spec_version_id: i64,
    ) -> Result<Option<String>, RepositoryError> {
        if !self.is_disabled()
            && let Some(cached) = self.spec_content_cache.get(&spec_version_id).await
        {
            self.record_hit();
            return Ok(Some((*cached).clone()));
        }
        self.record_miss();
        let result = self.inner.get_spec_content(spec_version_id).await?;
        if !self.is_disabled()
            && let Some(ref content) = result
        {
            self.spec_content_cache
                .insert(spec_version_id, Arc::new(content.clone()))
                .await;
        }
        Ok(result)
    }

    async fn delete_spec_version(&self, spec_version_id: i64) -> Result<bool, RepositoryError> {
        let existed = self.inner.delete_spec_version(spec_version_id).await?;
        if existed && !self.is_disabled() {
            self.invalidate_spec_caches();
        }
        Ok(existed)
    }

    async fn touch_spec_version_required(
        &self,
        spec_version_id: i64,
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .touch_spec_version_required(spec_version_id, now_iso)
            .await?;
        // `find_spec_version` results carry `last_required_at`, and only the
        // row id is known here — not the (service, api_type, version) key — so
        // the whole meta cache goes rather than guessing the entry.
        if !self.is_disabled() {
            self.spec_version_cache.invalidate_all();
        }
        Ok(())
    }

    async fn touch_spec_version_provided(
        &self,
        spec_version_id: i64,
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .touch_spec_version_provided(spec_version_id, now_iso)
            .await?;
        // Same shape as `touch_spec_version_required`: cached metas carry
        // `updated_at`, and only the row id is known here.
        if !self.is_disabled() {
            self.spec_version_cache.invalidate_all();
        }
        Ok(())
    }

    async fn set_version_origin(
        &self,
        spec_version_id: i64,
        origin: &VersionOrigin,
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .set_version_origin(spec_version_id, origin, now_iso)
            .await
    }

    async fn get_version_origin(
        &self,
        spec_version_id: i64,
    ) -> Result<Option<VersionOrigin>, RepositoryError> {
        self.inner.get_version_origin(spec_version_id).await
    }

    async fn list_version_origins(&self) -> Result<BTreeMap<i64, VersionOrigin>, RepositoryError> {
        self.inner.list_version_origins().await
    }

    async fn upsert_version_annotations(
        &self,
        spec_version_id: i64,
        annotations: &[Annotation],
        only_missing: bool,
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .upsert_version_annotations(spec_version_id, annotations, only_missing, now_iso)
            .await
    }

    async fn get_version_annotations(
        &self,
        spec_version_id: i64,
    ) -> Result<Vec<Annotation>, RepositoryError> {
        self.inner.get_version_annotations(spec_version_id).await
    }

    async fn list_version_annotations(
        &self,
    ) -> Result<BTreeMap<i64, Vec<Annotation>>, RepositoryError> {
        self.inner.list_version_annotations().await
    }

    async fn list_product_snapshots(
        &self,
        product_id: i64,
    ) -> Result<Vec<ProductSnapshot>, RepositoryError> {
        self.inner.list_product_snapshots(product_id).await
    }

    async fn save_product_snapshot(
        &self,
        product_id: i64,
        snapshot: &ProductSnapshot,
    ) -> Result<(), RepositoryError> {
        self.inner.save_product_snapshot(product_id, snapshot).await
    }

    async fn rename_product_snapshot(
        &self,
        product_id: i64,
        from: &str,
        to: &str,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .rename_product_snapshot(product_id, from, to)
            .await
    }

    async fn record_require_set(
        &self,
        consumer: &str,
        hash: &str,
        pin: &RequireSetPin,
        now_iso: &str,
    ) -> Result<i64, RepositoryError> {
        self.inner
            .record_require_set(consumer, hash, pin, now_iso)
            .await
    }

    async fn list_require_sets(&self, consumer: &str) -> Result<Vec<RequireSet>, RepositoryError> {
        self.inner.list_require_sets(consumer).await
    }

    async fn upsert_system_annotations(
        &self,
        system: &str,
        annotations: &[Annotation],
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .upsert_system_annotations(system, annotations, now_iso)
            .await?;
        // System annotations ride the report payload with the context.
        if !annotations.is_empty() && !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn get_system_annotations(
        &self,
        system: &str,
    ) -> Result<Vec<Annotation>, RepositoryError> {
        self.inner.get_system_annotations(system).await
    }

    async fn list_system_annotations(
        &self,
    ) -> Result<BTreeMap<String, Vec<Annotation>>, RepositoryError> {
        self.inner.list_system_annotations().await
    }

    async fn retire_system(
        &self,
        name: &str,
        retired_by: &str,
        now_iso: &str,
    ) -> Result<bool, RepositoryError> {
        let changed = self.inner.retire_system(name, retired_by, now_iso).await?;
        if !self.is_disabled() {
            self.invalidate_all_caches();
        }
        Ok(changed)
    }

    async fn unretire_system(&self, name: &str) -> Result<bool, RepositoryError> {
        let changed = self.inner.unretire_system(name).await?;
        if !self.is_disabled() {
            self.invalidate_all_caches();
        }
        Ok(changed)
    }

    async fn list_retired_systems(&self) -> Result<Vec<RetiredSystem>, RepositoryError> {
        self.inner.list_retired_systems().await
    }

    async fn delete_system_annotations(&self, system: &str) -> Result<(), RepositoryError> {
        self.inner.delete_system_annotations(system).await?;
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn touch_spec_version_trunk(
        &self,
        spec_version_id: i64,
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .touch_spec_version_trunk(spec_version_id, now_iso)
            .await?;
        // Cached metas carry `trunk_provided_at`; only the row id is known.
        if !self.is_disabled() {
            self.spec_version_cache.invalidate_all();
        }
        Ok(())
    }

    async fn delete_expired_snapshots(&self, cutoff_iso: &str) -> Result<u64, RepositoryError> {
        let result = self.inner.delete_expired_snapshots(cutoff_iso).await?;
        if result > 0 && !self.is_disabled() {
            self.invalidate_spec_caches();
        }
        Ok(result)
    }

    async fn list_version_dependents(
        &self,
        spec_version_id: i64,
    ) -> Result<Vec<String>, RepositoryError> {
        self.inner.list_version_dependents(spec_version_id).await
    }

    // --- Services and clients ---

    async fn ensure_service(&self, name: &str) -> Result<i64, RepositoryError> {
        let id = self.inner.ensure_service(name).await?;
        if !self.is_disabled() {
            self.service_id_cache.insert(name.to_string(), id).await;
            self.services_list_cache.invalidate_all();
            self.services_cache.invalidate_all();
        }
        Ok(id)
    }

    async fn find_service(&self, name: &str) -> Result<Option<i64>, RepositoryError> {
        if !self.is_disabled()
            && let Some(id) = self.service_id_cache.get(&name.to_string()).await
        {
            self.record_hit();
            return Ok(Some(id));
        }
        self.record_miss();
        let result = self.inner.find_service(name).await?;
        if !self.is_disabled()
            && let Some(id) = result
        {
            self.service_id_cache.insert(name.to_string(), id).await;
        }
        Ok(result)
    }

    async fn get_service_name_by_id(
        &self,
        service_id: i64,
    ) -> Result<Option<String>, RepositoryError> {
        self.inner.get_service_name_by_id(service_id).await
    }

    async fn get_endpoints_for_version(
        &self,
        spec_version_id: i64,
    ) -> Result<Vec<EndpointRecord>, RepositoryError> {
        if !self.is_disabled()
            && let Some(cached) = self.version_endpoints_cache.get(&spec_version_id).await
        {
            self.record_hit();
            return Ok((*cached).clone());
        }
        self.record_miss();
        let result = self
            .inner
            .get_endpoints_for_version(spec_version_id)
            .await?;
        if !self.is_disabled() {
            self.version_endpoints_cache
                .insert(spec_version_id, Arc::new(result.clone()))
                .await;
        }
        Ok(result)
    }

    async fn ensure_client(&self, name: &str) -> Result<i64, RepositoryError> {
        let id = self.inner.ensure_client(name).await?;
        if !self.is_disabled() {
            self.clients_list_cache.invalidate_all();
        }
        Ok(id)
    }

    async fn find_endpoint(
        &self,
        spec_version_id: i64,
        api_type: ApiType,
        path: &str,
        method: &str,
    ) -> Result<Option<(i64, String, bool)>, RepositoryError> {
        // Keyed by the normalized path, so lenient path variants of the same
        // endpoint share one entry — mirroring how the repository matches.
        let key = (
            spec_version_id,
            api_type,
            crate::openapi::normalize_path(path),
            method.to_string(),
        );
        if !self.is_disabled()
            && let Some(cached) = self.endpoint_cache.get(&key).await
        {
            self.record_hit();
            return Ok(Some((cached.0, cached.1.clone(), cached.2)));
        }
        self.record_miss();
        let result = self
            .inner
            .find_endpoint(spec_version_id, api_type, path, method)
            .await?;
        if !self.is_disabled()
            && let Some(ref val) = result
        {
            self.endpoint_cache.insert(key, Arc::new(val.clone())).await;
        }
        Ok(result)
    }

    async fn find_endpoints_bulk(
        &self,
        spec_version_id: i64,
        api_type: ApiType,
        endpoints: &[(String, String)],
    ) -> Result<EndpointMap, RepositoryError> {
        if self.is_disabled() {
            return self
                .inner
                .find_endpoints_bulk(spec_version_id, api_type, endpoints)
                .await;
        }
        // Try cache first for each endpoint
        let mut result = EndpointMap::new();
        let mut misses = Vec::new();
        for (path, method) in endpoints {
            let key = (
                spec_version_id,
                api_type,
                crate::openapi::normalize_path(path),
                method.clone(),
            );
            if let Some(cached) = self.endpoint_cache.get(&key).await {
                self.record_hit();
                result.insert(
                    (path.clone(), method.clone()),
                    (cached.0, cached.1.clone(), cached.2),
                );
            } else {
                misses.push((path.clone(), method.clone()));
            }
        }
        if !misses.is_empty() {
            self.record_miss();
            let db_results = self
                .inner
                .find_endpoints_bulk(spec_version_id, api_type, &misses)
                .await?;
            for ((path, method), val) in &db_results {
                let key = (
                    spec_version_id,
                    api_type,
                    crate::openapi::normalize_path(path),
                    method.clone(),
                );
                self.endpoint_cache.insert(key, Arc::new(val.clone())).await;
            }
            result.extend(db_results);
        }
        Ok(result)
    }

    async fn record_dependency(
        &self,
        params: RecordDependencyParams<'_>,
    ) -> Result<(), RepositoryError> {
        self.inner.record_dependency(params).await?;
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn record_dependencies_bulk(
        &self,
        params: Vec<RecordDependencyParams<'_>>,
        outbox: Vec<NewWebhookEvent>,
    ) -> Result<(), RepositoryError> {
        self.inner.record_dependencies_bulk(params, outbox).await?;
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn list_trunk_pins_at(&self, at: &str) -> Result<Vec<TrunkPinInfo>, RepositoryError> {
        self.inner.list_trunk_pins_at(at).await
    }

    async fn list_graph_changes(
        &self,
        branch_id: Option<i64>,
    ) -> Result<Vec<GraphChange>, RepositoryError> {
        self.inner.list_graph_changes(branch_id).await
    }

    async fn list_branch_memberships_for_service(
        &self,
        service_id: i64,
    ) -> Result<Vec<BranchMembership>, RepositoryError> {
        self.inner
            .list_branch_memberships_for_service(service_id)
            .await
    }

    async fn list_branches_referencing(
        &self,
        service_id: i64,
        api_type: ApiType,
        version: SemVer,
    ) -> Result<Vec<String>, RepositoryError> {
        self.inner
            .list_branches_referencing(service_id, api_type, version)
            .await
    }

    async fn close_expired_trunk_data(
        &self,
        cutoff_iso: &str,
        now_iso: &str,
    ) -> Result<u64, RepositoryError> {
        let closed = self
            .inner
            .close_expired_trunk_data(cutoff_iso, now_iso)
            .await?;
        // Trunk edges ride the report; markers ride version metas.
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
            self.spec_version_cache.invalidate_all();
            self.services_cache.invalidate_all();
        }
        Ok(closed)
    }

    async fn rename_branch(&self, branch_id: i64, new_name: &str) -> Result<(), RepositoryError> {
        self.inner.rename_branch(branch_id, new_name).await
    }

    async fn delete_branch(&self, branch_id: i64) -> Result<(), RepositoryError> {
        self.inner.delete_branch(branch_id).await
    }

    async fn record_branch_pins(
        &self,
        branch_id: i64,
        pins: Vec<RecordTrunkPinParams<'_>>,
    ) -> Result<(), RepositoryError> {
        self.inner.record_branch_pins(branch_id, pins).await
    }

    async fn record_branch_member_version(
        &self,
        branch_id: i64,
        service_id: i64,
        api_type: ApiType,
        version: SemVer,
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .record_branch_member_version(branch_id, service_id, api_type, version, now_iso)
            .await
    }

    async fn record_trunk_pins(
        &self,
        pins: Vec<RecordTrunkPinParams<'_>>,
    ) -> Result<(), RepositoryError> {
        self.inner.record_trunk_pins(pins).await?;
        // Trunk edges ride the report payload, so a pin change stales it.
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn list_current_trunk_pins(&self) -> Result<Vec<TrunkPinInfo>, RepositoryError> {
        self.inner.list_current_trunk_pins().await
    }

    async fn insert_branch(
        &self,
        name: &str,
        created_at: &str,
        created_by: &str,
        source: &str,
        as_of: &str,
        outbox: Vec<NewWebhookEvent>,
    ) -> Result<i64, RepositoryError> {
        self.inner
            .insert_branch(name, created_at, created_by, source, as_of, outbox)
            .await
    }

    async fn find_branch(&self, name: &str) -> Result<Option<BranchInfo>, RepositoryError> {
        self.inner.find_branch(name).await
    }

    async fn list_branches(&self) -> Result<Vec<BranchInfo>, RepositoryError> {
        self.inner.list_branches().await
    }

    async fn copy_trunk_graph_to_branch(
        &self,
        branch_id: i64,
        as_of: &str,
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .copy_trunk_graph_to_branch(branch_id, as_of, now_iso)
            .await
    }

    async fn copy_branch_graph_to_branch(
        &self,
        target_branch_id: i64,
        source_branch_id: i64,
        as_of: &str,
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .copy_branch_graph_to_branch(target_branch_id, source_branch_id, as_of, now_iso)
            .await
    }

    async fn list_branch_pins(
        &self,
        branch_id: i64,
        at: Option<&str>,
    ) -> Result<Vec<TrunkPinInfo>, RepositoryError> {
        self.inner.list_branch_pins(branch_id, at).await
    }

    async fn get_report(&self) -> Result<DependencyReport, RepositoryError> {
        let sentinel = "_all_".to_string();
        if !self.is_disabled()
            && let Some(cached) = self.report_cache.get(&sentinel).await
        {
            self.record_hit();
            return Ok((*cached).clone());
        }
        self.record_miss();
        let result = self.inner.get_report().await?;
        if !self.is_disabled() {
            self.report_cache
                .insert(sentinel, Arc::new(result.clone()))
                .await;
        }
        Ok(result)
    }

    async fn delete_all_services(&self) -> Result<u64, RepositoryError> {
        let result = self.inner.delete_all_services().await?;
        if !self.is_disabled() {
            self.invalidate_all_caches();
        }
        Ok(result)
    }

    async fn delete_all_clients(&self) -> Result<u64, RepositoryError> {
        let result = self.inner.delete_all_clients().await?;
        if !self.is_disabled() {
            self.clients_list_cache.invalidate_all();
            self.report_cache.invalidate_all();
        }
        Ok(result)
    }

    async fn delete_all_non_admin_users(
        &self,
        spare_usernames: &[String],
    ) -> Result<u64, RepositoryError> {
        self.inner.delete_all_non_admin_users(spare_usernames).await
    }

    async fn nuke_database(&self, keep_user_id: Option<i64>) -> Result<(), RepositoryError> {
        self.inner.nuke_database(keep_user_id).await?;
        if !self.is_disabled() {
            self.invalidate_all_caches();
        }
        Ok(())
    }

    async fn delete_producer(&self, name: &str) -> Result<bool, RepositoryError> {
        let result = self.inner.delete_producer(name).await?;
        if !self.is_disabled() {
            self.service_id_cache.invalidate(&name.to_string()).await;
            self.invalidate_spec_caches();
            self.services_list_cache.invalidate_all();
            self.services_cache.invalidate_all();
        }
        Ok(result)
    }

    async fn delete_consumer(&self, name: &str) -> Result<bool, RepositoryError> {
        let result = self.inner.delete_consumer(name).await?;
        if !self.is_disabled() {
            self.clients_list_cache.invalidate_all();
            self.report_cache.invalidate_all();
        }
        Ok(result)
    }

    async fn list_producers(&self) -> Result<Vec<String>, RepositoryError> {
        let sentinel = "_all_".to_string();
        if !self.is_disabled()
            && let Some(cached) = self.services_list_cache.get(&sentinel).await
        {
            self.record_hit();
            return Ok((*cached).clone());
        }
        self.record_miss();
        let result = self.inner.list_producers().await?;
        if !self.is_disabled() {
            self.services_list_cache
                .insert(sentinel, Arc::new(result.clone()))
                .await;
        }
        Ok(result)
    }

    async fn list_producers_detailed(&self) -> Result<Vec<ProducerSummary>, RepositoryError> {
        let sentinel = "_all_".to_string();
        if !self.is_disabled()
            && let Some(cached) = self.services_cache.get(&sentinel).await
        {
            self.record_hit();
            return Ok((*cached).clone());
        }
        self.record_miss();
        let result = self.inner.list_producers_detailed().await?;
        if !self.is_disabled() {
            self.services_cache
                .insert(sentinel, Arc::new(result.clone()))
                .await;
        }
        Ok(result)
    }

    async fn update_producer_metadata(
        &self,
        service_name: &str,
        icon: Option<&str>,
        domain: Option<&str>,
    ) -> Result<(), RepositoryError> {
        self.inner
            .update_producer_metadata(service_name, icon, domain)
            .await?;
        if !self.is_disabled() {
            self.services_cache.invalidate_all();
        }
        Ok(())
    }

    async fn set_producer_external(
        &self,
        service_name: &str,
        external: bool,
    ) -> Result<bool, RepositoryError> {
        let found = self
            .inner
            .set_producer_external(service_name, external)
            .await?;
        if !self.is_disabled() {
            self.services_cache.invalidate_all();
        }
        Ok(found)
    }

    async fn list_consumers(&self) -> Result<Vec<String>, RepositoryError> {
        let sentinel = "_all_".to_string();
        if !self.is_disabled()
            && let Some(cached) = self.clients_list_cache.get(&sentinel).await
        {
            self.record_hit();
            return Ok((*cached).clone());
        }
        self.record_miss();
        let result = self.inner.list_consumers().await?;
        if !self.is_disabled() {
            self.clients_list_cache
                .insert(sentinel, Arc::new(result.clone()))
                .await;
        }
        Ok(result)
    }

    async fn list_consumer_endpoints(
        &self,
        client_name: &str,
    ) -> Result<Vec<ConsumerEndpointInfo>, RepositoryError> {
        self.inner.list_consumer_endpoints(client_name).await
    }

    // --- Non-cached pass-through (auth/session/settings/user) ---

    async fn search_endpoints(
        &self,
        search: &EndpointSearch,
    ) -> Result<Vec<EndpointSearchHit>, RepositoryError> {
        self.inner.search_endpoints(search).await
    }

    async fn user_count(&self) -> Result<i64, RepositoryError> {
        self.inner.user_count().await
    }

    async fn find_user(&self, username: &str) -> Result<Option<User>, RepositoryError> {
        self.inner.find_user(username).await
    }

    async fn create_user(
        &self,
        username: &str,
        password_hash: &str,
        approved: bool,
    ) -> Result<User, RepositoryError> {
        self.inner
            .create_user(username, password_hash, approved)
            .await
    }

    async fn update_password(&self, user_id: i64, new_hash: &str) -> Result<(), RepositoryError> {
        self.inner.update_password(user_id, new_hash).await
    }

    async fn list_users(&self) -> Result<Vec<User>, RepositoryError> {
        self.inner.list_users().await
    }

    async fn approve_user(&self, user_id: i64) -> Result<bool, RepositoryError> {
        self.inner.approve_user(user_id).await
    }

    async fn delete_user(&self, user_id: i64) -> Result<bool, RepositoryError> {
        self.inner.delete_user(user_id).await
    }

    async fn create_session(
        &self,
        user_id: i64,
        expires_at: &str,
    ) -> Result<Session, RepositoryError> {
        self.inner.create_session(user_id, expires_at).await
    }

    async fn create_session_with_token(
        &self,
        user_id: i64,
        token: &str,
        expires_at: &str,
    ) -> Result<Session, RepositoryError> {
        self.inner
            .create_session_with_token(user_id, token, expires_at)
            .await
    }

    async fn validate_session(
        &self,
        token: &str,
    ) -> Result<Option<(User, Session)>, RepositoryError> {
        self.inner.validate_session(token).await
    }

    async fn delete_expired_credentials(&self, now_iso: &str) -> Result<u64, RepositoryError> {
        self.inner.delete_expired_credentials(now_iso).await
    }

    async fn delete_session(&self, token: &str) -> Result<(), RepositoryError> {
        self.inner.delete_session(token).await
    }

    async fn record_user_sign_in(
        &self,
        user_id: i64,
        method: SignInMethod,
    ) -> Result<(), RepositoryError> {
        self.inner.record_user_sign_in(user_id, method).await
    }

    async fn set_display_name(
        &self,
        user_id: i64,
        display_name: Option<&str>,
    ) -> Result<(), RepositoryError> {
        self.inner.set_display_name(user_id, display_name).await
    }

    async fn set_avatar_hash(
        &self,
        user_id: i64,
        avatar_hash: Option<&str>,
    ) -> Result<(), RepositoryError> {
        self.inner.set_avatar_hash(user_id, avatar_hash).await
    }

    async fn set_own_avatar_hash(
        &self,
        user_id: i64,
        own_avatar_hash: Option<&str>,
    ) -> Result<(), RepositoryError> {
        self.inner
            .set_own_avatar_hash(user_id, own_avatar_hash)
            .await
    }

    async fn set_directory_id(
        &self,
        user_id: i64,
        directory_id: &str,
    ) -> Result<(), RepositoryError> {
        self.inner.set_directory_id(user_id, directory_id).await
    }

    async fn find_user_by_directory_id(
        &self,
        directory_id: &str,
    ) -> Result<Option<User>, RepositoryError> {
        self.inner.find_user_by_directory_id(directory_id).await
    }

    async fn rename_user(&self, user_id: i64, username: &str) -> Result<(), RepositoryError> {
        self.inner.rename_user(user_id, username).await
    }

    // Roles and maintainerships move to another account: what was cached for
    // either is stale.
    async fn merge_user_into(&self, from: i64, into: i64) -> Result<(), RepositoryError> {
        self.inner.merge_user_into(from, into).await?;
        if !self.is_disabled() {
            self.effective_roles_cache.invalidate_all();
        }
        Ok(())
    }

    async fn list_user_profiles(&self) -> Result<Vec<UserProfile>, RepositoryError> {
        self.inner.list_user_profiles().await
    }

    async fn get_user_profile(&self, user_id: i64) -> Result<Option<UserProfile>, RepositoryError> {
        self.inner.get_user_profile(user_id).await
    }

    async fn set_session_sign_in(
        &self,
        token: &str,
        method: SignInMethod,
    ) -> Result<(), RepositoryError> {
        self.inner.set_session_sign_in(token, method).await
    }

    async fn session_sign_in(&self, token: &str) -> Result<Option<SignInMethod>, RepositoryError> {
        self.inner.session_sign_in(token).await
    }

    // Settings are read by the auth middleware on every request; cached with
    // write-through invalidation like `effective_stored_roles`, so a change
    // through this repository takes effect immediately and the TTL only bounds
    // staleness for writes made elsewhere (another instance, direct SQL).
    async fn get_setting(&self, key: &str) -> Result<Option<String>, RepositoryError> {
        if !self.is_disabled()
            && let Some(value) = self.settings_cache.get(key).await
        {
            self.record_hit();
            return Ok(value.as_ref().clone());
        }
        self.record_miss();
        let value = self.inner.get_setting(key).await?;
        if !self.is_disabled() {
            self.settings_cache
                .insert(key.to_string(), Arc::new(value.clone()))
                .await;
        }
        Ok(value)
    }

    async fn set_setting(&self, key: &str, value: &str) -> Result<(), RepositoryError> {
        self.inner.set_setting(key, value).await?;
        self.settings_cache.invalidate(key).await;
        Ok(())
    }

    async fn create_api_token(&self, token: NewApiToken<'_>) -> Result<(), RepositoryError> {
        self.inner.create_api_token(token).await
    }

    async fn list_api_tokens(&self, user_id: i64) -> Result<Vec<ApiToken>, RepositoryError> {
        self.inner.list_api_tokens(user_id).await
    }

    async fn delete_api_token(
        &self,
        token_id: &str,
        user_id: i64,
    ) -> Result<bool, RepositoryError> {
        self.inner.delete_api_token(token_id, user_id).await
    }

    async fn validate_api_token(
        &self,
        token_hash: &str,
    ) -> Result<Option<ApiTokenIdentity>, RepositoryError> {
        self.inner.validate_api_token(token_hash).await
    }

    async fn touch_api_token(&self, token_id: &str, used_at: &str) -> Result<(), RepositoryError> {
        self.inner.touch_api_token(token_id, used_at).await
    }

    async fn delete_stale_dependencies(&self, cutoff_iso: &str) -> Result<u64, RepositoryError> {
        let result = self.inner.delete_stale_dependencies(cutoff_iso).await?;
        if result > 0 && !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(result)
    }

    // --- Roles and Groups ---
    //
    // `effective_stored_roles` runs on every authenticated request, so it is
    // cached — with every write below invalidating explicitly, which keeps
    // revocation immediate. The management reads (listing roles, groups,
    // members) stay uncached: they render admin pages, not the hot path.

    async fn grant_user_role(&self, user_id: i64, role: &str) -> Result<(), RepositoryError> {
        self.inner.grant_user_role(user_id, role).await?;
        self.effective_roles_cache.invalidate(&user_id).await;
        Ok(())
    }

    async fn revoke_user_role(&self, user_id: i64, role: &str) -> Result<bool, RepositoryError> {
        let removed = self.inner.revoke_user_role(user_id, role).await?;
        self.effective_roles_cache.invalidate(&user_id).await;
        Ok(removed)
    }

    async fn list_user_roles(&self, user_id: i64) -> Result<Vec<String>, RepositoryError> {
        self.inner.list_user_roles(user_id).await
    }

    async fn effective_stored_roles(&self, user_id: i64) -> Result<Vec<String>, RepositoryError> {
        if !self.is_disabled()
            && let Some(roles) = self.effective_roles_cache.get(&user_id).await
        {
            self.record_hit();
            return Ok(roles.as_ref().clone());
        }
        self.record_miss();
        let roles = self.inner.effective_stored_roles(user_id).await?;
        if !self.is_disabled() {
            self.effective_roles_cache
                .insert(user_id, Arc::new(roles.clone()))
                .await;
        }
        Ok(roles)
    }

    async fn create_group(
        &self,
        name: &str,
        source: GroupSource,
    ) -> Result<Group, RepositoryError> {
        let group = self.inner.create_group(name, source).await?;
        self.groups_list_cache.invalidate(&()).await;
        Ok(group)
    }

    async fn rename_group(&self, group_id: i64, name: &str) -> Result<bool, RepositoryError> {
        let renamed = self.inner.rename_group(group_id, name).await?;
        // Directory roles match groups by *name*, so a rename changes who they
        // apply to just as much as a create or delete does.
        self.groups_list_cache.invalidate(&()).await;
        Ok(renamed)
    }

    async fn delete_group(&self, group_id: i64) -> Result<bool, RepositoryError> {
        let removed = self.inner.delete_group(group_id).await?;
        // Which users held roles through this group is not tracked here, so
        // everyone's entry goes rather than guessing.
        self.effective_roles_cache.invalidate_all();
        self.groups_list_cache.invalidate(&()).await;
        self.group_roles_cache.invalidate(&group_id).await;
        Ok(removed)
    }

    async fn list_groups(&self) -> Result<Vec<Group>, RepositoryError> {
        if !self.is_disabled()
            && let Some(groups) = self.groups_list_cache.get(&()).await
        {
            self.record_hit();
            return Ok(groups.as_ref().clone());
        }
        self.record_miss();
        let groups = self.inner.list_groups().await?;
        if !self.is_disabled() {
            self.groups_list_cache
                .insert((), Arc::new(groups.clone()))
                .await;
        }
        Ok(groups)
    }

    async fn set_group_roles(
        &self,
        group_id: i64,
        roles: &[String],
    ) -> Result<(), RepositoryError> {
        self.inner.set_group_roles(group_id, roles).await?;
        // Affects every member of the group; membership is not tracked here.
        self.effective_roles_cache.invalidate_all();
        self.group_roles_cache.invalidate(&group_id).await;
        Ok(())
    }

    async fn list_group_roles(&self, group_id: i64) -> Result<Vec<String>, RepositoryError> {
        if !self.is_disabled()
            && let Some(roles) = self.group_roles_cache.get(&group_id).await
        {
            self.record_hit();
            return Ok(roles.as_ref().clone());
        }
        self.record_miss();
        let roles = self.inner.list_group_roles(group_id).await?;
        if !self.is_disabled() {
            self.group_roles_cache
                .insert(group_id, Arc::new(roles.clone()))
                .await;
        }
        Ok(roles)
    }

    async fn add_group_member(&self, group_id: i64, user_id: i64) -> Result<(), RepositoryError> {
        self.inner.add_group_member(group_id, user_id).await?;
        self.effective_roles_cache.invalidate(&user_id).await;
        Ok(())
    }

    async fn remove_group_member(
        &self,
        group_id: i64,
        user_id: i64,
    ) -> Result<bool, RepositoryError> {
        let removed = self.inner.remove_group_member(group_id, user_id).await?;
        self.effective_roles_cache.invalidate(&user_id).await;
        Ok(removed)
    }

    async fn list_group_member_ids(&self, group_id: i64) -> Result<Vec<i64>, RepositoryError> {
        self.inner.list_group_member_ids(group_id).await
    }

    // --- Maintainer Scope ---
    //
    // Deliberately uncached, for the same reason as roles: an unassignment must
    // take effect at once, not when a cache entry happens to expire.

    async fn add_user_maintainer(
        &self,
        service_id: i64,
        user_id: i64,
    ) -> Result<(), RepositoryError> {
        self.inner.add_user_maintainer(service_id, user_id).await
    }

    async fn remove_user_maintainer(
        &self,
        service_id: i64,
        user_id: i64,
    ) -> Result<bool, RepositoryError> {
        self.inner.remove_user_maintainer(service_id, user_id).await
    }

    async fn add_group_maintainer(
        &self,
        service_id: i64,
        group_id: i64,
    ) -> Result<(), RepositoryError> {
        self.inner.add_group_maintainer(service_id, group_id).await
    }

    async fn remove_group_maintainer(
        &self,
        service_id: i64,
        group_id: i64,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .remove_group_maintainer(service_id, group_id)
            .await
    }

    async fn list_user_maintainer_ids(&self, service_id: i64) -> Result<Vec<i64>, RepositoryError> {
        self.inner.list_user_maintainer_ids(service_id).await
    }

    async fn list_group_maintainer_ids(
        &self,
        service_id: i64,
    ) -> Result<Vec<i64>, RepositoryError> {
        self.inner.list_group_maintainer_ids(service_id).await
    }

    async fn list_all_user_maintainers(&self) -> Result<Vec<(String, i64)>, RepositoryError> {
        self.inner.list_all_user_maintainers().await
    }

    async fn list_all_group_maintainers(&self) -> Result<Vec<(String, i64)>, RepositoryError> {
        self.inner.list_all_group_maintainers().await
    }

    async fn list_group_maintained_producers(
        &self,
        group_ids: &[i64],
    ) -> Result<Vec<String>, RepositoryError> {
        self.inner.list_group_maintained_producers(group_ids).await
    }

    async fn maintains_producer(
        &self,
        user_id: i64,
        service_id: i64,
    ) -> Result<bool, RepositoryError> {
        self.inner.maintains_producer(user_id, service_id).await
    }

    async fn list_maintained_producers(
        &self,
        user_id: i64,
    ) -> Result<Vec<String>, RepositoryError> {
        self.inner.list_maintained_producers(user_id).await
    }

    // --- Products (#76) ---

    async fn create_product(&self, name: &str, now_iso: &str) -> Result<Product, RepositoryError> {
        self.inner.create_product(name, now_iso).await
    }

    async fn delete_product(&self, product_id: i64) -> Result<bool, RepositoryError> {
        self.inner.delete_product(product_id).await
    }

    async fn list_products(&self) -> Result<Vec<Product>, RepositoryError> {
        self.inner.list_products().await
    }

    async fn find_product(&self, name: &str) -> Result<Option<Product>, RepositoryError> {
        self.inner.find_product(name).await
    }

    async fn add_product_member(
        &self,
        product_id: i64,
        system: &str,
        origin: ProductMemberOrigin,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .add_product_member(product_id, system, origin)
            .await
    }

    async fn remove_product_member(
        &self,
        product_id: i64,
        system: &str,
    ) -> Result<bool, RepositoryError> {
        self.inner.remove_product_member(product_id, system).await
    }

    async fn apply_product_import(
        &self,
        product_id: i64,
        systems: &[String],
    ) -> Result<ProductImportChanges, RepositoryError> {
        self.inner.apply_product_import(product_id, systems).await
    }

    async fn add_product_user_maintainer(
        &self,
        product_id: i64,
        user_id: i64,
    ) -> Result<(), RepositoryError> {
        self.inner
            .add_product_user_maintainer(product_id, user_id)
            .await
    }

    async fn remove_product_user_maintainer(
        &self,
        product_id: i64,
        user_id: i64,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .remove_product_user_maintainer(product_id, user_id)
            .await
    }

    async fn add_product_group_maintainer(
        &self,
        product_id: i64,
        group_id: i64,
    ) -> Result<(), RepositoryError> {
        self.inner
            .add_product_group_maintainer(product_id, group_id)
            .await
    }

    async fn remove_product_group_maintainer(
        &self,
        product_id: i64,
        group_id: i64,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .remove_product_group_maintainer(product_id, group_id)
            .await
    }

    async fn list_product_user_maintainer_ids(
        &self,
        product_id: i64,
    ) -> Result<Vec<i64>, RepositoryError> {
        self.inner
            .list_product_user_maintainer_ids(product_id)
            .await
    }

    async fn list_product_group_maintainer_ids(
        &self,
        product_id: i64,
    ) -> Result<Vec<i64>, RepositoryError> {
        self.inner
            .list_product_group_maintainer_ids(product_id)
            .await
    }

    async fn maintains_product(
        &self,
        user_id: i64,
        product_id: i64,
    ) -> Result<bool, RepositoryError> {
        self.inner.maintains_product(user_id, product_id).await
    }

    async fn list_maintained_products(&self, user_id: i64) -> Result<Vec<String>, RepositoryError> {
        self.inner.list_maintained_products(user_id).await
    }

    async fn list_group_maintained_products(
        &self,
        group_ids: &[i64],
    ) -> Result<Vec<String>, RepositoryError> {
        self.inner.list_group_maintained_products(group_ids).await
    }

    // --- Service Tags ---

    async fn add_service_tags(
        &self,
        service_id: i64,
        tags: &[String],
    ) -> Result<(), RepositoryError> {
        self.inner.add_service_tags(service_id, tags).await?;
        // Tags ride along inside the dependency report.
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn remove_service_tag(&self, service_id: i64, tag: &str) -> Result<(), RepositoryError> {
        self.inner.remove_service_tag(service_id, tag).await?;
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn drop_consumer_dependencies(
        &self,
        drop: DropConsumerDependencies<'_>,
    ) -> Result<u64, RepositoryError> {
        let n = self.inner.drop_consumer_dependencies(drop).await?;
        // Dev and trunk edges both ride the report payload.
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(n)
    }

    async fn close_trunk_pins_for_service_api(
        &self,
        service_id: i64,
        api_type: ApiType,
        now_iso: &str,
    ) -> Result<u64, RepositoryError> {
        let n = self
            .inner
            .close_trunk_pins_for_service_api(service_id, api_type, now_iso)
            .await?;
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(n)
    }

    async fn get_all_service_tags(
        &self,
    ) -> Result<std::collections::HashMap<String, Vec<String>>, RepositoryError> {
        self.inner.get_all_service_tags().await
    }

    // --- Audit Logs ---

    async fn insert_audit_log(
        &self,
        username: &str,
        log: NewAuditLog<'_>,
    ) -> Result<(), RepositoryError> {
        self.inner.insert_audit_log(username, log).await
    }

    async fn get_audit_logs(
        &self,
        filter: AuditLogFilter,
    ) -> Result<Vec<AuditLogEntry>, RepositoryError> {
        self.inner.get_audit_logs(filter).await
    }

    async fn get_recent_audit_logs(
        &self,
        limit: u32,
    ) -> Result<Vec<AuditLogEntry>, RepositoryError> {
        self.inner.get_recent_audit_logs(limit).await
    }

    // --- User Favorites ---

    async fn get_user_favorites(
        &self,
        user_id: i64,
        item_type: &str,
    ) -> Result<Vec<String>, RepositoryError> {
        self.inner.get_user_favorites(user_id, item_type).await
    }

    async fn add_user_favorite(
        &self,
        user_id: i64,
        item_type: &str,
        item_name: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .add_user_favorite(user_id, item_type, item_name)
            .await
    }

    async fn remove_user_favorite(
        &self,
        user_id: i64,
        item_type: &str,
        item_name: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .remove_user_favorite(user_id, item_type, item_name)
            .await
    }

    // --- AsyncAPI Channel Message Contracts ---

    async fn get_channel_message_contract(
        &self,
        channel: &str,
        message_name: &str,
    ) -> Result<Option<ChannelMessageContract>, RepositoryError> {
        self.inner
            .get_channel_message_contract(channel, message_name)
            .await
    }

    async fn upsert_channel_message_contract(
        &self,
        contract: &ChannelMessageContract,
    ) -> Result<(), RepositoryError> {
        self.inner.upsert_channel_message_contract(contract).await
    }

    async fn delete_channel_message_contract(
        &self,
        channel: &str,
        message_name: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .delete_channel_message_contract(channel, message_name)
            .await
    }

    async fn list_channel_message_contracts(
        &self,
    ) -> Result<Vec<ChannelMessageContract>, RepositoryError> {
        self.inner.list_channel_message_contracts().await
    }

    async fn reconcile_harvested_subscriptions(
        &self,
        client_id: i64,
        client_name: &str,
        trunk: bool,
        subs: &[HarvestedSubInput],
        now_iso: &str,
    ) -> Result<(), RepositoryError> {
        self.inner
            .reconcile_harvested_subscriptions(client_id, client_name, trunk, subs, now_iso)
            .await?;
        // Harvested consumer edges ride the report payload, so a change stales it.
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn list_current_harvested_subscriptions(
        &self,
    ) -> Result<Vec<HarvestedSubscription>, RepositoryError> {
        self.inner.list_current_harvested_subscriptions().await
    }

    async fn reconcile_periphery(
        &self,
        system: &str,
        trunk: bool,
        branch: Option<i64>,
        resources: &[String],
        now_iso: &str,
        outbox: Vec<NewWebhookEvent>,
    ) -> Result<bool, RepositoryError> {
        let changed = self
            .inner
            .reconcile_periphery(system, trunk, branch, resources, now_iso, outbox)
            .await?;
        // Periphery edges ride the report payload, so a change stales it.
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(changed)
    }

    async fn upsert_system_context(
        &self,
        system: &str,
        context: &SystemContext,
        now_iso: &str,
    ) -> Result<bool, RepositoryError> {
        let changed = self
            .inner
            .upsert_system_context(system, context, now_iso)
            .await?;
        // The context rides the report payload (#48), so a change stales it.
        if changed && !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(changed)
    }

    async fn get_system_context(
        &self,
        system: &str,
    ) -> Result<Option<SystemContext>, RepositoryError> {
        self.inner.get_system_context(system).await
    }

    async fn list_system_contexts(
        &self,
    ) -> Result<BTreeMap<String, SystemContext>, RepositoryError> {
        self.inner.list_system_contexts().await
    }

    async fn upsert_branch_system_context(
        &self,
        branch_id: i64,
        system: &str,
        context: &SystemContext,
        now_iso: &str,
    ) -> Result<bool, RepositoryError> {
        let changed = self
            .inner
            .upsert_branch_system_context(branch_id, system, context, now_iso)
            .await?;
        if changed && !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(changed)
    }

    async fn list_branch_system_contexts(
        &self,
        branch_id: i64,
    ) -> Result<BTreeMap<String, SystemContext>, RepositoryError> {
        self.inner.list_branch_system_contexts(branch_id).await
    }

    async fn delete_system_context(&self, system: &str) -> Result<(), RepositoryError> {
        self.inner.delete_system_context(system).await?;
        if !self.is_disabled() {
            self.report_cache.invalidate_all();
        }
        Ok(())
    }

    async fn list_periphery(
        &self,
        track: PeripheryTrack,
        at: Option<&str>,
    ) -> Result<Vec<PeripheralDependency>, RepositoryError> {
        self.inner.list_periphery(track, at).await
    }

    async fn list_member_versions(
        &self,
        track: MemberTrack,
        at: Option<&str>,
    ) -> Result<Vec<MemberVersion>, RepositoryError> {
        self.inner.list_member_versions(track, at).await
    }

    // --- Webhooks (#47): never cached — the worker and the hook pages must
    // see every write at once, and none of this is on a hot path.

    async fn insert_webhook_events(
        &self,
        events: &[NewWebhookEvent],
    ) -> Result<(), RepositoryError> {
        self.inner.insert_webhook_events(events).await
    }

    async fn list_current_consumers_of(
        &self,
        service_id: i64,
    ) -> Result<Vec<String>, RepositoryError> {
        self.inner.list_current_consumers_of(service_id).await
    }

    async fn create_webhook(&self, hook: NewWebhook<'_>) -> Result<i64, RepositoryError> {
        self.inner.create_webhook(hook).await
    }

    async fn list_webhooks(
        &self,
        scope: Option<&WebhookScope>,
    ) -> Result<Vec<Webhook>, RepositoryError> {
        self.inner.list_webhooks(scope).await
    }

    async fn get_webhook(&self, id: i64) -> Result<Option<Webhook>, RepositoryError> {
        self.inner.get_webhook(id).await
    }

    async fn update_webhook(&self, id: i64, patch: &WebhookPatch) -> Result<bool, RepositoryError> {
        self.inner.update_webhook(id, patch).await
    }

    async fn rotate_webhook_secret(
        &self,
        id: i64,
        secret: &str,
        secret_hint: &str,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .rotate_webhook_secret(id, secret, secret_hint)
            .await
    }

    async fn delete_webhook(&self, id: i64) -> Result<bool, RepositoryError> {
        self.inner.delete_webhook(id).await
    }

    async fn list_webhook_deliveries(
        &self,
        hook_id: i64,
        limit: u32,
    ) -> Result<Vec<WebhookDelivery>, RepositoryError> {
        self.inner.list_webhook_deliveries(hook_id, limit).await
    }

    async fn get_webhook_delivery(
        &self,
        delivery_id: i64,
    ) -> Result<Option<WebhookDelivery>, RepositoryError> {
        self.inner.get_webhook_delivery(delivery_id).await
    }

    async fn reset_webhook_delivery(
        &self,
        delivery_id: i64,
        now_iso: &str,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .reset_webhook_delivery(delivery_id, now_iso)
            .await
    }

    async fn claim_due_webhook_deliveries(
        &self,
        now_iso: &str,
        lease_until_iso: &str,
        limit: u32,
    ) -> Result<Vec<DueWebhookDelivery>, RepositoryError> {
        self.inner
            .claim_due_webhook_deliveries(now_iso, lease_until_iso, limit)
            .await
    }

    async fn record_webhook_attempt(
        &self,
        delivery_id: i64,
        now_iso: &str,
        outcome: &WebhookAttemptOutcome,
        lease_until_iso: &str,
    ) -> Result<bool, RepositoryError> {
        self.inner
            .record_webhook_attempt(delivery_id, now_iso, outcome, lease_until_iso)
            .await
    }

    async fn count_pending_webhook_deliveries(&self) -> Result<u64, RepositoryError> {
        self.inner.count_pending_webhook_deliveries().await
    }

    async fn delete_old_webhook_data(&self, cutoff_iso: &str) -> Result<u64, RepositoryError> {
        self.inner.delete_old_webhook_data(cutoff_iso).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::database::DatabaseRepo;
    use crate::infrastructure::sqlite_repository::SqliteSpecRepository;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn setup_cached_repo(memory_mb: u64) -> CachedSpecRepository {
        let pool = SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let repo = SqliteSpecRepository::new(pool);
        repo.run_migrations().await.unwrap();
        CachedSpecRepository::new(DatabaseRepo::Sqlite(repo), memory_mb)
    }

    fn endpoint(path: &str, method: &str, yaml: &str) -> EndpointRecord {
        EndpointRecord {
            id: None,
            api_type: ApiType::OpenApi,
            path: path.to_string(),
            normalized_path: crate::openapi::normalize_path(path),
            method: method.to_string(),
            yaml_content: yaml.to_string(),
            deprecated: false,
        }
    }

    async fn provide(
        repo: &CachedSpecRepository,
        service_id: i64,
        version: &str,
        content_hash: &str,
        endpoints: Vec<EndpointRecord>,
    ) -> i64 {
        repo.upsert_spec_version(UpsertSpecVersion {
            outbox: Vec::new(),
            service_id,
            api_type: ApiType::OpenApi,
            version: version.parse().unwrap(),
            stability: Stability::Snapshot,
            content: "spec-content",
            content_hash,
            provided_by: "tester",
            expected_prior_hash: None,
            now_iso: "2026-01-01T00:00:00Z",
            endpoints,
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn test_cache_miss_then_hit_find_service() {
        let repo = setup_cached_repo(256).await;
        let id = repo.ensure_service("test-svc").await.unwrap();
        let found = repo.find_service("test-svc").await.unwrap();
        assert_eq!(found, Some(id));
        let stats = repo.cache_stats().await;
        assert!(stats.hit_count > 0, "Expected cache hits");
    }

    #[tokio::test]
    async fn test_cache_invalidation_on_delete_producer() {
        let repo = setup_cached_repo(256).await;
        let _id = repo.ensure_service("svc").await.unwrap();
        let found = repo.find_service("svc").await.unwrap();
        assert!(found.is_some());
        repo.delete_producer("svc").await.unwrap();
        let found = repo.find_service("svc").await.unwrap();
        assert_eq!(found, None);
    }

    // Group and group-role writes must be visible to the next read immediately
    // — directory-derived authorisation reads these per request, so a stale
    // answer here would be a stale permission.
    #[tokio::test]
    async fn test_group_writes_invalidate_cached_reads() {
        let repo = setup_cached_repo(256).await;

        assert!(repo.list_groups().await.unwrap().is_empty());
        let group = repo
            .create_group("admins", GroupSource::Ldap)
            .await
            .unwrap();
        let listed = repo.list_groups().await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "admins");

        assert!(repo.list_group_roles(group.id).await.unwrap().is_empty());
        repo.set_group_roles(group.id, &["admin".to_string()])
            .await
            .unwrap();
        assert_eq!(
            repo.list_group_roles(group.id).await.unwrap(),
            vec!["admin".to_string()]
        );

        repo.rename_group(group.id, "operators").await.unwrap();
        assert_eq!(repo.list_groups().await.unwrap()[0].name, "operators");

        repo.delete_group(group.id).await.unwrap();
        assert!(repo.list_groups().await.unwrap().is_empty());
        assert!(repo.list_group_roles(group.id).await.unwrap().is_empty());
    }

    // A set_setting must be visible to the next get_setting immediately —
    // write-through invalidation, not TTL expiry, is what keeps an auth-mode
    // change effective on the instance that made it.
    #[tokio::test]
    async fn test_setting_write_invalidates_cached_read() {
        let repo = setup_cached_repo(256).await;

        // Absent setting: cached as None, and served from cache on re-read.
        assert_eq!(repo.get_setting("unseeded_key").await.unwrap(), None);
        let misses_before = repo.cache_stats().await.miss_count;
        assert_eq!(repo.get_setting("unseeded_key").await.unwrap(), None);
        assert_eq!(
            repo.cache_stats().await.miss_count,
            misses_before,
            "second read of an absent setting must be a cache hit"
        );

        repo.set_setting("unseeded_key", "local").await.unwrap();
        assert_eq!(
            repo.get_setting("unseeded_key").await.unwrap(),
            Some("local".to_string())
        );

        repo.set_setting("unseeded_key", "ldap").await.unwrap();
        assert_eq!(
            repo.get_setting("unseeded_key").await.unwrap(),
            Some("ldap".to_string())
        );
    }

    #[tokio::test]
    async fn test_cache_disabled_zero_mb() {
        let repo = setup_cached_repo(0).await;
        assert!(repo.is_disabled());
        let _id = repo.ensure_service("svc").await.unwrap();
        let found = repo.find_service("svc").await.unwrap();
        assert!(found.is_some());
        let stats = repo.cache_stats().await;
        assert!(!stats.enabled);
        assert_eq!(stats.entry_count, 0);
    }

    #[tokio::test]
    async fn test_cache_stats_hit_miss_counters() {
        let repo = setup_cached_repo(256).await;
        let stats = repo.cache_stats().await;
        assert_eq!(stats.hit_count, 0);
        assert_eq!(stats.miss_count, 0);

        // ensure_service populates service_id_cache
        repo.ensure_service("svc").await.unwrap();
        // find_service should be a cache hit
        repo.find_service("svc").await.unwrap();
        let stats = repo.cache_stats().await;
        assert!(stats.hit_count >= 1);
    }

    #[tokio::test]
    async fn test_rebuild_caches_resets_counters() {
        let repo = setup_cached_repo(256).await;
        repo.ensure_service("svc").await.unwrap();
        repo.find_service("svc").await.unwrap();
        assert!(repo.cache_stats().await.hit_count > 0);

        repo.rebuild_caches(256);
        let stats = repo.cache_stats().await;
        assert_eq!(stats.hit_count, 0);
        assert_eq!(stats.miss_count, 0);
    }

    #[tokio::test]
    async fn rewrite_spec_text_invalidates_cached_reads() {
        let repo = setup_cached_repo(256).await;
        let sid = repo.ensure_service("svc").await.unwrap();
        let version: SemVer = "1.0.0".parse().unwrap();
        let id = provide(
            &repo,
            sid,
            "1.0.0",
            "hash-1",
            vec![endpoint("/a", "GET", "a\r\n")],
        )
        .await;
        // Populate the caches.
        repo.find_spec_version(sid, ApiType::OpenApi, version)
            .await
            .unwrap();
        let endpoint_id = repo.get_endpoints_for_version(id).await.unwrap()[0]
            .id
            .unwrap();

        repo.rewrite_spec_text(RewriteSpecText {
            spec_version_id: id,
            content: "normalized",
            content_hash: "hash-2",
            endpoint_texts: &[(endpoint_id, "a\n".to_string())],
        })
        .await
        .unwrap();

        let meta = repo
            .find_spec_version(sid, ApiType::OpenApi, version)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(meta.content_hash, "hash-2");
        assert_eq!(
            repo.get_spec_content(id).await.unwrap().as_deref(),
            Some("normalized")
        );
        assert_eq!(
            repo.get_endpoints_for_version(id).await.unwrap()[0].yaml_content,
            "a\n"
        );
    }

    #[tokio::test]
    async fn find_spec_version_cached_and_invalidated_on_upsert() {
        let repo = setup_cached_repo(256).await;
        let sid = repo.ensure_service("svc").await.unwrap();
        let version: SemVer = "1.0.0".parse().unwrap();
        provide(&repo, sid, "1.0.0", "hash-1", vec![]).await;

        // First read populates the cache, the second is served from it.
        let meta = repo
            .find_spec_version(sid, ApiType::OpenApi, version)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(meta.content_hash, "hash-1");
        let misses_before = repo.cache_stats().await.miss_count;
        let meta = repo
            .find_spec_version(sid, ApiType::OpenApi, version)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(meta.content_hash, "hash-1");
        assert_eq!(
            repo.cache_stats().await.miss_count,
            misses_before,
            "the second read must come from the cache"
        );

        // A snapshot overwrite must be visible immediately.
        provide(&repo, sid, "1.0.0", "hash-2", vec![]).await;
        let meta = repo
            .find_spec_version(sid, ApiType::OpenApi, version)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(meta.content_hash, "hash-2");
    }

    #[tokio::test]
    async fn get_endpoints_for_version_cached_and_replaced_on_upsert() {
        let repo = setup_cached_repo(256).await;
        let sid = repo.ensure_service("svc").await.unwrap();
        let vid = provide(
            &repo,
            sid,
            "1.0.0",
            "hash-1",
            vec![endpoint("/users/{id}", "GET", "yaml-1")],
        )
        .await;

        let eps = repo.get_endpoints_for_version(vid).await.unwrap();
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].yaml_content, "yaml-1");
        let misses_before = repo.cache_stats().await.miss_count;
        let eps = repo.get_endpoints_for_version(vid).await.unwrap();
        assert_eq!(eps.len(), 1);
        assert_eq!(repo.cache_stats().await.miss_count, misses_before);

        // Overwriting the version replaces the endpoint set wholesale.
        let vid_again = provide(
            &repo,
            sid,
            "1.0.0",
            "hash-2",
            vec![
                endpoint("/users/{id}", "GET", "yaml-2"),
                endpoint("/orders", "POST", "yaml-3"),
            ],
        )
        .await;
        assert_eq!(vid_again, vid, "overwrite keeps the row's identity");
        let eps = repo.get_endpoints_for_version(vid).await.unwrap();
        assert_eq!(eps.len(), 2);
    }

    #[tokio::test]
    async fn find_endpoint_cached_across_lenient_path_variants() {
        let repo = setup_cached_repo(256).await;
        let sid = repo.ensure_service("svc").await.unwrap();
        let vid = provide(
            &repo,
            sid,
            "1.0.0",
            "hash-1",
            vec![endpoint("/users/{id}", "GET", "yaml-1")],
        )
        .await;

        let found = repo
            .find_endpoint(vid, ApiType::OpenApi, "/users/{userId}", "GET")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.1, "yaml-1");

        // A differently named path parameter shares the normalized cache key.
        let misses_before = repo.cache_stats().await.miss_count;
        let found = repo
            .find_endpoint(vid, ApiType::OpenApi, "/users/{anything}", "GET")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.1, "yaml-1");
        assert_eq!(
            repo.cache_stats().await.miss_count,
            misses_before,
            "lenient path variants must share one cache entry"
        );

        // Removing the endpoint via an overwrite must be visible immediately.
        provide(&repo, sid, "1.0.0", "hash-2", vec![]).await;
        let found = repo
            .find_endpoint(vid, ApiType::OpenApi, "/users/{id}", "GET")
            .await
            .unwrap();
        assert_eq!(found, None);
    }

    #[tokio::test]
    async fn get_spec_content_cached_and_gone_after_delete() {
        let repo = setup_cached_repo(256).await;
        let sid = repo.ensure_service("svc").await.unwrap();
        let vid = provide(&repo, sid, "1.0.0", "hash-1", vec![]).await;

        let content = repo.get_spec_content(vid).await.unwrap();
        assert_eq!(content.as_deref(), Some("spec-content"));
        let misses_before = repo.cache_stats().await.miss_count;
        let content = repo.get_spec_content(vid).await.unwrap();
        assert_eq!(content.as_deref(), Some("spec-content"));
        assert_eq!(repo.cache_stats().await.miss_count, misses_before);

        assert!(repo.delete_spec_version(vid).await.unwrap());
        let content = repo.get_spec_content(vid).await.unwrap();
        assert_eq!(content, None);
    }

    #[tokio::test]
    async fn touch_spec_version_required_invalidates_cached_meta() {
        let repo = setup_cached_repo(256).await;
        let sid = repo.ensure_service("svc").await.unwrap();
        let version: SemVer = "1.0.0".parse().unwrap();
        let vid = provide(&repo, sid, "1.0.0", "hash-1", vec![]).await;

        // Warm the cache with a never-required entry.
        let meta = repo
            .find_spec_version(sid, ApiType::OpenApi, version)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(meta.last_required_at, None);

        repo.touch_spec_version_required(vid, "2026-02-02T00:00:00Z")
            .await
            .unwrap();
        let meta = repo
            .find_spec_version(sid, ApiType::OpenApi, version)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            meta.last_required_at.as_deref(),
            Some("2026-02-02T00:00:00Z"),
            "a require must be visible despite the warm cache"
        );
    }

    #[tokio::test]
    async fn test_list_producers_cached() {
        let repo = setup_cached_repo(256).await;
        repo.ensure_service("svc-a").await.unwrap();
        repo.ensure_service("svc-b").await.unwrap();

        // First call populates cache
        let services = repo.list_producers().await.unwrap();
        assert_eq!(services.len(), 2);
        let miss_count = repo.cache_stats().await.miss_count;

        // Second call should hit cache
        let services = repo.list_producers().await.unwrap();
        assert_eq!(services.len(), 2);
        assert_eq!(repo.cache_stats().await.miss_count, miss_count);
    }

    /// The cache must never delay a revocation: every write path invalidates,
    /// so the answer after a change is correct immediately, not after the TTL.
    #[tokio::test]
    async fn effective_roles_cache_reflects_writes_immediately() {
        let repo = setup_cached_repo(256).await;
        let user = repo.create_user("alice", "hash", true).await.unwrap();

        // Warm the cache, then prove a second read is served from it.
        repo.grant_user_role(user.id, "viewer").await.unwrap();
        assert_eq!(
            repo.effective_stored_roles(user.id).await.unwrap(),
            vec!["viewer".to_string()]
        );
        let misses_before = repo.cache_stats().await.miss_count;
        assert_eq!(
            repo.effective_stored_roles(user.id).await.unwrap(),
            vec!["viewer".to_string()]
        );
        assert_eq!(
            repo.cache_stats().await.miss_count,
            misses_before,
            "the second read must come from the cache"
        );

        // Revocation bites immediately despite the warm cache.
        repo.revoke_user_role(user.id, "viewer").await.unwrap();
        assert!(
            repo.effective_stored_roles(user.id)
                .await
                .unwrap()
                .is_empty(),
            "a revoked role must disappear at once, not after the TTL"
        );
    }

    #[tokio::test]
    async fn effective_roles_cache_tracks_group_membership() {
        let repo = setup_cached_repo(256).await;
        let user = repo.create_user("bob", "hash", true).await.unwrap();
        let group = repo
            .create_group("platform", crate::domain::models::GroupSource::Native)
            .await
            .unwrap();
        repo.set_group_roles(group.id, &["admin".to_string()])
            .await
            .unwrap();

        // Warm with the empty answer, then join the group.
        assert!(
            repo.effective_stored_roles(user.id)
                .await
                .unwrap()
                .is_empty()
        );
        repo.add_group_member(group.id, user.id).await.unwrap();
        assert_eq!(
            repo.effective_stored_roles(user.id).await.unwrap(),
            vec!["admin".to_string()],
            "joining a group must grant its roles immediately"
        );

        // Changing the group's roles reaches every member immediately.
        repo.set_group_roles(group.id, &["viewer".to_string()])
            .await
            .unwrap();
        assert_eq!(
            repo.effective_stored_roles(user.id).await.unwrap(),
            vec!["viewer".to_string()]
        );

        // Leaving the group, likewise.
        repo.remove_group_member(group.id, user.id).await.unwrap();
        assert!(
            repo.effective_stored_roles(user.id)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn effective_roles_cache_tracks_group_deletion() {
        let repo = setup_cached_repo(256).await;
        let user = repo.create_user("carol", "hash", true).await.unwrap();
        let group = repo
            .create_group("temp", crate::domain::models::GroupSource::Native)
            .await
            .unwrap();
        repo.set_group_roles(group.id, &["viewer".to_string()])
            .await
            .unwrap();
        repo.add_group_member(group.id, user.id).await.unwrap();
        assert_eq!(
            repo.effective_stored_roles(user.id).await.unwrap(),
            vec!["viewer".to_string()]
        );

        repo.delete_group(group.id).await.unwrap();
        assert!(
            repo.effective_stored_roles(user.id)
                .await
                .unwrap()
                .is_empty(),
            "deleting the group must strip its roles from members immediately"
        );
    }

    /// With caching disabled entirely, every read goes to the database.
    #[tokio::test]
    async fn effective_roles_bypass_when_cache_disabled() {
        let repo = setup_cached_repo(0).await;
        let user = repo.create_user("dave", "hash", true).await.unwrap();
        repo.grant_user_role(user.id, "viewer").await.unwrap();
        assert_eq!(
            repo.effective_stored_roles(user.id).await.unwrap(),
            vec!["viewer".to_string()]
        );
    }
}
