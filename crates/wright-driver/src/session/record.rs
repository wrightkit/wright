//! Session glue for the project record store: baseline context and keys,
//! the effective lint-policy fingerprint, and recording validated edits.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{CompilerSession, Loaded};
use crate::record::{
    self, BaselineContext, BaselinePayload, ChangeStatus, Counts, Entry, RecordEnvironment,
    RecordOptions, Verdict,
};
use crate::{Diagnostic, sha256_hex};

/// The complete set of findings or diagnostics a baseline run compares and
/// can save, captured before presentation selection or capping.
#[derive(Debug, Clone)]
pub(crate) struct BaselineData {
    pub(crate) input_identity: String,
    pub(crate) entries: Vec<Entry>,
    pub(crate) counts: Counts,
}

impl CompilerSession {
    /// The current session's policy fingerprint: Wright version, effective
    /// lint configuration (sorted keys), and the content of local rule
    /// paths. A baseline saved under another policy is unusable.
    pub(crate) fn policy_fingerprint(&self) -> String {
        let mut paths = Vec::new();
        for path in &self.config.lint_rule_paths {
            let absolute = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            paths.push(json!({
                "path": absolute.to_string_lossy(),
                "digest": rule_path_digest(&absolute),
            }));
        }
        let value = json!({
            "version": crate::result::DRIVER_VERSION,
            "lint": serde_json::to_value(&self.config.lint).unwrap_or(Value::Null),
            "rulePaths": paths,
        });
        sha256_hex(record::canonical_json(&value).as_bytes())
    }

    pub(crate) fn baseline_context(&self, loaded: &Loaded) -> BaselineContext {
        let locale = Self::locale_for(loaded).to_string();
        let key = record::baseline_key(
            loaded.input.path.as_deref(),
            loaded.input.kind.as_str(),
            &locale,
            self.config.profile.as_str(),
            &self.policy_fingerprint(),
        );
        BaselineContext {
            root: loaded.input.root.clone(),
            key,
        }
    }

    /// Compare against and/or save the stored baseline for `kind` (`lint`
    /// or `check`), using the final command verdict.
    pub(crate) fn apply_baseline_record(
        &self,
        context: &BaselineContext,
        kind: &str,
        data: BaselineData,
        verdict: Verdict,
        options: &RecordOptions,
    ) -> Result<Option<Value>, String> {
        if !options.is_active() {
            return Ok(None);
        }
        let environment = RecordEnvironment::from_env(self.config.run.no_cache);
        let current = BaselinePayload {
            input_identity: data.input_identity,
            verdict,
            counts: data.counts,
            entries: data.entries,
        };
        record::apply_baseline(context, kind, options, environment, current)
    }

    pub(crate) fn project_record_json(&self, loaded: &Loaded) -> Option<Value> {
        if RecordEnvironment::from_env(self.config.run.no_cache).disabled {
            return None;
        }
        let context = self.baseline_context(loaded);
        record::project_record(&context)
    }

    fn edit_root(&self) -> Option<PathBuf> {
        self.loaded
            .as_ref()
            .map(|loaded| loaded.input.root.clone())
            .or_else(|| {
                crate::edit::resolve_edit_input(&self.config)
                    .ok()
                    .map(|resolved| resolved.root)
            })
    }

    /// Record a validated-but-not-yet-applied transaction carrying the
    /// caller's intent. Applied status follows when the previewed source
    /// identities match disk.
    pub(crate) fn record_pending_edit(
        &self,
        kind: &str,
        intent: Option<&str>,
        transaction: &crate::edit::EditTransaction,
        previews: &[crate::edit::SourcePreview],
    ) {
        if intent.is_none_or(|intent| intent.trim().is_empty())
            || RecordEnvironment::from_env(self.config.run.no_cache).disabled
        {
            return;
        }
        let Some(root) = self.edit_root() else {
            return;
        };
        let value = serde_json::to_value(transaction).ok();
        let _ = record::record_change(
            &root,
            kind,
            ChangeStatus::Pending,
            intent,
            transaction.edits.len(),
            value.as_ref(),
            previews,
        );
    }

    /// Record transactions the tool applied itself (`lint --fix --write`).
    pub(crate) fn record_applied_edit(
        &self,
        root: &Path,
        kind: &str,
        transaction: &crate::edit::EditTransaction,
        previews: &[crate::edit::SourcePreview],
    ) {
        if RecordEnvironment::from_env(self.config.run.no_cache).disabled {
            return;
        }
        let value = serde_json::to_value(transaction).ok();
        record::record_change(
            root,
            kind,
            ChangeStatus::Applied,
            None,
            transaction.edits.len(),
            value.as_ref(),
            previews,
        );
    }

