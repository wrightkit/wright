use crate::diag::{Diagnostic, Severity};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct VersionInfo {
    pub version: String,
    pub contract: String,
}

pub const RESULT_CONTRACT: &str = "wright-result/v1";
pub const DRIVER_VERSION: &str = wright_analyzer::VERSION;

pub mod exit {
    pub const SUCCESS: u8 = 0;
    pub const SOURCE_ERROR: u8 = 1;
    pub const USAGE: u8 = 2;
    pub const UNSUPPORTED: u8 = 3;
    pub const INTERNAL: u8 = 4;
}

#[derive(Debug, Clone, Serialize)]
pub struct Envelope<T: Serialize> {
    pub wright: VersionInfo,
    pub command: String,
    pub ok: bool,
    pub exit: u8,
    /// Diagnostics remaining after selection; `ok`/`exit` always reflect the
    /// full set, never the selected remainder.
    pub diagnostics: Vec<Diagnostic>,
    /// Present when a finding selection was applied to `diagnostics` (#430).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<crate::select::SelectionOutcome>,
    /// Set when the `--fail-on` gate raised this result's verdict
    /// (ADR-0030 decision 13, #1002): the command succeeded but a
    /// diagnostic or finding reached the threshold severity. In-process
    /// only — the wire already carries the raised `ok`/`exit` pair.
    #[serde(skip)]
    pub gated: bool,
    pub result: T,
    /// The run-cache comparison for `compile`/`inspect cost` (ADR-0027,
    /// #723): in-process only — it never serializes into the default JSON
    /// or agent result (decision 3), so `--format json` and `costEstimate`
    /// stay deterministic. The text renderer reads it to show the delta.
    #[serde(skip)]
    pub comparison: Option<serde_json::Value>,
}

impl<T: Serialize> Envelope<T> {
    /// The `--fail-on` gate (ADR-0030 decision 13, #1002): when the
    /// complete result's highest diagnostic or finding severity reaches
    /// `threshold`, raise the verdict to `ok: false`, `exit: 1` and mark
    /// the envelope `gated`. `finding_max` is the full finding set's
    /// highest severity (the outcome's `max_severity` when a selection
    /// applied). The gate only raises: a failing command keeps its own
    /// verdict, and a result below the threshold is untouched.
    pub fn apply_fail_on(&mut self, threshold: Severity, finding_max: Option<Severity>) {
        if self.exit != exit::SUCCESS {
            return;
        }
        let diagnostics = match &self.selection {
            Some(selection) => selection.max_severity,
            None => self
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.severity)
                .max(),
        };
        let met = diagnostics
            .into_iter()
            .chain(finding_max)
            .max()
            .is_some_and(|severity| severity >= threshold);
        if met {
            self.ok = false;
            self.exit = exit::SOURCE_ERROR;
            self.gated = true;
        }
    }

    /// Rebuild this envelope around a transformed result: verdict, exit
    /// code, diagnostics, and any finding selection carry over unchanged
    /// when selecting the essential presentation.
    pub fn map_result<U: Serialize>(self, f: impl FnOnce(T) -> U) -> Envelope<U> {
        Envelope {
            wright: self.wright,
            command: self.command,
            ok: self.ok,
            exit: self.exit,
            diagnostics: self.diagnostics,
            selection: self.selection,
            gated: self.gated,
            result: f(self.result),
            comparison: self.comparison,
        }
    }
}

