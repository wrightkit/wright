//! MCP-surface hints: conditional, throttled, and addressed in the MCP
//! vocabulary.
//!
//! The service result's `next` member names complete `wright` command
//! lines for the CLI. An MCP client calls `wright_*` tools instead, so
//! the adapter derives its own hints from the request and the response:
//! only when a condition holds, at most [`MAX_HINTS`] per response, and
//! each kind at most once per program generation ([`HintThrottle`]), so
//! a repeated identical call does not repeat the instruction. A reload
//! (a new `snapshot` generation) re-enables the hint.

use std::collections::HashSet;

use serde_json::{Value, json};
use wright_driver::service::{ToolRequest, ToolResponse};

/// The most hints one tool result carries.
pub(crate) const MAX_HINTS: usize = 3;

/// One conditional hint. Its text is a sentence addressed to the MCP
/// client: it names only `wright_*` tools and MCP request fields, never
/// CLI command lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum HintKind {
    /// A result or list is truncated.
    Truncated,
    /// A finding row offers a `fix` transaction.
    FixAvailable,
    /// An edit operation validated a transaction and wrote nothing.
    EditUnapplied,
    /// A numeric address or generation was refused `stale-id`.
    StaleId,
    /// A payload diagnostic reported `edit-stale-source`.
    EditStaleSource,
    /// A payload diagnostic rejected a name (`unknown-*`).
    NameRejected,
}

impl HintKind {
    /// The hint in MCP vocabulary.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Truncated => {
                "The result is truncated: pass `all: true` to return every item, or narrow the request with its filter or `max` fields."
            }
            Self::FixAvailable => {
                "A finding offers `fix`: validate `fix.transaction` with `wright_validate_edit_transaction` (or `wright_provider_validate_edit` for provider-owned sources) before writing."
            }
            Self::EditUnapplied => {
                "Nothing was written: apply the `preview` texts to their sources yourself, then re-run `wright_check`."
            }
            Self::StaleId => {
                "Numeric ids belong to the `snapshot` that issued them: read current ids from `wright_project` or `wright_symbols` and pass that `snapshot`, or address the rule or symbol by `NAME`."
            }
            Self::EditStaleSource => {
                "The source no longer matches the transaction's precondition: re-read `wright_project` (or the current sources) and resend the transaction against the current text and identity."
            }
            Self::NameRejected => {
                "A name was rejected: resolve the accepted spelling and signature with `wright_lookup` (`language`: `workshop`, or `opy` for OverPy input), then retry."
            }
        }
    }
}

/// The per-session throttle: the hint kinds already emitted for the
/// current program generation.
#[derive(Default)]
pub(crate) struct HintThrottle {
    generation: Option<u64>,
    emitted: HashSet<HintKind>,
}

impl HintThrottle {
    /// The hints one response may carry: a new program generation resets
    /// the throttle, a kind already emitted for this generation is
    /// dropped, and at most [`MAX_HINTS`] are admitted.
    pub(crate) fn admit(
        &mut self,
        generation: Option<u64>,
        candidates: Vec<HintKind>,
    ) -> Vec<HintKind> {
        if self.generation != generation {
            self.generation = generation;
            self.emitted.clear();
        }
        let mut admitted = Vec::new();
        for kind in candidates {
            if admitted.len() == MAX_HINTS {
                break;
            }
            if self.emitted.insert(kind) {
                admitted.push(kind);
            }
        }
        admitted
    }
}

/// The hints one call's state warrants, in priority order.
pub(crate) fn candidates(request: &ToolRequest, response: &ToolResponse) -> Vec<HintKind> {
    match response {
        ToolResponse::Error { error } => match error.code.as_str() {
            "stale-id" => vec![HintKind::StaleId],
            _ => Vec::new(),
        },
        ToolResponse::Ok { result } => {
            let mut hints = Vec::new();
            if edits_wrote_nothing(request, result) {
                hints.push(HintKind::EditUnapplied);
            }
            if has_diagnostic_code(result, "edit-stale-source") {
                hints.push(HintKind::EditStaleSource);
            }
            if truncated(result) {
                hints.push(HintKind::Truncated);
            }
            if offers_fix(result) {
                hints.push(HintKind::FixAvailable);
            }
            if rejected_name(result) {
                hints.push(HintKind::NameRejected);
            }
            hints
        }
    }
}

