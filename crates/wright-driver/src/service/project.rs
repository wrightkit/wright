use serde_json::json;

use super::ToolService;

impl ToolService<'_> {
    /// The HEAD snapshot of the served program: its shape and the
    /// effective-lint-policy finding counts, plus the `lint` and `check`
    /// verdicts those operations report for the same session and input.
    /// The findings and lint verdict come from the shared lint pipeline
    /// (#1002), so a configured policy (`--lint-config`, `--disable-rule`,
    /// `--rule-severity`, rule files) cannot make `project` disagree with
    /// `lint`; the check verdict comes from the session's `check`
    /// workflow. Both workflows drain the session diagnostics they
    /// compute into their own envelopes, leaving the snapshot untouched.
    pub(super) fn project(&mut self) -> serde_json::Value {
        let (loaded, semantic) = self.snapshot_and_semantic();
        let lint = self
            .session
            .lint_loaded(loaded.clone(), &semantic, &Default::default(), None);
        let findings_meta = &lint.result.findings_meta;
        let count = |severity: crate::diag::Severity| {
            findings_meta
                .iter()
                .filter(|meta| meta.severity == severity)
                .count()
        };
        let check = self.session.check_with_record(None);
        let total = findings_meta.len();
        let mut value = json!({
            "origin": { "kind": loaded.origin.kind, "locale": loaded.origin.locale },
            "inputIdentity": loaded.input.identity, "files": loaded.source_files.len().max(1),
            "sourceFiles": loaded.source_files.as_slice(), "globalVariables": loaded.program.global_variables.len(),
            "playerVariables": loaded.program.player_variables.len(), "subroutines": loaded.program.subroutines.len(),
            "rules": loaded.program.rules.len(), "symbols": self.semantic().symbol_count(),
            "findings": total,
            "findingCounts": {
                "total": total,
                "error": count(crate::diag::Severity::Error),
                "warning": count(crate::diag::Severity::Warning),
                "info": count(crate::diag::Severity::Info),
            },
            "lint": { "ok": lint.ok, "exit": lint.exit },
            "check": { "ok": check.ok, "exit": check.exit },
            "settings": loaded.program.settings.as_ref().map(super::settings::settings_json),
        });
        if let Some(record) = self.session.project_record_json(&loaded) {
            value["record"] = record;
        }
        value
    }
}
