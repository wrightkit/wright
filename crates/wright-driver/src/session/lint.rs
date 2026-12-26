//! `lint` — the one pipeline every surface shares (#1002): the session's
//! lint workflow, the verdict contract (any `error`-severity finding
//! yields `ok: false`, `exit: 1`), and the `--fail-on` gate the driver
//! applies on top, so CLI, `serve`, MCP, and embedding cannot diverge.

use wright_analyzer::canonical::SemanticService;
use wright_analyzer::service::Request;

use super::record::{BaselineData, replace_with_usage_error};
use super::{
    CompilerSession, Loaded, ProviderOperation, findings_with_meta, full_finding_max,
    prepare_findings, program_summary, service_response,
};
use crate::progress::{ProgressEvent, ProgressPhase, ProgressUnit};
use crate::record::{RecordOptions, Verdict};
use crate::result::{Envelope, LintResult};

impl CompilerSession {
    pub(super) fn attach_lint_diagnostics(&mut self, loaded: &Loaded) {
        self.progress(ProgressEvent::new(ProgressPhase::Linting));
        let findings = {
            let _span = self.trace.span("lint");
            self.lint_registry().run(&loaded.program, &self.config.lint)
        };
        for finding in findings {
            let mut diagnostic = crate::Diagnostic::carried_error(
                &finding.code,
                crate::Stage::Analysis,
                &finding.message,
            );
            diagnostic.severity = finding.severity;
            diagnostic.span = finding.span.map(|span| {
                crate::diag::source_span(
                    span,
                    super::semantic::span_path(Some(span.file.index() as u64), loaded),
                )
            });
            diagnostic.source = Some(super::loaded_origin(loaded));
            diagnostic.fields.insert(
                "evidence".into(),
                serde_json::json!(finding.evidence.as_str()),
            );
            if let Some(boundedness) = finding.boundedness {
                diagnostic.fields.insert(
                    "boundedness".into(),
                    serde_json::json!(boundedness.as_str()),
                );
            }
            self.diagnostics.push(diagnostic);
        }
    }

    /// `lint` over an already-served snapshot (#1002): the same
    /// pipeline [`Self::lint`] runs — the service's snapshot is the
    /// loaded input, so the `lint` operation and `wright lint` share one
    /// implementation and one verdict.
    pub(crate) fn lint_loaded(
        &mut self,
        loaded: Loaded,
        service: &SemanticService<'_>,
        selection: &crate::select::FindingSelection,
        record: Option<&RecordOptions>,
    ) -> Envelope<LintResult> {
        let want_record = record.is_some_and(RecordOptions::is_active);
        let options = record.cloned();
        let mut captured = None;
        let mut envelope = self.with_loaded(
            "lint",
            |_| Ok(loaded),
            |session, loaded| {
                session.attach_workshop_completeness(&loaded);
                let configured;
                let service = if session.config.lint.rules.is_empty() {
                    service
                } else {
                    configured = service.with_lint_config(session.config.lint.clone());
                    &configured
                };
                let (result, data) =
                    lint_payload(session, &loaded, service, selection, want_record);
                captured = data;
                result
            },
        );
        lint_verdict(&mut envelope, self.config.fail_on);
        apply_lint_record(self, &mut envelope, captured, options);
        envelope
    }

    /// `lint`: load and produce the source identity, program summary, per-rule
    /// id and effective severity, effective configuration, and findings (#98).
    /// Full rule metadata is served by `lintRules` rather than inlined into
    /// every `lint` result (#431).
    ///
    /// Lint rule findings are reported in `result.findings`; frontend and
    /// Workshop semantic-completeness diagnostics remain in the envelope.
    /// Rule enable/disable and severity come from `self.config.lint`, the same
    /// configuration the CLI flags and programmatic consumers set.
    ///
    /// The verdict is the one lint contract (#1002): any `error`-severity
    /// finding yields `ok: false`, `exit: 1`, then the configured
    /// `--fail-on` gate may raise it further — every surface (CLI, serve,
    /// MCP, embedding) reports the same verdict for the same input.
    #[hotpath::measure]
    pub fn lint(&mut self) -> Envelope<LintResult> {
        let options = RecordOptions::from_run(&self.config);
        self.lint_inner(Some(&options))
    }