/// The `<hint>` content block appended after the JSON data block, or
/// `None` when no hint was admitted.
pub(crate) fn content_block(hints: &[HintKind]) -> Option<Value> {
    if hints.is_empty() {
        return None;
    }
    let mut text = String::from("<hint>\n");
    for hint in hints {
        text.push_str(hint.text());
        text.push('\n');
    }
    text.push_str("</hint>");
    Some(json!({ "type": "text", "text": text }))
}

/// Whether the request is one of the edit-validating operations, which
/// return a preview and never write.
fn validates_edit(request: &ToolRequest) -> bool {
    matches!(
        request,
        ToolRequest::ValidateEdit { .. }
            | ToolRequest::ProviderValidateEdit { .. }
            | ToolRequest::EditStatements { .. }
    )
}

/// A validating edit operation that succeeded with a non-empty preview:
/// its caller still has to write the previewed texts.
fn edits_wrote_nothing(request: &ToolRequest, result: &Value) -> bool {
    validates_edit(request)
        && result.get("ok").and_then(Value::as_bool) == Some(true)
        && result
            .get("preview")
            .and_then(Value::as_array)
            .is_some_and(|preview| !preview.is_empty())
}

/// A payload diagnostic with exactly `code` (top-level `diagnostics`, the
/// shape check envelopes and edit results share).
fn has_diagnostic_code(result: &Value, code: &str) -> bool {
    result
        .get("diagnostics")
        .and_then(Value::as_array)
        .is_some_and(|diagnostics| {
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic["code"].as_str() == Some(code))
        })
}

/// A payload diagnostic whose code names a rejected language name — the
/// same `unknown-*` test the CLI's lookup pointer uses, excluding the
/// language itself.
fn rejected_name(result: &Value) -> bool {
    result
        .get("diagnostics")
        .and_then(Value::as_array)
        .is_some_and(|diagnostics| {
            diagnostics.iter().any(|diagnostic| {
                diagnostic["code"].as_str().is_some_and(|code| {
                    code.split('.').any(|segment| {
                        segment.starts_with("unknown-") && segment != "unknown-language"
                    })
                })
            })
        })
}

/// Whether any finding row offers a `fix` transaction: a top-level
/// `findings` list (selection-wrapped results) or an array payload
/// (`findings` without a selection).
fn offers_fix(result: &Value) -> bool {
    let rows_have_fix = |rows: &[Value]| {
        rows.iter()
            .any(|row| row.get("fix").is_some_and(|fix| !fix.is_null()))
    };
    rows_have_fix(result.as_array().map_or(&[], Vec::as_slice))
        || result
            .get("findings")
            .and_then(Value::as_array)
            .is_some_and(|rows| rows_have_fix(rows))
}

