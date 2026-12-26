use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use wright_driver::edit::{EditRange, EditTransaction, SourceEdit};
use wright_driver::service::{ToolRequest, ToolResponse, ToolService};
use wright_driver::{
    CompilerSession, InputSpec, SessionConfig, SourceKind, config::RunOptions, input_identity,
};

const SOURCE: &str = r#"variables {
    global:
        0: index
        1: other
}
rule ("duplicates") {
    event {
        Ongoing - Global;
    }
    actions {
        If(Compare(Global.index, ==, 0));
            Set Global Variable(other, 1);
        Else If(Compare(Global.index, ==, 1));
            Set Global Variable(other, 2);
        Else If(Compare(Global.index, ==, 0));
            Set Global Variable(other, 3);
        Else;
            Set Global Variable(other, 4);
        End;
        While(Compare(Global.index, <, 3));
            Set Global Variable(other, Distance Between(Position Of(Event Player), Vector(0, 0, 0)));
            Set Global Variable(index, Distance Between(Position Of(Event Player), Vector(0, 0, 0)));
            Wait(0.016, Ignore Condition);
        End;
    }
}
"#;

fn temp_workshop(text: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "wright-record-baseline-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("program.ws");
    std::fs::write(&path, text).unwrap();
    path
}

fn session(path: &Path, run: RunOptions) -> CompilerSession {
    CompilerSession::new(SessionConfig {
        input: InputSpec::Path(path.to_path_buf()),
        kind: SourceKind::Workshop,
        run,
        ..SessionConfig::default()
    })
    .unwrap()
}

fn save_baseline(name: &str) -> RunOptions {
    RunOptions {
        save_baseline: Some(name.to_string()),
        ..Default::default()
    }
}

fn compare_baseline(name: &str) -> RunOptions {
    RunOptions {
        baseline: Some(name.to_string()),
        ..Default::default()
    }
}

