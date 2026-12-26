//! Baseline delta presentation shared by the plain, terminal, and GitHub
//! Actions renderers: one capped view of the baseline/current summaries and
//! the `new`/`resolved` items, laid out per surface (ADR-0030 decision 1).

use serde_json::Value;
use wright_driver::Severity;
use wright_driver::essential::DEFAULT_ITEMS;
use wright_driver::result::Envelope;

use super::terminal::{heading, line, note, plural};
use super::{RenderContext, ResultPresentation, severity_label};

struct View<'a> {
    reference: &'a str,
    baseline: &'a Value,
    current: &'a Value,
    new_total: usize,
    resolved_total: usize,
    unchanged: u64,
}

fn summary<'a>(delta: &'a Value) -> View<'a> {
    let total = |key: &str| {
        let list = delta[key].as_array().map_or(0, Vec::len);
        let reported = delta["truncated"][key]["total"]
            .as_u64()
            .map_or(0, |value| value as usize);
        list.max(reported)
    };
    View {
        reference: delta["reference"].as_str().unwrap_or("baseline"),
        baseline: &delta["baseline"],
        current: &delta["current"],
        new_total: total("new"),
        resolved_total: total("resolved"),
        unchanged: delta["unchanged"].as_u64().unwrap_or(0),
    }
}

struct List<'a> {
    items: Vec<&'a Value>,
    shown: usize,
    total: usize,
}

fn list<'a>(delta: &'a Value, key: &str, all: bool) -> List<'a> {
    let array = delta[key].as_array();
    let available = array.map_or(0, Vec::len);
    let total = delta["truncated"][key]["total"]
        .as_u64()
        .map_or(available, |value| value as usize)
        .max(available);
    let shown = if all {
        available
    } else {
        available.min(DEFAULT_ITEMS)
    };
    List {
        items: array
            .map(|items| items.iter().take(shown).collect())
            .unwrap_or_default(),
        shown,
        total,
    }
}

fn noun(command: &str) -> (&'static str, &'static str) {
    match command {
        "check" => ("diagnostic", "diagnostics"),
        "lint" => ("finding", "findings"),
        _ => ("entry", "entries"),
    }
}

fn count(value: &Value, key: &str) -> u64 {
    value[key].as_u64().unwrap_or(0)
}

fn verdict_text(summary: &Value, singular: &str, plural_noun: &str) -> String {
    let total = count(summary, "total") as usize;
    let ok = summary["ok"].as_bool().unwrap_or(false);
    format!(
        "{} ({}, {}, {}) · {}, exit {}",
        plural(total, singular, plural_noun),
        plural(count(summary, "error") as usize, "error", "errors"),
        plural(count(summary, "warning") as usize, "warning", "warnings"),
        plural(count(summary, "info") as usize, "info", "info"),
        if ok { "ok" } else { "failed" },
        count(summary, "exit")
    )
}

fn summary_fields(prefix: &str, value: &Value, fields: &mut Vec<String>) {
    fields.push(format!(
        "{prefix}Ok={}",
        value["ok"].as_bool().unwrap_or(false)
    ));
    fields.push(format!("{prefix}Exit={}", count(value, "exit")));
    fields.push(format!("{prefix}Total={}", count(value, "total")));
    fields.push(format!("{prefix}Error={}", count(value, "error")));
    fields.push(format!("{prefix}Warning={}", count(value, "warning")));
    fields.push(format!("{prefix}Info={}", count(value, "info")));
}

fn item_record(kind: &str, item: &Value) -> String {
    let severity = item["severity"].as_str().unwrap_or("info");
    let code = item["code"].as_str().unwrap_or("finding");
    let mut items = vec![severity.to_string(), code.to_string()];
    if let Some(location) = item["location"].as_str() {
        items.push(format!("at={location}"));
    }
    if let Some(object) = item.as_object() {
        for (key, value) in object {
            if matches!(
                key.as_str(),
                "severity" | "code" | "message" | "location" | "span"
            ) {
                continue;
            }
            match value {
                Value::String(text) => items.push(crate::plain::field(key, text)),
                Value::Number(_) | Value::Bool(_) => items.push(format!("{key}={value}")),
                _ => {}
            }
        }
    }
    if let Some(message) = item["message"].as_str() {
        items.push(crate::plain::field("message", message));
    }
    format!("delta-{kind}: {}", items.join(" "))
}

/// Line records for a result envelope, whether the command passed or failed.
pub(crate) fn plain<T: serde::Serialize + ResultPresentation>(
    envelope: &Envelope<T>,
    ctx: &RenderContext<'_>,
    out: &mut Vec<String>,
) {
    plain_records(
        envelope.result.baseline_delta(),
        &envelope.command,
        ctx.presentation.all,
        out,
    );
}

