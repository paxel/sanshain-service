//! The compatibility report (san-1061, `POST /compatibility-report`): what a
//! provide would say about a document, with every change that breaks a
//! Consumer of the GA it is compared against, and why the proposal is the
//! number it is. A dry run: nothing is stored, audited or sent.

use super::provide_service::{ProvideVerdict, review_provide};
use super::spec_service::{extract_spec_version, normalize_spec_text, parse_spec_endpoints};
use super::version_rules::{
    classify_change, compatibility_breaks, diff_endpoints, ga_baseline_for, highest_ga_in_major,
};
use crate::domain::models::{
    ApiType, AppError, CompatBreak, Impact, SemVer, SpecVersionMeta, Stability,
};
use crate::domain::ports::SpecRepository;
use crate::openapi::{EndpointProposal, endpoint_version_proposals};
use serde::Serialize;

/// What a compatibility report is asked about.
pub struct CompatibilityRequest<'a> {
    pub producer: &'a str,
    pub api_type: ApiType,
    pub content: &'a str,
    /// The stability the provide would declare.
    pub stability: Stability,
    /// The user snapshot ownership is checked for; `None` has no owner.
    pub reviewer: Option<&'a str>,
}

/// The GA a report compares against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReportBaseline {
    pub version: SemVer,
    pub stability: Stability,
}

/// The answer of `POST /compatibility-report`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompatibilityReport {
    pub producername: String,
    pub api_type: ApiType,
    pub version: SemVer,
    pub stability: Stability,
    /// Whether the provide would pass the version rules.
    pub accepted: bool,
    /// The refusing rule, as the 409 names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<&'static str>,
    /// The 409's message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposed_version: Option<SemVer>,
    /// The GA the breaks are listed against; `None` when the line has none
    /// to compare with.
    pub baseline: Option<ReportBaseline>,
    /// The level of the change against the baseline: `major` breaks,
    /// `minor` adds, `patch` keeps the shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub impact: Option<Impact>,
    /// Why the answer is what it is, in one paragraph.
    pub explanation: String,
    /// Every change that breaks a Consumer of the baseline, sorted.
    pub breaks: Vec<CompatBreak>,
    /// OpenAPI only, on a refused provide with breaks (san-1062): per broken
    /// operation, how to keep it and put the change on a new path.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<EndpointProposal>,
}

