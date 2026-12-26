//! Plain line records that follow the main result report: the run-cache cost
//! comparison (`comparison:`/`change:` records, ADR-0027).

use serde_json::Value;

use super::field;

pub(super) fn comparison_records(comparison: Option<&Value>, out: &mut Vec<String>) {
    let Some(comparison) = comparison.filter(|c| c.is_object()) else {
        return;
    };
    let delta = comparison["totalDelta"].as_i64().unwrap_or(0);
    let sign = if delta > 0 { "+" } else { "" };
    let reference = comparison["reference"].as_str().unwrap_or("previous");
    out.push(format!(
        "comparison: {} delta={sign}{delta} previousTotal={}",
        field("reference", reference),
        comparison["previousTotal"].as_u64().unwrap_or(0)
    ));
    let mut changes = Vec::new();
    for change in comparison["changed"].as_array().into_iter().flatten() {
        changes.push(format!(
            "change: {} before={} after={}",
            field("rule", change["name"].as_str().unwrap_or("?")),
            change["before"],
            change["after"]
        ));
    }
    for name in comparison["added"].as_array().into_iter().flatten() {
        changes.push(format!(
            "change: {} added",
            field("rule", name.as_str().unwrap_or("?"))
        ));
    }
    for name in comparison["removed"].as_array().into_iter().flatten() {
        changes.push(format!(
            "change: {} removed",
            field("rule", name.as_str().unwrap_or("?"))
        ));
    }
    let total = changes.len();
    for change in changes.iter().take(5) {
        out.push(change.clone());
    }
    if total > 5 {
        out.push(format!("truncated: changed=5/{total}"));
    }
}
