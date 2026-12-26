//! Read-side ToolService helpers moved out of `service/mod.rs` so that
//! module stays under the context-size limit: findings, lint (with the
//! baseline record options), and target metadata.

use serde_json::json;

use super::{ToolResponse, ToolService};
use crate::FindingMeta;
use crate::session::{findings_with_meta, select_findings};

impl ToolService<'_> {
    pub(super) fn findings(&self, selection: &crate::select::FindingSelection) -> ToolResponse {
        if let Err(error) = self.selection_check(selection) {
            return ToolResponse::Error { error };
        }
        let (findings, _meta, outcome) = select_findings(
            self.semantic(),
            &self.snapshot().loaded,
            self.session.catalog(),
            selection,
            findings_with_meta(self.semantic()),
        );
        match outcome {
            Some(outcome) => self.ok(json!({ "findings": findings, "selection": outcome })),
            None => self.ok(serde_json::Value::Array(findings)),
        }
    }

    /// Lint through the shared session pipeline (#1002): the session's
    /// `lint` envelope serialized as the response `result`.
    pub(super) fn lint(
        &mut self,
        selection: &crate::select::FindingSelection,
        record: Option<&crate::record::RecordOptions>,
    ) -> (ToolResponse, Vec<FindingMeta>) {
        if let Err(error) = self.selection_check(selection) {
            return (ToolResponse::Error { error }, Vec::new());
        }
        let (loaded, semantic) = self.snapshot_and_semantic();
        let envelope = self
            .session
            .lint_loaded(loaded, &semantic, selection, record);
        if let Some(message) = crate::session::baseline_refusal(&envelope) {
            return (
                ToolResponse::Error {
                    error: super::ToolErrorInfo::new("invalid-selection", message)
                        .with_class(crate::diag::ExitClass::Usage),
                },
                Vec::new(),
            );
        }
        let meta = envelope.result.findings_meta.clone();
        let result = serde_json::to_value(envelope).expect("lint result serializes");
        (self.ok(result), meta)
    }

    pub(super) fn target_metadata(&self) -> serde_json::Value {
        let catalog = self.session.catalog();
        json!({
            "catalogVersion": catalog.catalog_version(),
            "locales": catalog.locales().iter().map(|l| l.to_string()).collect::<Vec<_>>(),
            "actions": catalog.entries_of(workshop_rs::catalog::Kind::Action).count(),
            "values": catalog.entries_of(workshop_rs::catalog::Kind::Value).count(),
            "events": catalog.entries_of(workshop_rs::catalog::Kind::Event).count(),
            "operators": catalog.entries_of(workshop_rs::catalog::Kind::Operator).count(),
            "enumDomains": catalog.enum_domains().map(|domain| json!({
                "domain": domain.domain,
                "members": domain.members.iter().map(|m| m.member.clone()).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }
}
