//! Reading a Helm umbrella `Chart.yaml` (#76, ADR-0011): the system names
//! its `dependencies` stand for — each dependency's `alias`, else its
//! `name` — and, for a Product snapshot (san-1033), the chart's own
//! `version`, each dependency's `version` as written (a range stays a range)
//! and the sales name in the annotation `sanshain/sales-name`. With the
//! release's values (san-1047) a dependency counts only when Helm would
//! deploy it: its `condition`, else its `tags`, decide as in Helm. Everything
//! else (repositories, import-values) is ignored; which names are Sanshain
//! systems is decided by the caller.

use serde::Deserialize;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ChartError {
    #[error("Chart.yaml is not valid YAML: {0}")]
    InvalidYaml(String),
    #[error(
        "Chart.yaml lists no dependencies - paste the umbrella chart whose dependencies are the Product's systems"
    )]
    NoDependencies,
    #[error("dependency {0} of Chart.yaml has neither a name nor an alias")]
    UnnamedDependency(usize),
    #[error("the values yaml is not valid YAML: {0}")]
    InvalidValues(String),
}

#[derive(Deserialize)]
struct Chart {
    #[serde(default)]
    version: Option<serde_json::Value>,
    #[serde(default)]
    annotations: Option<std::collections::BTreeMap<String, serde_json::Value>>,
    #[serde(default)]
    dependencies: Option<Vec<Dependency>>,
}

/// The annotation of an umbrella chart that names the release for sales.
pub const SALES_NAME_ANNOTATION: &str = "sanshain/sales-name";

/// One dependency of an umbrella chart: the system name and the chart
/// version the umbrella asks for, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartMember {
    pub name: String,
    pub version: Option<String>,
}

/// What a Product snapshot reads from an umbrella chart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartRelease {
    /// The chart's own `version`, the Product version.
    pub version: Option<String>,
    /// The `sanshain/sales-name` annotation.
    pub sales_name: Option<String>,
    /// The dependencies in the chart's order without repeated names.
    pub members: Vec<ChartMember>,
}