pub fn exit_code_from(diagnostics: &[Diagnostic]) -> u8 {
    let mut has_source_error = false;
    for d in diagnostics {
        if d.severity != Severity::Error {
            continue;
        }
        match d.class {
            crate::diag::ExitClass::Usage => return exit::USAGE,
            crate::diag::ExitClass::Internal => return exit::INTERNAL,
            crate::diag::ExitClass::Unsupported => return exit::UNSUPPORTED,
            crate::diag::ExitClass::SourceError => has_source_error = true,
        }
    }
    if has_source_error {
        exit::SOURCE_ERROR
    } else {
        exit::SUCCESS
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CompiledOutput {
    /// The emitted program. In-process callers read it; it is never
    /// serialized (ADR-0025): the program is delivered to a file.
    #[serde(skip)]
    pub text: String,
    pub sha256: String,
    pub locale: String,
    pub written_to: String,
    pub input_identity: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CompileResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<CompiledOutput>,
}

/// The shared follow-up commands a result offers (#792, ADR-0030): renderers
/// print each entry verbatim as a `next:` record or summary footer, so every
/// string is a complete `wright` command line; `<NAME>`/`<RULE>` mark the
/// caller's slots, matching the detail-command hints bare `inspect` prints.
pub mod next {
    /// `inspect`'s detail commands — the same list bare `inspect` prints.
    pub const INSPECT: &[&str] = &[
        "wright inspect symbols",
        "wright inspect refs <NAME>",
        "wright inspect cfg <RULE>",
        "wright inspect callgraph",
        "wright inspect cost",
    ];
    /// After `check`: findings, cost, and the program model.
    pub const CHECK: &[&str] = &["wright lint", "wright analyze", "wright inspect"];
    /// After `lint`: apply offered fixes, then the cost/model context.
    pub const LINT: &[&str] = &["wright lint --fix", "wright analyze", "wright inspect cost"];
    /// After `analyze`: the lint findings and the detail commands.
    pub const ANALYZE: &[&str] = &[
        "wright lint",
        "wright inspect symbols",
        "wright inspect refs <NAME>",
        "wright inspect cfg <RULE>",
        "wright inspect callgraph",
        "wright inspect cost",
    ];

    /// The list as owned strings for a result field.
    pub fn list(commands: &'static [&'static str]) -> Vec<String> {
        commands
            .iter()
            .map(|command| (*command).to_string())
            .collect()
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CheckResult {
    /// The loaded program's summary — the same members `analyze`'s `program`
    /// reports (#792): origin, files, and declaration counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<serde_json::Value>,
    /// The finding delta against a stored baseline when one was compared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<serde_json::Value>,
    /// The shared follow-up commands (#792).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AnalyzeResult {
    pub program: serde_json::Value,
    /// The fact layers; `facts.risks` carries the risk findings after
    /// selection. The verdict reports the true set via `selection`, not
    /// this array's length.
    pub facts: serde_json::Value,
    /// Present when a finding selection was applied to `facts.risks` (#430).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<crate::select::SelectionOutcome>,
    /// The typed identities of `facts.risks`, index-aligned (#1001):
    /// in-process only — the wire rows already carry the fields.
    #[serde(skip)]
    pub risks_meta: Vec<FindingMeta>,
    /// The shared follow-up commands (#792).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct InspectResult {
    pub program: serde_json::Value,
    pub rules: serde_json::Value,
    pub symbols: serde_json::Value,
    pub references: serde_json::Value,
    /// The shared follow-up commands (#792).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

/// The `simulate` result payload (ADR-0033): the `athena` trace, serialized
/// unchanged — `outcome`, `logs`, `globals`, `players`, `hud`, `effects`,
/// `timeline`, `missingInputs`, and `expectations` are `athena`'s contract
/// (`athena`'s `docs/simulator-interface.md`), versioned there, so Wright
/// carries the typed value rather than re-describing its members.
#[derive(Debug, Clone, Serialize)]
pub struct SimulateResult {
    /// The `athena` trace, unchanged.
    pub trace: athena_sim::Trace,
}

/// `rules` result (ADR-0024): the `rules` agent operation's payload verbatim
/// — with `content`, a selection-wrapped list whose entries carry the
/// owner's canonical rule content.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(transparent)]
pub struct RulesResult(pub serde_json::Value);

/// `symbols` result (#429): the `symbols` agent operation's payload verbatim
/// — an array of `{id, kind, name, span}` entries.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(transparent)]
pub struct SymbolsResult(pub serde_json::Value);

/// `refs` result (#429): the `usage` operation's payload — the resolved
/// symbol's `id`, `kind`, `symbol` name, and read/write/call counts — plus a
/// `references` member holding the `references` operation's payload.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(transparent)]
pub struct RefsResult(pub serde_json::Value);

/// `cfg` result (#429): the `cfg` operation's payload verbatim —
/// `{entry, exit, blocks}` for the addressed rule.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(transparent)]
pub struct CfgResult(pub serde_json::Value);

/// `callgraph` result (#429): the `callGraph` operation's payload verbatim —
/// an array of `{caller, callee}` edges.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(transparent)]
pub struct CallGraphResult(pub serde_json::Value);

/// `cost` result (#429): the `costEstimate` operation's payload verbatim —
/// exact generated-resource counts plus static findings, serialized as
/// `result`. `selection` stays in-process: its serializable members already
/// ride in `result.selection`, and the full set's highest severity must
/// survive for the verdict (#430).
#[derive(Debug, Clone, Default)]
pub struct CostResult {
    /// The `costEstimate` payload verbatim, including its `selection`
    /// member when the request selected.
    pub result: serde_json::Value,
    /// The applied finding selection's outcome; never serialized — the wire
    /// member lives in `result.selection`.
    pub selection: Option<crate::select::SelectionOutcome>,
    /// The typed identities of `result.findings`, index-aligned (#1001):
    /// in-process only — the wire rows already carry the fields.
    pub findings_meta: Vec<FindingMeta>,
}

impl Serialize for CostResult {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.result.serialize(serializer)
    }
}

/// One finding's typed identity, parallel to its serialized row
/// (#1001): severity and code stay typed through the driver boundary so
/// no layer re-parses them out of the wire projection.
pub use wright_analyzer::canonical::FindingMeta;

/// Which command produced an `EssentialResult` (#1001): the projection
/// declares its producer, so renderers select their report by the tag
/// rather than by probing JSON keys. In-process only — it never
/// serializes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EssentialCommand {
    /// The `lint` essential projection.
    #[default]
    Lint,
    /// The `inspect` essential projection.
    Inspect,
    /// The `analyze` essential projection.
    Analyze,
}

/// The essential presentation payload and complete-set selection outcome.
#[derive(Debug, Clone, Default)]
pub struct EssentialResult {
    pub result: serde_json::Value,
    pub selection: Option<crate::select::SelectionOutcome>,
    /// The command whose projection produced `result`.
    pub command: EssentialCommand,
    /// The typed identities of the emitted finding rows — `result.findings`
    /// for `lint`, `result.risks` for `analyze` — index-aligned (#1001).
    pub findings_meta: Vec<FindingMeta>,
    /// The full finding set's highest severity before projection
    /// truncation (#1001) — the verdict's severity, which the projected
    /// `counts` used to answer.
    pub max_severity: Option<Severity>,
}
impl Serialize for EssentialResult {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.result.serialize(serializer)
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LintResult {
    pub input_identity: String,
    pub program: serde_json::Value,
    pub rules: serde_json::Value,
    pub config: serde_json::Value,
    /// Lint findings after selection, as serialized rows. The verdict
    /// reports the true total via `selection`, not this array's length.
    pub findings: serde_json::Value,
    /// The typed identities of `findings`, index-aligned (#1001):
    /// in-process only — the wire rows already carry the fields.
    #[serde(skip)]
    pub findings_meta: Vec<FindingMeta>,
    pub skipped: serde_json::Value,
    /// Present when a finding selection was applied to `findings` (#430).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<crate::select::SelectionOutcome>,
    /// Per-fix dispositions under `lint --fix` / `lint --write` (#556):
    /// what each offered fix validated to, and whether it applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixes: Option<Vec<LintFixOutcome>>,
    /// The finding delta against a stored baseline when one was compared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<serde_json::Value>,
    /// The shared follow-up commands (#792).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

/// What the validated-edit path did with one finding's fix (#556): the fix
/// the finding carried, the diff it validated to, and whether it applied
/// or was refused.
#[derive(Debug, Clone, Serialize)]
pub struct LintFixOutcome {
    /// The finding code the fix remediates.
    pub code: String,
    /// The fix `kind` from the finding's `fix` contract.
    pub kind: String,
    /// The fix's one-line description.
    pub summary: String,
    /// The finding's span, as reported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<serde_json::Value>,
    pub status: LintFixStatus,
    /// The before/after text per source the transaction validated to —
    /// self-contained so a consumer renders the diff without joining an
    /// originals map. Present for `preview` and `applied` outcomes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<Vec<LintFixPreview>>,
    /// The structured refusal when `status` is `refused`.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub diagnostics: Vec<crate::diag::Diagnostic>,
}

/// One lint fix's disposition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LintFixStatus {
    /// `--fix` validated the transaction; nothing was written.
    Preview,
    /// `--write` validated and applied the transaction.
    Applied,
    /// The transaction refused — a structured reason rides in
    /// `diagnostics`; nothing was written.
    Refused,
}

/// One source's before/after text in a fix preview.
#[derive(Debug, Clone, Serialize)]
pub struct LintFixPreview {
    pub source: String,
    pub original: String,
    pub new_text: String,
}

pub(crate) fn compact_lint_rules(rules: Option<&serde_json::Value>) -> serde_json::Value {
    let Some(rules) = rules.and_then(serde_json::Value::as_array) else {
        return serde_json::json!([]);
    };
    serde_json::Value::Array(
        rules
            .iter()
            .filter_map(|rule| {
                let id = rule.get("id").filter(|v| v.is_string())?;
                let effective_severity = rule.get("effectiveSeverity").filter(|v| v.is_string())?;
                Some(serde_json::json!({
                    "id": id,
                    "effectiveSeverity": effective_severity,
                }))
            })
            .collect(),
    )
}

pub(crate) fn split_lint_rules(
    lint_rules: &serde_json::Value,
) -> (serde_json::Value, serde_json::Value, serde_json::Value) {
    (
        compact_lint_rules(lint_rules.get("rules")),
        lint_rules
            .get("config")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({})),
        lint_rules
            .get("skipped")
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConvertTarget {
    #[default]
    Opy,
    Ostw,
}

impl ConvertTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Opy => "opy",
            Self::Ostw => "ostw",
        }
    }

    pub fn parse(name: &str) -> Option<ConvertTarget> {
        match name {
            "opy" => Some(Self::Opy),
            "ostw" => Some(Self::Ostw),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ConvertResult {
    pub target: ConvertTarget,
    pub text: String,
    pub sha256: String,
}

/// `lint package` result (#844): the outcome of one package lifecycle
/// command — a repository search, an install/list/outdated/update/remove —
/// as one row per repository or store entry, plus the store root the
/// command ran against.
#[derive(Debug, Clone, Default, Serialize)]
pub struct LintPackageResult {
    /// The lint package store root (`WRIGHT_LINT_PACKAGE_DIR` or the
    /// platform application-data dir) the command ran against.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub store: String,
    /// One row per package or repository the command reported on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<LintPackageRow>,
    /// `package search`: the `total_count` GitHub reported across pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// `package search`: GitHub's `incomplete_results` flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incomplete: Option<bool>,
    /// The shared follow-up commands (#792).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

/// One package row in a `lint package` result: `source` + `status` are
/// always present; every other member appears only when the command that
/// produced the row establishes it.
///
/// `status` is one of: `found` (search hits), `installed` (install/list
/// rows and reused store entries), `unchanged`, `updated`, `unavailable`,
/// `error` (outdated/update remote checks), `damaged` (list rows that fail
/// store-entry validation), `removed`, or `pruned` (remove rows whose
/// entry directory survives because unrelated files remain).
#[derive(Debug, Clone, Default, Serialize)]
pub struct LintPackageRow {
    /// The `owner/repo` source identity.
    pub source: String,
    /// The row's outcome status.
    pub status: String,
    /// The store entry's full commit SHA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha: Option<String>,
    /// The resolved default-branch head on `outdated`/`update` rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// The entry's directory in the store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// The entry's validated SPEC-309 rule IDs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Whether the archive was downloaded by this command (`false` when an
    /// intact store entry was reused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloaded: Option<bool>,
    /// The repository description on `found` rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The stable error code on `error`/`unavailable`/`damaged` rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The failure detail on `error`/`unavailable`/`damaged` rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The exit class the row's failure belongs to, classified from the
    /// typed error that produced the row; `None` for non-failure rows.
    /// In-process only — it never serializes.
    #[serde(skip)]
    pub class: Option<crate::diag::ExitClass>,
    /// The stage the row's failure is reported under; `None` for non-failure
    /// rows. In-process only — it never serializes.
    #[serde(skip)]
    pub stage: Option<crate::diag::Stage>,
}

pub fn version_info() -> VersionInfo {
    VersionInfo {
        version: DRIVER_VERSION.to_string(),
        contract: RESULT_CONTRACT.to_string(),
    }
}

/// The edited text of one source in a validated transaction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcePreview {
    pub source: String,
    pub new_text: String,
    pub source_identity: String,
}

/// The result of validating a proposed transaction.
#[derive(Debug, Clone, Serialize)]
pub struct EditValidation {
    pub ok: bool,
    pub exit: u8,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<Vec<SourcePreview>>,
}

impl EditValidation {
    /// The refused validation: `ok: false`, no preview, and the exit
    /// code `diagnostics` implies.
    pub fn refused(diagnostics: Vec<Diagnostic>) -> EditValidation {
        EditValidation {
            ok: false,
            exit: exit_code_from(&diagnostics),
            diagnostics,
            preview: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::compact_lint_rules;
    use crate::diag::{Diagnostic, ExitClass, Stage};
    use serde_json::json;

    /// The exit code `exit_code_from` yields for a single error diagnostic of
    /// the documented code and class (#1003). Every documented code keeps the
    /// exit it had when the class was inferred from the code string, except
    /// `invalid-selection`, which the owner decision makes USAGE on every
    /// path (the selector is a user-supplied argument).
    #[test]
    fn documented_codes_keep_their_exit_class() {
        let cases: &[(&str, ExitClass, u8)] = &[
            ("output-exists", ExitClass::Usage, 2),
            ("output-is-input", ExitClass::Usage, 2),
            ("output-unnamed", ExitClass::Usage, 2),
            ("profile-workshop-only", ExitClass::Usage, 2),
            ("invalid-locale", ExitClass::Usage, 2),
            ("lint-package-source", ExitClass::Usage, 2),
            // the decided change: SOURCE_ERROR -> USAGE
            ("invalid-selection", ExitClass::Usage, 2),
            ("adapter-stdin-unsupported", ExitClass::Unsupported, 3),
            ("source-provider-unsupported", ExitClass::Unsupported, 3),
            ("capability-unavailable", ExitClass::Unsupported, 3),
            ("provider-spawn", ExitClass::Internal, 4),
            ("provider-timeout", ExitClass::Internal, 4),
            ("provider-exited", ExitClass::Internal, 4),
            ("provider-malformed", ExitClass::Internal, 4),
            ("jsonrpc-error", ExitClass::Internal, 4),
            ("provider-missing", ExitClass::Internal, 4),
            ("provider-offline", ExitClass::Internal, 4),
            ("provider-download", ExitClass::Internal, 4),
            ("provider-integrity", ExitClass::Internal, 4),
            ("provider-install", ExitClass::Internal, 4),
            ("provider-unsupported-platform", ExitClass::Internal, 4),
            ("lint-package-offline", ExitClass::Internal, 4),
            ("lint-package-not-found", ExitClass::Internal, 4),
            ("lint-package-rate-limited", ExitClass::Internal, 4),
            ("lint-package-remote", ExitClass::Internal, 4),
            ("lint-package-install", ExitClass::Internal, 4),
            ("parse-error", ExitClass::SourceError, 1),
            ("project-load-failed", ExitClass::SourceError, 1),
            ("provider-refusal", ExitClass::SourceError, 1),
            ("lint-package-invalid", ExitClass::SourceError, 1),
        ];
        for (code, class, expected) in cases {
            let diagnostic = Diagnostic::carried_classed_error(*code, Stage::Frontend, *class, "m");
            assert_eq!(
                super::exit_code_from(&[diagnostic]),
                *expected,
                "{code} ({class:?})"
            );
        }
    }

    #[test]
    fn compact_lint_rules_keeps_only_id_and_effective_severity() {
        let rules = json!([
            {
                "id": "min-wait-loop",
                "defaultSeverity": "warning",
                "effectiveSeverity": "error",
                "enabled": false,
                "summary": "loop body waits at the workshop minimum rate",
                "rationale": "…",
                "documentation": "…",
                "knownLimits": "…",
                "evidence": "static-indicator",
                "tags": ["stability"],
                "kind": "builtin"
            }
        ]);
        assert_eq!(
            compact_lint_rules(Some(&rules)),
            json!([{ "id": "min-wait-loop", "effectiveSeverity": "error" }])
        );
    }

    #[test]
    fn compact_lint_rules_drops_malformed_entries() {
        for rules in [
            json!(null),
            json!("not-an-array"),
            json!(["not-an-object"]),
            json!([{ "id": "min-wait-loop" }]),
            json!([{ "id": "min-wait-loop", "effectiveSeverity": null }]),
            json!([{ "id": 3, "effectiveSeverity": "warning" }]),
        ] {
            assert_eq!(compact_lint_rules(Some(&rules)), json!([]), "{rules}");
        }
        assert_eq!(compact_lint_rules(None), json!([]));
    }
}
