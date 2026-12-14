//! Retire system (san-1075): an administrator retires a dead system by name,
//! both its roles, instead of deleting it (a sanshain-branch may still name
//! it, and the release record must stay).
//!
//! A retired system answers the calls that change nothing as before and
//! refuses every change of its API or its graph with `409` under the rule
//! [`SYSTEM_RETIRED`]. Removals stay allowed: retiring an API type and
//! dropping a dependency. A live Consumer that requires a retired Producer is
//! served and recorded, with a warning.

use crate::domain::models::{AppError, RetiredSystem};
use crate::domain::ports::SpecRepository;
use tracing::instrument;

use super::now_iso;

/// The rule a refused change of a retired system names.
pub const SYSTEM_RETIRED: &str = "system_retired";

/// Why a change by the retired system `name` is refused.
pub fn system_retired_message(name: &str) -> String {
    format!(
        "'{name}' is retired: calls that change nothing are answered, every change is refused. An administrator can un-retire it."
    )
}

/// The refusal of a change by the retired system `name`.
pub fn system_retired_error(name: &str) -> AppError {
    AppError::RuleConflict {
        message: system_retired_message(name),
        rule: SYSTEM_RETIRED,
    }
}

/// The warning a live Consumer gets when it requires the retired `producer`.
pub fn retired_producer_warning(producer: &str) -> String {
    format!("'{producer}' is retired: move off it, it receives no new versions")
}

/// Retire the system `name` (a Producer, a Consumer or both). Closes its own
/// trunk pins and its trunk member versions; branches keep it as recorded.
/// `NotFound` for a name that is neither. Answers whether it was not retired
/// before.
#[instrument(skip_all, fields(system = %name))]
pub async fn retire_system(
    repo: &impl SpecRepository,
    name: &str,
    retired_by: &str,
) -> Result<bool, AppError> {
    if !super::catalog_service::participants(repo)
        .await?
        .iter()
        .any(|p| p == name)
    {
        return Err(AppError::NotFound(format!(
            "no system '{name}': it is neither a Producer nor a Consumer"
        )));
    }
    Ok(repo.retire_system(name, retired_by, &now_iso()).await?)
}

/// Un-retire the system `name`. Its trunk pins and marks come back with its
/// next trunk build. `NotFound` when it is not retired.
#[instrument(skip_all, fields(system = %name))]
pub async fn unretire_system(repo: &impl SpecRepository, name: &str) -> Result<(), AppError> {
    if repo.unretire_system(name).await? {
        Ok(())
    } else {
        Err(AppError::NotFound(format!("'{name}' is not retired")))
    }
}

/// Every retired system, by name.
pub async fn list_retired_systems(
    repo: &impl SpecRepository,
) -> Result<Vec<RetiredSystem>, AppError> {
    Ok(repo.list_retired_systems().await?)
}

/// Whether the system `name` is retired.
pub async fn is_system_retired(repo: &impl SpecRepository, name: &str) -> Result<bool, AppError> {
    Ok(repo
        .list_retired_systems()
        .await?
        .iter()
        .any(|r| r.name == name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::mock_repo::MockRepo;

    #[tokio::test]
    async fn a_known_system_is_retired_once_and_unretired() {
        let repo = MockRepo::new();
        repo.ensure_client("legacy").await.unwrap();
        assert!(retire_system(&repo, "legacy", "root").await.unwrap());
        assert!(!retire_system(&repo, "legacy", "root").await.unwrap());
        assert!(is_system_retired(&repo, "legacy").await.unwrap());
        let listed = list_retired_systems(&repo).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "legacy");
        assert_eq!(listed[0].retired_by, "root");
        unretire_system(&repo, "legacy").await.unwrap();
        assert!(!is_system_retired(&repo, "legacy").await.unwrap());
        assert!(matches!(
            unretire_system(&repo, "legacy").await,
            Err(AppError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn an_unknown_name_cannot_be_retired() {
        let repo = MockRepo::new();
        assert!(matches!(
            retire_system(&repo, "ghost", "root").await,
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn the_refusal_names_the_rule_and_the_system() {
        match system_retired_error("legacy") {
            AppError::RuleConflict { message, rule } => {
                assert_eq!(rule, "system_retired");
                assert!(message.contains("'legacy' is retired"), "{message}");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(retired_producer_warning("old").contains("'old' is retired"));
    }
}