/// A scalar as text: YAML reads `version: 1.4` as a number.
fn scalar_text(value: Option<&serde_json::Value>) -> Option<String> {
    match value? {
        serde_json::Value::String(s) => present(Some(s)).map(str::to_string),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

#[derive(Deserialize)]
struct Dependency {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    alias: Option<String>,
    #[serde(default)]
    version: Option<serde_json::Value>,
    #[serde(default)]
    condition: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

impl Dependency {
    /// Whether Helm deploys this dependency with `values`: `tags` disable it
    /// when one of them is set false and none true; a `condition` path (the
    /// first of its comma-separated paths that holds a boolean) overrides
    /// the tags. Without either it is enabled.
    fn enabled(&self, values: &serde_json::Value) -> bool {
        let mut enabled = true;
        if let Some(tags) = &self.tags {
            let set: Vec<bool> = tags
                .iter()
                .filter_map(|tag| values.get("tags")?.get(tag.trim())?.as_bool())
                .collect();
            if !set.is_empty() && !set.contains(&true) {
                enabled = false;
            }
        }
        if let Some(condition) = &self.condition {
            let decided = condition
                .split(',')
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .find_map(|path| {
                    path.split('.')
                        .try_fold(values, |node, key| node.get(key))?
                        .as_bool()
                });
            if let Some(decided) = decided {
                enabled = decided;
            }
        }
        enabled
    }
}

/// The values a release is installed with; blank is none.
fn read_values(values_yaml: Option<&str>) -> Result<serde_json::Value, ChartError> {
    match values_yaml.filter(|v| !v.trim().is_empty()) {
        None => Ok(serde_json::Value::Null),
        Some(text) => {
            let values: Option<serde_json::Value> =
                crate::yaml::from_str(text).map_err(ChartError::InvalidValues)?;
            Ok(values.unwrap_or(serde_json::Value::Null))
        }
    }
}

/// A trimmed, non-blank value.
fn present(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

/// The system names of a chart's dependencies that `values` enable, in the
/// chart's order without repeats: a dependency's `alias` when it has one,
/// else its `name`.
pub fn dependency_names(
    chart_yaml: &str,
    values_yaml: Option<&str>,
) -> Result<Vec<String>, ChartError> {
    Ok(read_chart(chart_yaml, values_yaml)?
        .members
        .into_iter()
        .map(|m| m.name)
        .collect())
}

/// The chart's version, sales name and the members `values` enable, with
/// their chart versions. Without values every dependency is a member.
pub fn read_chart(chart_yaml: &str, values_yaml: Option<&str>) -> Result<ChartRelease, ChartError> {
    let chart: Chart = crate::yaml::from_str(chart_yaml).map_err(ChartError::InvalidYaml)?;
    let values = read_values(values_yaml)?;
    let dependencies = chart.dependencies.unwrap_or_default();
    if dependencies.is_empty() {
        return Err(ChartError::NoDependencies);
    }
    let mut members: Vec<ChartMember> = Vec::with_capacity(dependencies.len());
    for (index, dependency) in dependencies.iter().enumerate() {
        let name = present(dependency.alias.as_deref())
            .or_else(|| present(dependency.name.as_deref()))
            .ok_or(ChartError::UnnamedDependency(index.saturating_add(1)))?;
        if dependency.enabled(&values) && !members.iter().any(|m| m.name == name) {
            members.push(ChartMember {
                name: name.to_string(),
                version: scalar_text(dependency.version.as_ref()),
            });
        }
    }
    Ok(ChartRelease {
        version: scalar_text(chart.version.as_ref()),
        sales_name: scalar_text(
            chart
                .annotations
                .as_ref()
                .and_then(|a| a.get(SALES_NAME_ANNOTATION)),
        ),
        members,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alias_wins_over_the_name_and_repeats_collapse() {
        let chart = r#"
apiVersion: v2
name: shop
version: 1.4.0
dependencies:
  - name: orders-chart
    alias: orders
    version: 2.1.0
    repository: oci://charts.example.test
  - name: billing
    version: 1.0.0
  - name: redis
    alias: "  "
  - name: billing
"#;
        assert_eq!(
            dependency_names(chart, None).unwrap(),
            ["orders", "billing", "redis"]
        );
    }

    #[test]
    fn the_release_reads_versions_and_the_sales_name() {
        let chart = r#"
apiVersion: v2
name: shop
version: 1.3.0
annotations:
  sanshain/sales-name: "Bulbao ]|[ - alpha"
dependencies:
  - name: orders-chart
    alias: orders
    version: "~2.1.0"
  - name: billing
    version: 1.4
  - name: redis
"#;
        let release = read_chart(chart, None).unwrap();
        assert_eq!(release.version.as_deref(), Some("1.3.0"));
        assert_eq!(release.sales_name.as_deref(), Some("Bulbao ]|[ - alpha"));
        assert_eq!(
            release.members,
            vec![
                ChartMember {
                    name: "orders".to_string(),
                    version: Some("~2.1.0".to_string())
                },
                ChartMember {
                    name: "billing".to_string(),
                    version: Some("1.4".to_string())
                },
                ChartMember {
                    name: "redis".to_string(),
                    version: None
                },
            ]
        );
        let bare = read_chart("dependencies:\n  - name: a\n", None).unwrap();
        assert_eq!(bare.version, None);
        assert_eq!(bare.sales_name, None);
    }

    #[test]
    fn a_chart_without_dependencies_is_refused() {
        assert_eq!(
            dependency_names("apiVersion: v2\nname: shop\n", None),
            Err(ChartError::NoDependencies)
        );
        assert_eq!(
            dependency_names("name: shop\ndependencies: []\n", None),
            Err(ChartError::NoDependencies)
        );
    }

    #[test]
    fn malformed_yaml_and_unnamed_dependencies_are_refused() {
        assert!(matches!(
            dependency_names("dependencies: [unclosed", None),
            Err(ChartError::InvalidYaml(_))
        ));
        assert!(matches!(
            dependency_names("dependencies: nope", None),
            Err(ChartError::InvalidYaml(_))
        ));
        assert_eq!(
            dependency_names("dependencies:\n  - name: a\n  - version: 1.0.0\n", None),
            Err(ChartError::UnnamedDependency(2))
        );
    }

    const UMBRELLA: &str = r#"
apiVersion: v2
name: shop
dependencies:
  - name: orders
    condition: orders.enabled
  - name: billing
    condition: billing.enabled,global.billing.enabled
    tags: [payments]
  - name: invoices
    tags: [payments, backoffice]
  - name: search
    tags: [search]
  - name: web
"#;

    fn names(values: &str) -> Vec<String> {
        dependency_names(UMBRELLA, Some(values)).unwrap()
    }

    #[test]
    fn without_values_every_dependency_is_a_member() {
        assert_eq!(
            dependency_names(UMBRELLA, None).unwrap(),
            ["orders", "billing", "invoices", "search", "web"]
        );
        assert_eq!(
            names("  \n"),
            ["orders", "billing", "invoices", "search", "web"]
        );
    }

    #[test]
    fn a_condition_switches_a_dependency_off_and_wins_over_its_tags() {
        assert_eq!(
            names("orders:\n  enabled: false\n"),
            ["billing", "invoices", "search", "web"]
        );
        // The payments tag is off, but billing's condition turns it on.
        assert_eq!(
            names("tags:\n  payments: false\nbilling:\n  enabled: true\n"),
            ["orders", "billing", "search", "web"]
        );
        // The first path that holds a boolean decides; a string is no answer.
        assert_eq!(
            names("billing:\n  enabled: \"no\"\nglobal:\n  billing:\n    enabled: false\n"),
            ["orders", "invoices", "search", "web"]
        );
    }

    #[test]
    fn tags_switch_off_only_when_none_of_them_is_true() {
        assert_eq!(
            names("tags:\n  payments: false\n"),
            ["orders", "search", "web"]
        );
        assert_eq!(
            names("tags:\n  payments: false\n  backoffice: true\n  search: false\n"),
            ["orders", "invoices", "web"]
        );
        assert_eq!(names("tags:\n  unrelated: false\n").len(), 5);
    }

    #[test]
    fn unreadable_values_are_refused() {
        assert!(matches!(
            dependency_names(UMBRELLA, Some("orders: [unclosed")),
            Err(ChartError::InvalidValues(_))
        ));
    }
}
