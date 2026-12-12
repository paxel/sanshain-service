//! The row shape every pin-set query selects, and its one mapping into the
//! domain's [`TrunkPinInfo`] — shared by the SQLite and Postgres repositories.

use crate::domain::models::{GraphChange, GraphChangeSubject, SemVer, TrunkPinInfo};
use crate::domain::ports::RepositoryError;

/// `(client, service, api_type, major, minor, patch, path, normalized_path,
/// method, valid_from, last_required_at)` — generic over the integer width because
/// SQLite decodes INTEGER as `i64` while Postgres decodes INT4 as `i32`.
pub(crate) type PinRow<I> = (
    String,
    String,
    String,
    I,
    I,
    I,
    String,
    String,
    String,
    String,
    String,
);

/// `dangling` starts `false`: whether a pin's version still exists is decided
/// in the application layer (`mark_dangling`), never by the row itself.
pub(crate) fn pin_row_to_info<I: Into<i64>>(
    row: PinRow<I>,
) -> Result<TrunkPinInfo, RepositoryError> {
    let (
        client,
        service,
        api_type,
        major,
        minor,
        patch,
        path,
        normalized_path,
        method,
        valid_from,
        last_required_at,
    ) = row;
    let (major, minor, patch): (i64, i64, i64) = (major.into(), minor.into(), patch.into());
    Ok(TrunkPinInfo {
        client,
        service,
        api_type: api_type.parse().map_err(RepositoryError::Internal)?,
        version: SemVer::new(major as u32, minor as u32, patch as u32),
        path,
        normalized_path,
        method,
        valid_from,
        last_required_at,
        dangling: false,
    })
}

/// `(at, kind, opened, a, b, major, minor, patch)` — one event of a graph's
/// stores as the timeline query selects it (san-1067). `kind` is `pin` (`a`
/// the Consumer, `b` the Producer), `member` (`a` the Producer) or `resource`
/// (`a` the system, `b` the resource); `opened` is 1 or 0.
pub(crate) type GraphChangeRow<I> = (String, String, I, String, String, I, I, I);

pub(crate) fn graph_change_from_row<I: Into<i64>>(
    row: GraphChangeRow<I>,
) -> Result<GraphChange, RepositoryError> {
    let (at, kind, opened, a, b, major, minor, patch) = row;
    let (major, minor, patch): (i64, i64, i64) = (major.into(), minor.into(), patch.into());
    let version = SemVer::new(major as u32, minor as u32, patch as u32);
    let subject = match kind.as_str() {
        "pin" => GraphChangeSubject::Pin {
            consumer: a,
            producer: b,
            version,
        },
        "member" => GraphChangeSubject::Member {
            producer: a,
            version,
        },
        "resource" => GraphChangeSubject::Resource {
            system: a,
            resource: b,
        },
        other => {
            return Err(RepositoryError::Internal(format!(
                "unknown graph change kind '{other}'"
            )));
        }
    };
    Ok(GraphChange {
        at,
        opened: opened.into() != 0,
        subject,
    })
}

/// How a periphery set (#46) is addressed in `peripheral_dependencies`: the
/// `track` column and the `branch_id` the open-row index compares as
/// `COALESCE(branch_id, 0)`.
pub(crate) fn periphery_track_key(
    track: crate::domain::models::PeripheryTrack,
) -> (&'static str, Option<i64>) {
    use crate::domain::models::PeripheryTrack;
    match track {
        PeripheryTrack::Dev => ("dev", None),
        PeripheryTrack::Trunk => ("trunk", None),
        PeripheryTrack::Branch(id) => ("branch", Some(id)),
    }
}

/// `(system_name, owner_kind, owner_name, description, source_location,
/// links_json, tags_json)` — one `system_context` row (#48, ADR-0010),
/// shared by both engines.
pub(crate) type SystemContextRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
);

/// A `system_context` row into the domain's [`SystemContext`] and its name.
pub(crate) fn system_context_from_row(
    row: SystemContextRow,
) -> Result<(String, crate::domain::models::SystemContext), RepositoryError> {
    use crate::domain::models::{SystemContext, SystemOwner};
    let (system, owner_kind, owner_name, description, source_location, links_json, tags_json) = row;
    let links = serde_json::from_str(&links_json).map_err(|e| {
        RepositoryError::Internal(format!("links of system '{system}' are not JSON: {e}"))
    })?;
    let tags = serde_json::from_str(&tags_json).map_err(|e| {
        RepositoryError::Internal(format!("tags of system '{system}' are not JSON: {e}"))
    })?;
    let owner = match (owner_kind, owner_name) {
        (Some(kind), Some(name)) => Some(SystemOwner { kind, name }),
        _ => None,
    };
    Ok((
        system,
        SystemContext {
            owner,
            description,
            source_location,
            links,
            tags,
        },
    ))
}