    pub(crate) fn baseline_data(
        &self,
        entries: Vec<Entry>,
        input_identity: String,
    ) -> BaselineData {
        let counts = record::counts(&entries);
        BaselineData {
            input_identity,
            entries,
            counts,
        }
    }
}

/// Baseline-failure replacement for an envelope: the command's own result is
/// discarded and the refusal carries the usage class.
pub(crate) fn replace_with_usage_error<T: Default + serde::Serialize>(
    envelope: &mut crate::result::Envelope<T>,
    message: String,
) {
    envelope.ok = false;
    envelope.exit = crate::result::exit::USAGE;
    envelope.diagnostics = vec![Diagnostic::usage_error(
        "invalid-selection",
        crate::Stage::Analysis,
        message,
    )];
    envelope.selection = None;
    envelope.gated = false;
    envelope.result = T::default();
    envelope.comparison = None;
}

fn rule_path_digest(path: &Path) -> String {
    let Ok(metadata) = std::fs::metadata(path) else {
        return "missing".to_string();
    };
    if metadata.is_file() {
        return std::fs::read(path)
            .map(|bytes| sha256_hex(&bytes))
            .unwrap_or_else(|_| "unreadable".to_string());
    }
    if !metadata.is_dir() {
        return "other".to_string();
    }
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            if path.is_dir() {
                walk(&path, base, out);
            } else if let Ok(bytes) = std::fs::read(&path) {
                out.push((relative, sha256_hex(&bytes)));
            }
        }
    }
    let mut files = Vec::new();
    walk(path, path, &mut files);
    let mut material = String::new();
    for (name, digest) in files {
        material.push_str(&name);
        material.push(':');
        material.push_str(&digest);
        material.push('\n');
    }
    sha256_hex(material.as_bytes())
}

impl CompilerSession {
    /// Check with explicit record baseline options. `None` performs no
    /// record side effect (used by `project` for its verdict).
    pub(crate) fn check_with_record(
        &mut self,
        record_options: Option<&RecordOptions>,
    ) -> crate::result::Envelope<crate::result::CheckResult> {
        let want_record = record_options.is_some_and(RecordOptions::is_active);
        let options = record_options.cloned();
        let mut captured = None;
        let mut envelope = self.with_loaded(
            "check",
            |session| session.load_with_operation(super::ProviderOperation::Check),
            |session, loaded| {
                session.progress(crate::progress::ProgressEvent::new(
                    crate::progress::ProgressPhase::SemanticAnalysis,
                ));
                session.attach_workshop_completeness(&loaded);
                session.attach_lint_diagnostics(&loaded);
                if want_record {
                    let entries = crate::record::check_entries(&session.diagnostics);
                    let data = session.baseline_data(entries, loaded.input.identity.clone());
                    captured = Some((session.baseline_context(&loaded), data));
                }
                crate::result::CheckResult {
                    program: Some(super::semantic::check_program_summary(&loaded)),
                    delta: None,
                    next: crate::result::next::list(crate::result::next::CHECK),
                }
            },
        );
        if let Some(options) = options
            && let Some((context, data)) = captured
        {
            let verdict = Verdict {
                ok: envelope.ok,
                exit: envelope.exit,
            };
            match self.apply_baseline_record(&context, "check", data, verdict, &options) {
                Ok(Some(delta)) => envelope.result.delta = Some(delta),
                Ok(None) => {}
                Err(message) => replace_with_usage_error(&mut envelope, message),
            }
        }
        envelope
    }
}

/// The baseline usage refusal a session envelope carries, when its failure
/// came from a baseline control rather than the input itself.
pub(crate) fn baseline_refusal<T: serde::Serialize>(
    envelope: &crate::result::Envelope<T>,
) -> Option<String> {
    if envelope.exit != crate::result::exit::USAGE {
        return None;
    }
    envelope
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code == "invalid-selection"
                && (diagnostic.message.starts_with("unknown baseline")
                    || diagnostic.message.starts_with("cannot use baseline")
                    || diagnostic.message.starts_with("invalid baseline name"))
        })
        .map(|diagnostic| diagnostic.message.clone())
}