/// Line records for the plain renderer: a `delta:` summary followed by capped
/// `delta-new:` / `delta-resolved:` items and a `truncated:` record when the
/// bound withheld items.
pub(crate) fn plain_records(
    delta: Option<&Value>,
    command: &str,
    all: bool,
    out: &mut Vec<String>,
) {
    let Some(delta) = delta.filter(|value| value.is_object()) else {
        return;
    };
    let view = summary(delta);
    let mut fields = vec![crate::plain::field("reference", view.reference)];
    summary_fields("baseline", view.baseline, &mut fields);
    summary_fields("current", view.current, &mut fields);
    fields.push(format!("new={}", view.new_total));
    fields.push(format!("resolved={}", view.resolved_total));
    fields.push(format!("unchanged={}", view.unchanged));
    out.push(format!("delta: {}", fields.join(" ")));

    let mut truncated = Vec::new();
    for (key, label) in [("new", "delta.new"), ("resolved", "delta.resolved")] {
        let items = list(delta, key, all);
        for item in &items.items {
            out.push(item_record(key, item));
        }
        if items.total > items.shown {
            truncated.push((label, items.shown, items.total));
        }
    }
    if !truncated.is_empty() {
        out.push(crate::plain::truncated_record(
            &truncated,
            &format!("wright {command} --all"),
        ));
    }
}

/// A `Baseline comparison` section for the terminal renderer.
pub(crate) fn render_terminal(ctx: &RenderContext<'_>, command: &str, delta: Option<&Value>) {
    let Some(delta) = delta.filter(|value| value.is_object()) else {
        return;
    };
    let view = summary(delta);
    let (singular, plural_noun) = noun(command);
    let all = ctx.presentation.all;
    heading(ctx, "Baseline comparison");
    line(
        ctx,
        1,
        &format!(
            "{} · {} new, {} resolved, {} unchanged",
            view.reference, view.new_total, view.resolved_total, view.unchanged
        ),
    );
    line(
        ctx,
        1,
        &format!(
            "baseline: {}",
            verdict_text(view.baseline, singular, plural_noun)
        ),
    );
    line(
        ctx,
        1,
        &format!(
            "current: {}",
            verdict_text(view.current, singular, plural_noun)
        ),
    );
    for key in ["new", "resolved"] {
        let items = list(delta, key, all);
        if items.items.is_empty() {
            continue;
        }
        line(ctx, 1, key);
        for item in &items.items {
            let severity = Severity::from_label(item["severity"].as_str());
            let code = item["code"].as_str().unwrap_or("finding");
            let message = item["message"].as_str().unwrap_or_default();
            line(
                ctx,
                2,
                &format!(
                    "{}[{code}]: {message}",
                    severity_label(severity, ctx.presentation.color)
                ),
            );
            if let Some(location) = item["location"].as_str() {
                note(ctx, 3, location);
            }
        }
        if items.total > items.shown {
            line(
                ctx,
                2,
                &format!("... {} more {key} (--all)", items.total - items.shown),
            );
        }
    }
}

/// The step-summary Markdown block for the GitHub Actions renderer.
pub(crate) fn summary_markdown(delta: &Value, command: &str, all: bool) -> String {
    let view = summary(delta);
    let (singular, plural_noun) = noun(command);
    let baseline_total = count(view.baseline, "total");
    let current_total = count(view.current, "total");
    let name = view
        .reference
        .strip_prefix("baseline:")
        .unwrap_or(view.reference);
    let mut out = format!(
        "**Baseline {name}**: {baseline_total} → {current_total} {plural_noun} (errors {}→{}, warnings {}→{}, info {}→{}), exit {} → {}; {} new, {} resolved, {} unchanged\n\n",
        count(view.baseline, "error"),
        count(view.current, "error"),
        count(view.baseline, "warning"),
        count(view.current, "warning"),
        count(view.baseline, "info"),
        count(view.current, "info"),
        count(view.baseline, "exit"),
        count(view.current, "exit"),
        view.new_total,
        view.resolved_total,
        view.unchanged
    );
    let limit = if all { usize::MAX } else { 5 };
    let mut omitted = 0usize;
    for key in ["new", "resolved"] {
        let items = list(delta, key, all);
        for item in items.items.iter().take(limit) {
            let severity = item["severity"].as_str().unwrap_or("info");
            let code = item["code"].as_str().unwrap_or(singular);
            let message = item["message"].as_str().unwrap_or_default();
            let location = item["location"]
                .as_str()
                .map(|location| format!(" at `{location}`"))
                .unwrap_or_default();
            out.push_str(&format!(
                "- `{key}` `{severity}` `{code}`{location} — {message}\n"
            ));
        }
        omitted += items.total.saturating_sub(items.items.len().min(limit));
    }
    if omitted > 0 {
        out.push_str(&format!("- … {omitted} more in the full report\n"));
    }
    if omitted > 0 || view.new_total > 0 || view.resolved_total > 0 {
        out.push('\n');
    }
    out
}