/// Whether any result object carries a `truncation` record or a
/// `selection` that withheld items. Truncation is an object member, so
/// the walk visits objects only and never descends into arrays.
fn truncated(result: &Value) -> bool {
    let Some(object) = result.as_object() else {
        return false;
    };
    if object
        .get("truncation")
        .and_then(Value::as_object)
        .is_some_and(|truncation| !truncation.is_empty())
    {
        return true;
    }
    if object
        .get("selection")
        .and_then(|selection| selection.get("withheld"))
        .and_then(Value::as_u64)
        .is_some_and(|withheld| withheld > 0)
    {
        return true;
    }
    object.values().any(truncated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wright_driver::service::ToolErrorInfo;

    fn ok(result: Value) -> ToolResponse {
        ToolResponse::Ok { result }
    }

    fn project_request() -> ToolRequest {
        ToolRequest::Project
    }

    fn validate_request() -> ToolRequest {
        ToolRequest::ValidateEdit {
            sources: None,
            transaction: wright_driver::edit::EditTransaction { edits: Vec::new() },
            intent: None,
        }
    }

    #[test]
    fn a_clean_result_warrants_no_hint() {
        assert!(candidates(&project_request(), &ok(json!({"rules": 2}))).is_empty());
    }

    #[test]
    fn a_withheld_or_truncated_result_warrants_the_truncation_hint() {
        let withheld = ok(json!({
            "findings": [],
            "selection": {"total": 30, "withheld": 10}
        }));
        assert_eq!(
            candidates(&project_request(), &withheld),
            [HintKind::Truncated]
        );
        let capped = ok(json!({
            "rules": [],
            "truncation": {"rules": {"total": 40, "shown": 20, "truncated": 20}}
        }));
        assert_eq!(
            candidates(&project_request(), &capped),
            [HintKind::Truncated]
        );
    }

    #[test]
    fn a_finding_with_a_fix_warrants_the_fix_hint() {
        let selected = ok(json!({
            "findings": [{"code": "repeated-value", "fix": {"kind": "evaluate-once"}}]
        }));
        assert_eq!(
            candidates(&project_request(), &selected),
            [HintKind::FixAvailable]
        );
        let bare = ok(json!([{"code": "repeated-value", "fix": {"kind": "evaluate-once"}}]));
        assert_eq!(
            candidates(&project_request(), &bare),
            [HintKind::FixAvailable]
        );
        let no_fix = ok(json!([{"code": "min-wait-loop"}]));
        assert!(candidates(&project_request(), &no_fix).is_empty());
    }

    #[test]
    fn a_validated_edit_warns_that_nothing_was_written() {
        let written = ok(json!({
            "ok": true,
            "diagnostics": [],
            "preview": [{"source": "a.ws", "new_text": "x"}]
        }));
        assert_eq!(
            candidates(&validate_request(), &written),
            [HintKind::EditUnapplied]
        );
        let refused = ok(json!({"ok": false, "diagnostics": [], "preview": []}));
        assert!(candidates(&validate_request(), &refused).is_empty());
        let no_preview = ok(json!({"ok": true, "diagnostics": []}));
        assert!(candidates(&validate_request(), &no_preview).is_empty());
    }

    #[test]
    fn edit_and_id_refusals_warrant_recovery_hints() {
        let stale = ToolResponse::Error {
            error: ToolErrorInfo::new("stale-id", "stale"),
        };
        assert_eq!(candidates(&project_request(), &stale), [HintKind::StaleId]);
        let other = ToolResponse::Error {
            error: ToolErrorInfo::new("unknown-rule", "no"),
        };
        assert!(candidates(&project_request(), &other).is_empty());
        let edit_stale = ok(json!({
            "ok": false,
            "diagnostics": [{"code": "edit-stale-source", "message": "stale"}]
        }));
        assert_eq!(
            candidates(&validate_request(), &edit_stale),
            [HintKind::EditStaleSource]
        );
    }

    #[test]
    fn a_rejected_name_warrants_the_lookup_hint() {
        let rejected = ok(json!({
            "diagnostics": [{"code": "unknown-action", "message": "unknown action 'Wait2'"}]
        }));
        assert_eq!(
            candidates(&project_request(), &rejected),
            [HintKind::NameRejected]
        );
        let unknown_language = ok(json!({
            "diagnostics": [{"code": "unknown-language", "message": "unknown language"}]
        }));
        assert!(candidates(&project_request(), &unknown_language).is_empty());
    }

    #[test]
    fn throttle_emits_each_hint_once_per_generation_and_caps_the_batch() {
        let mut throttle = HintThrottle::default();
        assert_eq!(
            throttle.admit(Some(1), vec![HintKind::Truncated, HintKind::FixAvailable]),
            [HintKind::Truncated, HintKind::FixAvailable]
        );
        assert!(
            throttle
                .admit(Some(1), vec![HintKind::Truncated])
                .is_empty(),
            "an emitted hint is not repeated in the same generation"
        );
        assert_eq!(
            throttle.admit(Some(1), vec![HintKind::NameRejected]),
            [HintKind::NameRejected]
        );
        assert_eq!(
            throttle.admit(Some(2), vec![HintKind::Truncated]),
            [HintKind::Truncated],
            "a new program generation re-enables the hint"
        );

        let mut capped = HintThrottle::default();
        let admitted = capped.admit(
            Some(1),
            vec![
                HintKind::Truncated,
                HintKind::FixAvailable,
                HintKind::EditUnapplied,
                HintKind::StaleId,
            ],
        );
        assert_eq!(admitted.len(), MAX_HINTS);
        assert_eq!(
            capped.admit(Some(1), vec![HintKind::StaleId]),
            [HintKind::StaleId],
            "a hint dropped by the per-response cap is still available later"
        );
    }

    #[test]
    fn the_hint_block_sits_outside_the_json_data() {
        assert!(content_block(&[]).is_none());
        let block = content_block(&[HintKind::Truncated, HintKind::FixAvailable]).unwrap();
        assert_eq!(block["type"], "text");
        let text = block["text"].as_str().unwrap();
        assert!(text.starts_with("<hint>\n"), "{text}");
        assert!(text.ends_with("\n</hint>"), "{text}");
        assert!(text.contains("all: true"), "{text}");
        assert!(text.contains("wright_validate_edit_transaction"), "{text}");
        assert!(
            !text.contains("wright lint"),
            "hints never name CLI command lines: {text}"
        );
    }
}