#[test]
fn lint_baseline_reports_new_and_resolved_findings_and_ignores_line_shifts() {
    let path = temp_workshop(SOURCE);
    let baseline = session(&path, save_baseline("v1")).lint();
    assert!(baseline.ok, "baseline lint: {:?}", baseline.diagnostics);
    let baseline_total = baseline.result.findings.as_array().unwrap().len();
    assert!(baseline_total > 0, "fixture produces findings");
    assert!(baseline.result.delta.is_none(), "saving alone has no delta");
    assert!(
        path.parent()
            .unwrap()
            .join(".wright/records/lint-baseline-v1.json")
            .exists()
    );

    // Moving lines must not manufacture new findings.
    let shifted = format!("\n\n\n{SOURCE}");
    std::fs::write(&path, &shifted).unwrap();
    let same = session(&path, compare_baseline("v1")).lint();
    let delta = same.result.delta.expect("delta for usable baseline");
    assert_eq!(delta["reference"], "baseline:v1");
    assert_eq!(delta["unchanged"], baseline_total);
    assert_eq!(delta["new"], json!([]));
    assert_eq!(delta["resolved"], json!([]));
    assert_eq!(delta["baseline"]["total"], baseline_total);
    assert_eq!(delta["current"]["total"], baseline_total);

    // Add one new duplicate-condition rule.
    let extra = r#"
rule ("extra") {
    event {
        Ongoing - Global;
    }
    actions {
        If(Compare(Global.index, ==, 0));
            Wait(1, Abort When False);
        Else If(Compare(Global.index, ==, 0));
            Wait(1, Abort When False);
        Else;
            Wait(1, Abort When False);
        End;
    }
}
"#;
    let grown = format!("{SOURCE}{extra}");
    std::fs::write(&path, &grown).unwrap();
    let compared = session(&path, compare_baseline("v1")).lint();
    let delta = compared.result.delta.expect("delta for grown program");
    let new = delta["new"].as_array().unwrap();
    assert!(!new.is_empty(), "new findings reported: {delta}");
    assert_eq!(delta["resolved"], json!([]));
    assert_eq!(delta["unchanged"], baseline_total);
    assert!(
        new.iter()
            .all(|item| item.get("code").is_some() && item.get("message").is_some())
    );
    // Comparison never changes the verdict or exit code.
    let plain = session(&path, RunOptions::default()).lint();
    assert_eq!((compared.ok, compared.exit), (plain.ok, plain.exit));

    // Save the grown set and compare the smaller source against it.
    let grown_baseline = session(&path, save_baseline("v2")).lint();
    let grown_total = grown_baseline.result.findings.as_array().unwrap().len();
    std::fs::write(&path, SOURCE).unwrap();
    let shrunk = session(&path, compare_baseline("v2")).lint();
    let delta = shrunk.result.delta.expect("delta for shrunk program");
    assert_eq!(delta["new"], json!([]));
    assert_eq!(
        delta["resolved"].as_array().unwrap().len(),
        grown_total - baseline_total
    );
    assert_eq!(delta["unchanged"], baseline_total);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn lint_and_check_baselines_are_separate_and_project_summarizes_records() {
    let path = temp_workshop(SOURCE);
    let check = session(&path, save_baseline("base")).check();
    assert!(check.ok, "check diagnostics: {:?}", check.diagnostics);
    let check_total = check.diagnostics.len();
    assert_eq!(check.result.delta, None);

    let lint = session(&path, save_baseline("base")).lint();
    assert!(lint.ok);
    let mut service_session = session(&path, RunOptions::default());
    let mut service = ToolService::new(&mut service_session).unwrap();
    let project = match service.handle(&ToolRequest::Project) {
        ToolResponse::Ok { result } => result,
        ToolResponse::Error { error } => panic!("project failed: {error:?}"),
    };
    let baselines = project["record"]["baselines"].as_array().unwrap();
    assert!(
        baselines
            .iter()
            .any(|b| b["kind"] == "check" && b["name"] == "base")
    );
    assert!(
        baselines
            .iter()
            .any(|b| b["kind"] == "lint" && b["name"] == "base")
    );

    // Compare check diagnostics through the agent request fields.
    std::fs::write(&path, format!("{}{}", SOURCE, extra_diagnostic_rule())).unwrap();
    let checked = match service.handle(&ToolRequest::Check {
        all: false,
        baseline: Some("base".into()),
        save_baseline: None,
    }) {
        ToolResponse::Ok { result } => result,
        ToolResponse::Error { error } => panic!("check failed: {error:?}"),
    };
    let delta = &checked["result"]["delta"];
    assert_eq!(delta["reference"], "baseline:base");
    assert_eq!(delta["baseline"]["ok"], true);
    assert_eq!(delta["baseline"]["total"], check_total);
    assert!(delta["current"]["total"].as_u64().unwrap() >= check_total as u64);
    assert!(delta["new"].as_array().is_some());

    // Lint through the agent request fields returns the essential payload with delta.
    let linted = match service.handle(&ToolRequest::Lint {
        selection: Default::default(),
        all: true,
        baseline: Some("base".into()),
        save_baseline: None,
    }) {
        ToolResponse::Ok { result } => result,
        ToolResponse::Error { error } => panic!("lint failed: {error:?}"),
    };
    assert_eq!(linted["delta"]["reference"], "baseline:base");
    assert!(linted["delta"]["new"].as_array().is_some());
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

fn extra_diagnostic_rule() -> &'static str {
    r#"
rule ("added") {
    event {
        Ongoing - Global;
    }
    actions {
        While(True);
            Set Global Variable(index, 1);
        End;
    }
}
"#
}

#[test]
fn unknown_baseline_is_reported_as_a_usageless_refusal_in_ci_and_disabled_cache_writes_nothing() {
    let path = temp_workshop(SOURCE);
    let dir = path.parent().unwrap();
    let unknown = session(&path, compare_baseline("missing")).lint();
    // Under CI (GitHub Actions sets CI=true) a missing baseline degrades
    // silently; outside CI it replaces the result with a usage refusal.
    if std::env::var("CI")
        .ok()
        .is_some_and(|v| !matches!(v.to_ascii_lowercase().as_str(), "" | "0" | "false" | "no"))
    {
        assert!(unknown.result.delta.is_none());
    } else {
        assert_eq!(unknown.exit, 2);
        assert_eq!(unknown.diagnostics[0].code, "invalid-selection");
        assert!(
            unknown.diagnostics[0]
                .message
                .contains("unknown baseline 'missing'")
        );
    }
    let disabled = session(
        &path,
        RunOptions {
            save_baseline: Some("off".into()),
            no_cache: true,
            ..Default::default()
        },
    )
    .lint();
    assert!(disabled.ok);
    assert!(!dir.join(".wright/records/lint-baseline-off.json").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn validated_edit_with_intent_is_recorded_and_promoted_once_applied() {
    let source = "rule (\"a\") {\nevent { Ongoing - Global; }\nactions {\nWait(1, Abort When False);\n}\n}\n";
    let path = temp_workshop(source);
    let dir = path.parent().unwrap();
    let line = "Wait(1, Abort When False);";
    let end_col = line.chars().count() as u32 + 1;
    let key = path.to_string_lossy().into_owned();
    let transaction = EditTransaction {
        edits: vec![SourceEdit {
            edit_kind: "edit".to_string(),
            source: key.clone(),
            source_identity: input_identity(source),
            range: EditRange {
                start_line: 4,
                start_col: 1,
                end_line: 4,
                end_col,
            },
            new_text: "Wait(2, Abort When False);".to_string(),
        }],
    };
    let mut session = session(&path, RunOptions::default());
    let mut service = ToolService::new(&mut session).unwrap();

    // A failed validation records nothing.
    let mut bad = transaction.clone();
    bad.edits[0].source_identity = input_identity("different");
    let refused = match service.handle(&ToolRequest::ValidateEdit {
        sources: Some(std::collections::BTreeMap::from([(
            key.clone(),
            source.to_string(),
        )])),
        transaction: bad,
        intent: Some("broken".into()),
    }) {
        ToolResponse::Ok { result } => result,
        ToolResponse::Error { error } => panic!("validation failed: {error:?}"),
    };
    assert_eq!(refused["ok"], false);
    let project = match service.handle(&ToolRequest::Project) {
        ToolResponse::Ok { result } => result,
        _ => panic!(),
    };
    assert!(project.get("record").is_none() || project["record"]["changes"] == json!([]));

    let validated = match service.handle(&ToolRequest::ValidateEdit {
        sources: Some(std::collections::BTreeMap::from([(
            key.clone(),
            source.to_string(),
        )])),
        transaction,
        intent: Some("slow the wait down".into()),
    }) {
        ToolResponse::Ok { result } => result,
        ToolResponse::Error { error } => panic!("validation failed: {error:?}"),
    };
    assert_eq!(validated["ok"], true, "{validated}");
    let preview = &validated["preview"][0];
    let new_text = preview["new_text"].as_str().unwrap().to_string();

    let project = match service.handle(&ToolRequest::Project) {
        ToolResponse::Ok { result } => result,
        _ => panic!(),
    };
    let changes = project["record"]["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{project}");
    assert_eq!(changes[0]["status"], "pending");
    assert_eq!(changes[0]["intent"], "slow the wait down");
    assert_eq!(changes[0]["kind"], "edit");
    assert_eq!(changes[0]["edits"], 1);
    assert_eq!(changes[0]["sources"], json!(["program.ws"]));

    // Applying the previewed text promotes the entry.
    std::fs::write(&path, &new_text).unwrap();
    let project = match service.handle(&ToolRequest::Project) {
        ToolResponse::Ok { result } => result,
        _ => panic!(),
    };
    let changes = project["record"]["changes"].as_array().unwrap();
    assert_eq!(changes[0]["status"], "applied", "{project}");
    assert_eq!(changes[0]["intent"], "slow the wait down");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lint_fix_write_records_applied_fixes() {
    let path = temp_workshop(SOURCE);
    let dir = path.parent().unwrap();
    let mut compiler = session(&path, RunOptions::default());
    let envelope = compiler.lint_fix(true);
    assert!(
        envelope
            .result
            .fixes
            .as_ref()
            .is_some_and(|fixes| !fixes.is_empty()),
        "fixture has fixable findings"
    );
    let record: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(".wright/records/changes.json")).expect("changes file"),
    )
    .unwrap();
    let changes = record["changes"].as_array().unwrap();
    assert!(!changes.is_empty());
    assert!(
        changes
            .iter()
            .any(|change| change["kind"] == "lint-fix" && change["status"] == "applied"),
        "{record}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn project_skips_record_reads_and_promotions_when_cache_is_disabled() {
    let source = "rule (\"a\") {\nevent { Ongoing - Global; }\nactions {\nWait(1, Abort When False);\n}\n}\n";
    let path = temp_workshop(source);
    let dir = path.parent().unwrap();
    let line = "Wait(1, Abort When False);";
    let end_col = line.chars().count() as u32 + 1;
    let key = path.to_string_lossy().into_owned();
    let transaction = EditTransaction {
        edits: vec![SourceEdit {
            edit_kind: "edit".to_string(),
            source: key.clone(),
            source_identity: input_identity(source),
            range: EditRange {
                start_line: 4,
                start_col: 1,
                end_line: 4,
                end_col,
            },
            new_text: "Wait(2, Abort When False);".to_string(),
        }],
    };
    let mut compiler = session(&path, RunOptions::default());
    let mut service = ToolService::new(&mut compiler).unwrap();
    let validated = match service.handle(&ToolRequest::ValidateEdit {
        sources: Some(std::collections::BTreeMap::from([(
            key.clone(),
            source.to_string(),
        )])),
        transaction,
        intent: Some("slow the wait down".into()),
    }) {
        ToolResponse::Ok { result } => result,
        ToolResponse::Error { error } => panic!("validation failed: {error:?}"),
    };
    let new_text = validated["preview"][0]["new_text"]
        .as_str()
        .unwrap()
        .to_string();
    std::fs::write(&path, new_text).unwrap();
    let changes = dir.join(".wright/records/changes.json");
    let before = std::fs::read_to_string(&changes).unwrap();
    assert!(before.contains("\"pending\""), "{before}");

    for no_cache in [true, false] {
        let mut compiler = session(
            &path,
            RunOptions {
                no_cache,
                ..Default::default()
            },
        );
        let mut service = ToolService::new(&mut compiler).unwrap();
        let project = match service.handle(&ToolRequest::Project) {
            ToolResponse::Ok { result } => result,
            ToolResponse::Error { error } => panic!("project failed: {error:?}"),
        };
        let after = std::fs::read_to_string(&changes).unwrap();
        if no_cache {
            assert!(
                project.get("record").is_none(),
                "a disabled cache reports no record: {project}"
            );
            assert_eq!(after, before, "a disabled cache never writes changes.json");
        } else {
            assert_eq!(project["record"]["changes"][0]["status"], "applied");
            assert!(after.contains("\"applied\""), "{after}");
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}