    /// Lint without record baseline side effects: used by `lint --fix`,
    /// whose own write loop records applied changes separately.
    pub(crate) fn lint_inner(&mut self, record: Option<&RecordOptions>) -> Envelope<LintResult> {
        let want_record = record.is_some_and(RecordOptions::is_active);
        let options = record.cloned();
        let mut captured = None;
        let mut envelope = self.with_loaded(
            "lint",
            |session| session.load_with_operation(ProviderOperation::Compile),
            |session, loaded| {
                session.attach_workshop_completeness(&loaded);
                let shared = session.shared_semantic(&loaded);
                let configured;
                let service = if session.config.lint.rules.is_empty() {
                    &*shared
                } else {
                    configured = shared.with_lint_config(session.config.lint.clone());
                    &configured
                };
                let selection = session.config.selection.clone();
                let (result, data) =
                    lint_payload(session, &loaded, service, &selection, want_record);
                captured = data;
                result
            },
        );
        lint_verdict(&mut envelope, self.config.fail_on);
        apply_lint_record(self, &mut envelope, captured, options);
        envelope
    }
}

/// Build the lint result and, when a baseline request is active, the complete
/// pre-selection finding set paired with its baseline context.
fn lint_payload(
    session: &CompilerSession,
    loaded: &Loaded,
    service: &SemanticService<'_>,
    selection: &crate::select::FindingSelection,
    want_record: bool,
) -> (
    LintResult,
    Option<(crate::record::BaselineContext, BaselineData)>,
) {
    session.progress(ProgressEvent::new(ProgressPhase::SemanticAnalysis));
    let program = program_summary(service, loaded);
    let lint_rules = service_response(service, &Request::LintRules);
    let lint_rule_count = lint_rules
        .pointer("/rules")
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);
    session.progress(ProgressEvent::with_count(
        ProgressPhase::Linting,
        lint_rule_count,
        ProgressUnit::Rules,
    ));
    let (rows, meta) = findings_with_meta(service);
    let prepared = prepare_findings(
        serde_json::Value::Array(rows),
        service,
        loaded,
        session.catalog(),
    );
    let record = want_record.then(|| {
        let entries = crate::record::lint_entries(&prepared, &meta);
        let data = session.baseline_data(entries, loaded.input.identity.clone());
        (session.baseline_context(loaded), data)
    });
    let (findings, findings_meta, outcome) =
        selection.apply_findings_meta(prepared, meta, &crate::select::file_bases(&loaded.input));
    let (rules, config, skipped) = crate::result::split_lint_rules(&lint_rules);
    (
        LintResult {
            input_identity: loaded.input.identity.clone(),
            program,
            rules,
            config,
            findings: serde_json::Value::Array(findings),
            findings_meta,
            skipped,
            selection: outcome,
            fixes: None,
            delta: None,
            next: crate::result::next::list(crate::result::next::LINT),
        },
        record,
    )
}

fn apply_lint_record(
    session: &CompilerSession,
    envelope: &mut Envelope<LintResult>,
    captured: Option<(crate::record::BaselineContext, BaselineData)>,
    options: Option<RecordOptions>,
) {
    let (Some(options), Some((context, data))) = (options, captured) else {
        return;
    };
    let verdict = Verdict {
        ok: envelope.ok,
        exit: envelope.exit,
    };
    match session.apply_baseline_record(&context, "lint", data, verdict, &options) {
        Ok(Some(delta)) => envelope.result.delta = Some(delta),
        Ok(None) => {}
        Err(message) => replace_with_usage_error(envelope, message),
    }
}

/// The one lint verdict (#1002): the complete finding set's highest
/// severity — an `error` yields `ok: false`, `exit: 1` — then the
/// configured `--fail-on` gate applies on top. Both lint entry points
/// (`lint`, `lint_loaded`) resolve their verdict through this so CLI,
/// `serve`, MCP, and embedding cannot diverge.
fn lint_verdict(envelope: &mut Envelope<LintResult>, fail_on: Option<crate::Severity>) {
    let full_max = full_finding_max(&envelope.result.selection, &envelope.result.findings_meta);
    if full_max == Some(crate::Severity::Error) {
        envelope.ok = false;
        envelope.exit = crate::result::exit::SOURCE_ERROR;
    }
    if let Some(threshold) = fail_on {
        envelope.apply_fail_on(threshold, full_max);
    }
}