/// The GA a report compares against: after `immutable_ga` and
/// `snapshot_on_ga` the one the provide reads the level against (the highest
/// GA of the major), otherwise the GA the mislabel check compares with: the
/// highest GA below the version, or with patch lines its nearest GA ancestor
/// (san-1072).
fn report_baseline(
    line: &[SpecVersionMeta],
    version: SemVer,
    rule: Option<&str>,
    patch_lines: bool,
) -> Option<SpecVersionMeta> {
    match rule {
        Some("immutable_ga" | "snapshot_on_ga") => highest_ga_in_major(line, version),
        _ => ga_baseline_for(line, version, patch_lines),
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The explanation paragraph of a report.
fn explain(
    version: SemVer,
    rule: Option<&str>,
    proposed: Option<SemVer>,
    baseline: Option<SemVer>,
    impact: Option<Impact>,
    breaks: usize,
) -> String {
    let proposed = proposed.map(|p| p.to_string()).unwrap_or_default();
    let level = match (baseline, impact) {
        (Some(ga), Some(Impact::Major)) => format!(
            "Against GA {ga} the change is breaking ({} below), so the proposal is a new major: {proposed}.",
            count(breaks, "change breaks", "changes break")
        ),
        (Some(ga), Some(Impact::Minor)) => format!(
            "Against GA {ga} the change is additive: it adds endpoints, fields or responses and breaks nothing, so the proposal is the next minor: {proposed}."
        ),
        (Some(ga), Some(_)) => format!(
            "Against GA {ga} no endpoint, field or type changed, so the proposal is the next minor: {proposed}. Sanshain never proposes a patch."
        ),
        _ => format!("The proposal is {proposed}."),
    };
    match rule {
        Some("immutable_ga") => {
            format!("Version {version} is GA, and a GA's content never changes. {level}")
        }
        Some("snapshot_on_ga") => format!(
            "Version {version} is GA, and a released number never carries a snapshot again. {level}"
        ),
        Some("breaking_without_major") => {
            let ga = baseline.map(|b| b.to_string()).unwrap_or_default();
            format!(
                "{} Consumers of GA {ga}, but {version} keeps its major {}. Publish as {proposed}, or undo the changes below so {version} stays compatible.",
                count(breaks, "change breaks", "changes break"),
                version.major
            )
        }
        Some("snapshot_owned") => format!(
            "Version {version} is a snapshot another user provided; only they may change it. Publish as {proposed}."
        ),
        Some(_) => {
            "A message contract another Producer registered refuses this document; see the message."
                .to_string()
        }
        None => match baseline {
            Some(ga) if breaks > 0 && version.major > ga.major => format!(
                "Version {version} raises the major above GA {ga}, so the {} below are allowed.",
                count(breaks, "breaking change", "breaking changes")
            ),
            // Accepted in the same major with breaks: only a re-provide of
            // the stored bytes, a no-op that no rule is asked about.
            Some(ga) if breaks > 0 => format!(
                "Version {version} is stored with these bytes already, so the provide is a no-op and no rule is checked; against GA {ga} the {} below would break.",
                count(breaks, "change", "changes")
            ),
            Some(ga) => format!("No change breaks a Consumer of GA {ga}."),
            None => format!("There is no GA below {version} to compare against."),
        },
    }
}

/// Report on a document against its Producer's stored line. Stores nothing.
pub async fn compatibility_report(
    repo: &impl SpecRepository,
    request: CompatibilityRequest<'_>,
) -> Result<CompatibilityReport, AppError> {
    let api_type = request.api_type;
    let content = normalize_spec_text(request.content).into_owned();
    let (version, endpoints) = {
        let content = content.clone();
        let producer = request.producer.to_string();
        super::run_cpu_bound(move || {
            let version = extract_spec_version(api_type, &content)?;
            let endpoints = parse_spec_endpoints(api_type, &content, &producer)?;
            Ok((version, endpoints))
        })
        .await?
    };

    let line: Vec<SpecVersionMeta> = match repo.find_service(request.producer).await? {
        Some(sid) => repo
            .list_spec_versions(sid)
            .await?
            .into_iter()
            .filter(|v| v.api_type == api_type)
            .collect(),
        None => Vec::new(),
    };

    let verdict = review_provide(
        repo,
        request.producer,
        api_type,
        request.content,
        request.stability,
        request.reviewer,
    )
    .await?;
    let (accepted, rule, message, proposed) = match verdict {
        ProvideVerdict::Accepted(_) => (true, None, None, None),
        ProvideVerdict::Rejected {
            rule,
            message,
            proposed,
        } => (false, Some(rule), Some(message), proposed),
    };

    let refused = rule.is_some();
    // A GA without stored content is not compared, as on a provide.
    let patch_lines = super::spec_service::patch_lines_enabled(repo).await?;
    let mut baseline = report_baseline(&line, version, rule, patch_lines);
    let ga_content = match &baseline {
        Some(ga) => repo.get_spec_content(ga.id).await?,
        None => None,
    };
    if ga_content.is_none() {
        baseline = None;
    }
    let (impact, breaks, proposals, unreadable) = match (&baseline, ga_content) {
        (Some(ga), Some(ga_content)) => {
            let inserts =
                diff_endpoints(&repo.get_endpoints_for_version(ga.id).await?, &endpoints).inserts;
            let new_content = content.clone();
            super::run_cpu_bound(move || {
                let impact = classify_change(api_type, &ga_content, &new_content, inserts);
                // A GA that does not parse is what the provide reports as
                // the reason, so it is named here, not answered as a failure.
                let mut breaks = match compatibility_breaks(api_type, &ga_content, &new_content) {
                    Ok(breaks) => breaks,
                    Err(reason) => return Ok((Some(impact), Vec::new(), Vec::new(), Some(reason))),
                };
                breaks.sort();
                breaks.dedup();
                let proposals = if api_type == ApiType::OpenApi && refused && !breaks.is_empty() {
                    endpoint_version_proposals(&ga_content, &new_content, &breaks)
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                Ok((Some(impact), breaks, proposals, None))
            })
            .await?
        }
        _ => (None, Vec::new(), Vec::new(), None),
    };

    let mut explanation = explain(
        version,
        rule,
        proposed,
        baseline.as_ref().map(|b| b.version),
        impact,
        breaks.len(),
    );
    if let (Some(reason), Some(ga)) = (&unreadable, &baseline) {
        explanation.push_str(&format!(
            " GA {} could not be compared: {reason}",
            ga.version
        ));
    }
    if !proposals.is_empty() {
        explanation.push_str(&format!(
            " Or keep the {} as the GA has {} and put each change on a new path: see proposals.",
            count(proposals.len(), "broken operation", "broken operations"),
            if proposals.len() == 1 { "it" } else { "them" }
        ));
    }
    Ok(CompatibilityReport {
        producername: request.producer.to_string(),
        api_type,
        version,
        stability: request.stability,
        accepted,
        rule,
        message,
        proposed_version: proposed,
        baseline: baseline.map(|b| ReportBaseline {
            version: b.version,
            stability: b.stability,
        }),
        impact,
        explanation,
        breaks,
        proposals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> SemVer {
        s.parse().unwrap()
    }

    #[test]
    fn an_immutable_ga_explains_why_the_proposal_is_a_minor() {
        let text = explain(
            v("1.2.0"),
            Some("immutable_ga"),
            Some(v("1.3.0")),
            Some(v("1.2.0")),
            Some(Impact::Minor),
            0,
        );
        assert_eq!(
            text,
            "Version 1.2.0 is GA, and a GA's content never changes. Against GA 1.2.0 the change is additive: it adds endpoints, fields or responses and breaks nothing, so the proposal is the next minor: 1.3.0."
        );
    }

    #[test]
    fn an_immutable_ga_explains_why_the_proposal_is_a_major() {
        let text = explain(
            v("1.2.0"),
            Some("immutable_ga"),
            Some(v("2.0.0")),
            Some(v("1.2.0")),
            Some(Impact::Major),
            2,
        );
        assert!(
            text.ends_with(
                "Against GA 1.2.0 the change is breaking (2 changes break below), so the proposal is a new major: 2.0.0."
            ),
            "{text}"
        );
    }

    #[test]
    fn a_shape_preserving_change_still_gets_a_minor() {
        let text = explain(
            v("1.2.0"),
            Some("immutable_ga"),
            Some(v("1.3.0")),
            Some(v("1.2.0")),
            Some(Impact::Patch),
            0,
        );
        assert!(text.contains("never proposes a patch"), "{text}");
    }

    #[test]
    fn a_breaking_snapshot_names_the_ga_and_the_count() {
        let text = explain(
            v("1.1.0"),
            Some("breaking_without_major"),
            Some(v("2.0.0")),
            Some(v("1.0.0")),
            Some(Impact::Major),
            1,
        );
        assert_eq!(
            text,
            "1 change breaks Consumers of GA 1.0.0, but 1.1.0 keeps its major 1. Publish as 2.0.0, or undo the changes below so 1.1.0 stays compatible."
        );
    }

    #[test]
    fn an_accepted_document_says_what_it_was_compared_with() {
        assert_eq!(
            explain(
                v("2.0.0"),
                None,
                None,
                Some(v("1.0.0")),
                Some(Impact::Major),
                3
            ),
            "Version 2.0.0 raises the major above GA 1.0.0, so the 3 breaking changes below are allowed."
        );
        assert_eq!(
            explain(
                v("1.1.0"),
                None,
                None,
                Some(v("1.0.0")),
                Some(Impact::Minor),
                0
            ),
            "No change breaks a Consumer of GA 1.0.0."
        );
        assert_eq!(
            explain(v("1.0.0"), None, None, None, None, 0),
            "There is no GA below 1.0.0 to compare against."
        );
    }

    #[test]
    fn every_other_rule_has_its_own_sentence() {
        let on_ga = explain(
            v("1.0.0"),
            Some("snapshot_on_ga"),
            Some(v("1.1.0")),
            Some(v("1.0.0")),
            Some(Impact::Patch),
            0,
        );
        assert!(
            on_ga.starts_with(
                "Version 1.0.0 is GA, and a released number never carries a snapshot again."
            ),
            "{on_ga}"
        );
        assert_eq!(
            explain(
                v("1.1.0"),
                Some("snapshot_owned"),
                Some(v("1.2.0")),
                None,
                None,
                0
            ),
            "Version 1.1.0 is a snapshot another user provided; only they may change it. Publish as 1.2.0."
        );
        assert!(
            explain(
                v("1.1.0"),
                Some("message_contract_conflict"),
                None,
                None,
                None,
                0
            )
            .contains("message contract")
        );
    }

    #[test]
    fn an_accepted_re_provide_in_the_same_major_is_named_a_no_op() {
        assert_eq!(
            explain(
                v("1.1.0"),
                None,
                None,
                Some(v("1.0.0")),
                Some(Impact::Major),
                2
            ),
            "Version 1.1.0 is stored with these bytes already, so the provide is a no-op and no rule is checked; against GA 1.0.0 the 2 changes below would break."
        );
    }

    #[test]
    fn the_baseline_follows_the_rule() {
        let meta = |id: i64, version: &str, stability: Stability| SpecVersionMeta {
            id,
            service_id: 1,
            api_type: ApiType::OpenApi,
            version: v(version),
            stability,
            content_hash: String::new(),
            provided_by: String::new(),
            created_at: String::new(),
            updated_at: String::new(),
            last_required_at: None,
            trunk_provided_at: None,
        };
        let line = vec![
            meta(1, "1.0.0", Stability::Ga),
            meta(2, "1.2.0", Stability::Ga),
            meta(3, "1.3.0", Stability::Snapshot),
        ];
        // The level of a refused GA is read against the newest GA of the major.
        let level = report_baseline(&line, v("1.0.0"), Some("immutable_ga"), false);
        assert_eq!(level.map(|b| b.id), Some(2));
        // Otherwise against the GA below.
        let below = report_baseline(&line, v("1.3.0"), Some("breaking_without_major"), false);
        assert_eq!(below.map(|b| b.id), Some(2));
        let below = report_baseline(&line, v("1.1.0"), None, false);
        assert_eq!(below.map(|b| b.id), Some(1));
        assert!(report_baseline(&line, v("1.0.0"), None, false).is_none());
    }
}
