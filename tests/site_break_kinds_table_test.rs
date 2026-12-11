//! The table of break kinds on the compatibility page cannot drift from the
//! kinds the compatibility report answers (san-1064).
//!
//! `site/developer/compatibility.html` lists every kind in a table
//! (`id="break-kinds"`), one row per kind, the kind in the first cell's
//! `<code>`. The kinds live in code as `BreakKind::ALL` in
//! `src/domain/models.rs`. This test fails, naming both files, when the two
//! lists differ in a kind or in their order.

use regex::Regex;
use sanshain_service::domain::models::BreakKind;
use std::path::Path;

const TABLE_PAGE: &str = "site/developer/compatibility.html";

fn table_kinds(html: &str) -> Result<Vec<String>, String> {
    let open = "<table id=\"break-kinds\">";
    let start = html
        .find(open)
        .ok_or_else(|| format!("{TABLE_PAGE}: no table with id=\"break-kinds\""))?;
    let rest = &html[start + open.len()..];
    let end = rest
        .find("</table>")
        .ok_or_else(|| format!("{TABLE_PAGE}: table id=\"break-kinds\" is not closed"))?;
    let row =
        Regex::new(r"(?s)<tr>\s*<td><code>([a-z_]+)</code></td>").map_err(|e| e.to_string())?;
    Ok(row
        .captures_iter(&rest[..end])
        .map(|c| c[1].to_string())
        .collect())
}

#[test]
fn the_break_kinds_table_matches_the_code() -> Result<(), String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(TABLE_PAGE);
    let html = std::fs::read_to_string(&path).map_err(|e| format!("{TABLE_PAGE}: {e}"))?;
    let site = table_kinds(&html)?;
    let code: Vec<String> = BreakKind::ALL
        .iter()
        .map(|k| k.as_str().to_string())
        .collect();
    assert_eq!(
        site, code,
        "the kinds of {TABLE_PAGE} (left) and BreakKind::ALL in src/domain/models.rs (right) differ: \
         edit the table or the enum so both list every kind in the same order"
    );
    Ok(())
}

#[test]
fn every_kind_serializes_as_its_name() {
    for kind in BreakKind::ALL {
        assert_eq!(
            serde_json::to_value(kind).unwrap(),
            serde_json::Value::String(kind.as_str().to_string())
        );
    }
}
