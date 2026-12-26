//! `project` is the service's HEAD snapshot: its `findings` and
//! `findingCounts` count the session's effective lint policy, and its
//! `lint`/`check` members carry the verdicts those operations report.

use std::path::{Path, PathBuf};

use wright_driver::service::{ToolRequest, ToolResponse, ToolService};
use wright_driver::{CompilerSession, FindingSelection, InputSpec, SessionConfig, SourceKind};

fn workshop_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tests/fixtures/workshop/synthetic/control-flow.ws")
}

fn result_of(service: &mut ToolService<'_>, request: &ToolRequest) -> serde_json::Value {
    match service.handle(request) {
        ToolResponse::Ok { result } => result,
        ToolResponse::Error { error } => panic!("{request:?} failed: {error:?}"),
    }
}

fn project_and_verdicts(
    lint_config: wright_driver::config::LintConfig,
    context: &str,
) -> serde_json::Value {
    let mut session = CompilerSession::new(SessionConfig {
        input: InputSpec::Path(workshop_path()),
        kind: SourceKind::Workshop,
        lint: lint_config,
        ..SessionConfig::default()
    })
    .unwrap();
    let mut service = ToolService::new(&mut session).unwrap();
    let project = result_of(&mut service, &ToolRequest::Project);
    let lint = result_of(
        &mut service,
        &ToolRequest::Lint {
            selection: FindingSelection::default(),
            all: true,
            baseline: None,
            save_baseline: None,
        },
    );
    let check = result_of(
        &mut service,
        &ToolRequest::Check {
            all: true,
            baseline: None,
            save_baseline: None,
        },
    );
    let counts = &lint["counts"]["findings"];
    assert_eq!(
        project["findings"], counts["total"],
        "{context}: project.findings counts the effective lint set: {project}"
    );
    for key in ["total", "error", "warning", "info"] {
        assert_eq!(
            project["findingCounts"][key], counts[key],
            "{context}: findingCounts.{key} matches lint's counts.findings: {project}"
        );
    }
    assert_eq!(
        project["lint"]["ok"], lint["ok"],
        "{context}: project.lint.ok matches lint's verdict"
    );
    assert_eq!(
        project["lint"]["exit"], lint["exit"],
        "{context}: project.lint.exit matches lint's verdict"
    );
    assert_eq!(
        project["check"]["ok"], check["ok"],
        "{context}: project.check.ok matches check's verdict"
    );
    assert_eq!(
        project["check"]["exit"], check["exit"],
        "{context}: project.check.exit matches check's verdict"
    );
    project
}

#[test]
fn project_reports_the_effective_policy_findings_and_verdicts() {
    let default_project = project_and_verdicts(
        wright_driver::config::LintConfig::default(),
        "default policy",
    );
    assert!(
        default_project["findingCounts"]["warning"]
            .as_u64()
            .is_some_and(|count| count >= 1),
        "the fixture triggers a warning-level finding: {default_project}"
    );
    assert_eq!(default_project["findingCounts"]["error"], 0);
    assert_eq!(default_project["lint"]["ok"], true);
    assert_eq!(default_project["check"]["ok"], true);

    let mut erroring = wright_driver::config::LintConfig::default();
    assert!(erroring.set_severity_by_name("min-wait-loop", "error"));
    let erroring_project = project_and_verdicts(erroring, "min-wait-loop promoted to error");
    assert!(
        erroring_project["findingCounts"]["error"]
            .as_u64()
            .is_some_and(|count| count >= 1),
        "the promoted rule reports an error: {erroring_project}"
    );
    assert_eq!(erroring_project["lint"]["ok"], false);
    assert_eq!(erroring_project["lint"]["exit"], 1);
    assert_eq!(erroring_project["check"]["ok"], false);
    assert_eq!(erroring_project["check"]["exit"], 1);

    let mut disabled = wright_driver::config::LintConfig::default();
    disabled.disable("min-wait-loop");
    let disabled_project = project_and_verdicts(disabled, "min-wait-loop disabled");
    assert_eq!(
        disabled_project["findings"], 0,
        "the disabled rule leaves the effective set: {disabled_project}"
    );
    assert_eq!(disabled_project["findingCounts"]["total"], 0);
    assert!(
        default_project["findings"].as_u64().unwrap() > 0,
        "the default policy reported the rule the disabled policy drops"
    );
}