/// `(spec_version_id, build_url, change_url, tickets_json, note, trunk_build,
/// git_branch, git_target_branch)` — one `spec_version_origin` row, shared by
/// both engines.
pub(crate) type VersionOriginRow = (
    i64,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
);

/// A `spec_version_origin` row into the domain's [`VersionOrigin`] and its id.
pub(crate) fn version_origin_from_row(
    row: VersionOriginRow,
) -> Result<(i64, crate::domain::models::VersionOrigin), RepositoryError> {
    let (id, build_url, change_url, tickets_json, note, trunk_build, git_branch, git_target_branch) =
        row;
    let tickets = serde_json::from_str(&tickets_json).map_err(|e| {
        RepositoryError::Internal(format!("tickets of version {id} are not JSON: {e}"))
    })?;
    Ok((
        id,
        crate::domain::models::VersionOrigin {
            build_url,
            change_url,
            tickets,
            note,
            trunk_build,
            git_branch,
            git_target_branch,
            branch_reading: None,
        },
    ))
}

/// The `tickets_json` column value of an origin.
pub(crate) fn tickets_json(
    origin: &crate::domain::models::VersionOrigin,
) -> Result<String, RepositoryError> {
    serde_json::to_string(&origin.tickets).map_err(|e| RepositoryError::Internal(e.to_string()))
}

/// The `tags_json` column value of a context.
pub(crate) fn tags_json(
    context: &crate::domain::models::SystemContext,
) -> Result<String, RepositoryError> {
    serde_json::to_string(&context.tags).map_err(|e| RepositoryError::Internal(e.to_string()))
}

/// The `links_json` column value of a context.
pub(crate) fn links_json(
    context: &crate::domain::models::SystemContext,
) -> Result<String, RepositoryError> {
    serde_json::to_string(&context.links).map_err(|e| RepositoryError::Internal(e.to_string()))
}

/// `(number, first_seen_at, producer, api_type, version)` — one require set
/// LEFT JOINed with one of its Pins (san-1032), shared by both engines.
pub(crate) type RequireSetRow = (i64, String, Option<String>, Option<String>, Option<String>);

/// Rows ordered by number into require sets, each with its Pins.
pub(crate) fn require_sets_from_rows(
    rows: Vec<RequireSetRow>,
) -> Result<Vec<crate::domain::models::RequireSet>, RepositoryError> {
    use crate::domain::models::{ApiType, RequireSet, RequireSetPin, SemVer};
    use std::str::FromStr;
    let mut sets: Vec<RequireSet> = Vec::new();
    for (number, first_seen_at, producer, api_type, version) in rows {
        if sets.last().is_none_or(|s| s.number != number) {
            sets.push(RequireSet {
                number,
                first_seen_at,
                pins: Vec::new(),
            });
        }
        if let (Some(producer), Some(api_type), Some(version), Some(set)) =
            (producer, api_type, version, sets.last_mut())
        {
            let version = SemVer::from_str(&version).map_err(|e| {
                RepositoryError::Internal(format!("require set pin version '{version}': {e}"))
            })?;
            set.pins.push(RequireSetPin {
                producer,
                api_type: ApiType::from_str(&api_type).unwrap_or_default(),
                version,
            });
        }
    }
    Ok(sets)
}

/// One Product snapshot row LEFT JOINed with one of its members (san-1033):
/// `(id, chart_version, content_hash, sales_name, sales_name_override, scope,
/// scope_override, pushed_at, pushed_by, member, member_chart_version)`.
pub(crate) type ProductSnapshotRow = (
    i64,
    String,
    String,
    Option<String>,
    bool,
    String,
    bool,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Rows ordered by snapshot id and member position into snapshots.
pub(crate) fn product_snapshots_from_rows(
    rows: Vec<ProductSnapshotRow>,
) -> Vec<crate::domain::models::ProductSnapshot> {
    use crate::domain::models::{ProductSnapshot, ProductSnapshotMember};
    let mut out: Vec<(i64, ProductSnapshot)> = Vec::new();
    for (
        id,
        chart_version,
        content_hash,
        sales_name,
        sales_name_override,
        scope,
        scope_override,
        pushed_at,
        pushed_by,
        member,
        member_version,
    ) in rows
    {
        if out.last().is_none_or(|(last, _)| *last != id) {
            out.push((
                id,
                ProductSnapshot {
                    chart_version,
                    content_hash,
                    sales_name,
                    sales_name_override,
                    scope,
                    scope_override,
                    pushed_at,
                    pushed_by,
                    members: Vec::new(),
                },
            ));
        }
        if let (Some(system), Some((_, snapshot))) = (member, out.last_mut()) {
            snapshot.members.push(ProductSnapshotMember {
                system,
                chart_version: member_version,
            });
        }
    }
    out.into_iter().map(|(_, s)| s).collect()
}
