//! Baseline delta presentation across the plain, terminal, and GitHub
//! Actions renderers: same summary and capped `new`/`resolved` items, with
//! `--all` lifting the cap and the verdict/exit code unchanged.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const BEFORE: &str = r#"variables {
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
        Else If(Compare(Global.index, ==, 0));
            Set Global Variable(other, 2);
        Else;
            Set Global Variable(other, 3);
        End;
        While(Compare(Global.index, <, 3));
            Wait(0.016);
        End;
    }
}
"#;

const AFTER: &str = r#"variables {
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
        Else;
            Set Global Variable(other, 3);
        End;
        While(Compare(Global.index, <, 3));
            Wait(0.016);
            Wait(0.016);
        End;
    }
}
"#;

fn temp_dir(name: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "wright-delta-render-{name}-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str], envs: &[(&str, &str)]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_wright"));
    command
        .args(args)
        .stdin(Stdio::null())
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("WRIGHT_NO_CACHE")
        .env_remove("GITHUB_STEP_SUMMARY");
    for (key, value) in envs {
        command.env(key, value);
    }
    command.output().expect("wright runs")
}

fn stdout(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn indexed(name: usize) -> String {
    let mut source =
        String::from("variables {\n    global:\n        0: index\n        1: other\n}\n");
    for rule in 0..name {
        source.push_str(&format!(
            r#"rule ("r{rule}") {{
    event {{
        Ongoing - Global;
    }}
    actions {{
        If(Compare(Global.index, ==, 0));
            Set Global Variable(other, 1);
        Else If(Compare(Global.index, ==, 0));
            Set Global Variable(other, 2);
        End;
    }}
}}
"#
        ));
    }
    source
}

#[test]
fn plain_terminal_and_github_summary_render_the_baseline_delta() {
    let dir = temp_dir("surfaces");
    let path = dir.join("p.ws");
    let input = path.to_str().unwrap();
    std::fs::write(&path, BEFORE).unwrap();
    let save = run(&["lint", input, "-f", "json", "--save-baseline", "v1"], &[]);
    assert!(save.status.success(), "{}", stdout(&save));
    std::fs::write(&path, AFTER).unwrap();

    let bare = run(&["lint", input, "--renderer", "plain"], &[]);
    let plain = run(
        &["lint", input, "--baseline", "v1", "--renderer", "plain"],
        &[],
    );
    assert_eq!(
        (plain.status.code(), stdout(&plain).lines().next()),
        (bare.status.code(), stdout(&bare).lines().next()),
        "the delta surface keeps the verdict and exit code"
    );
    let text = stdout(&plain);
    assert!(
        text.contains(
            "delta: reference=baseline:v1 baselineOk=true baselineExit=0 baselineTotal=2 \
             baselineError=0 baselineWarning=2 baselineInfo=0 currentOk=true currentExit=0 \
             currentTotal=1 currentError=0 currentWarning=1 currentInfo=0 new=1 resolved=2 \
             unchanged=0"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "delta-new: warning min-wait-loop at=p.ws:16:9 evidence=static-indicator \
             ruleAddress=duplicates message=\"loop body waits at the workshop minimum rate (matched 2 nodes)\""
        ),
        "{text}"
    );
    assert!(
        text.contains("delta-resolved: warning duplicate-condition at=p.ws:13:39"),
        "{text}"
    );

    let terminal = run(
        &[
            "lint",
            input,
            "--baseline",
            "v1",
            "--renderer",
            "terminal",
            "--color",
            "never",
        ],
        &[("COLUMNS", "100")],
    );
    assert_eq!(terminal.status.code(), bare.status.code());
    let text = stdout(&terminal);
    assert!(text.contains("Baseline comparison"), "{text}");
    assert!(
        text.contains("baseline:v1 · 1 new, 2 resolved, 0 unchanged"),
        "{text}"
    );
    assert!(
        text.contains("baseline: 2 findings (0 errors, 2 warnings, 0 info) · ok, exit 0"),
        "{text}"
    );
    assert!(
        text.contains("current: 1 finding (0 errors, 1 warning, 0 info) · ok, exit 0"),
        "{text}"
    );
    assert!(
        text.contains("warning[min-wait-loop]: loop body waits at the workshop minimum rate"),
        "{text}"
    );
    assert!(text.contains("p.ws:13:39"), "{text}");
    let delta_at = text.find("Baseline comparison").unwrap();
    let next_at = text.find("\nNext\n").unwrap();
    assert!(delta_at < next_at, "the comparison precedes Next: {text}");

    let summary = dir.join("summary.md");
    let github = run(
        &["lint", input, "--baseline", "v1"],
        &[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_STEP_SUMMARY", summary.to_str().unwrap()),
        ],
    );
    assert_eq!(github.status.code(), bare.status.code());
    let stderr = String::from_utf8_lossy(&github.stderr);
    assert!(
        stderr.contains("delta: reference=baseline:v1"),
        "the log group carries the plain records: {stderr}"
    );
    let markdown = std::fs::read_to_string(&summary).unwrap();
    assert!(
        markdown.contains(
            "**Baseline v1**: 2 → 1 findings (errors 0→0, warnings 2→1, info 0→0), \
             exit 0 → 0; 1 new, 2 resolved, 0 unchanged"
        ),
        "{markdown}"
    );
    assert!(
        markdown.contains("- `new` `warning` `min-wait-loop` at `p.ws:16:9`"),
        "{markdown}"
    );
    assert!(
        markdown.contains("- `resolved` `warning` `duplicate-condition` at `p.ws:13:39`"),
        "{markdown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn delta_lists_are_capped_by_default_and_lifted_by_all_in_every_surface() {
    let dir = temp_dir("caps");
    let path = dir.join("p.ws");
    let input = path.to_str().unwrap();
    let clean = "variables {\n    global:\n        0: index\n        1: other\n}\nrule (\"clean\") {\n    event {\n        Ongoing - Global;\n    }\n    actions {\n        Wait(0.016);\n    }\n}\n";
    std::fs::write(&path, clean).unwrap();
    let save = run(
        &["lint", input, "-f", "json", "--save-baseline", "empty"],
        &[],
    );
    assert!(save.status.success());
    let saved: serde_json::Value = serde_json::from_slice(&save.stdout).unwrap();
    if let Some(total) = saved["result"]["counts"]["findings"]["total"].as_u64() {
        assert_eq!(total, 0, "the baseline source has no findings");
    } else {
        assert_eq!(saved["counts"]["findings"]["total"], 0);
    }

    std::fs::write(&path, indexed(25)).unwrap();
    let full = run(&["lint", input, "-f", "json", "--all"], &[]);
    let value: serde_json::Value = serde_json::from_slice(&full.stdout).unwrap();
    let total = value["result"]["counts"]["findings"]["total"]
        .as_u64()
        .or_else(|| value["counts"]["findings"]["total"].as_u64())
        .unwrap();
    assert!(total > 20, "fixture produces more than the cap: {total}");

    let plain = run(
        &["lint", input, "--baseline", "empty", "--renderer", "plain"],
        &[],
    );
    let text = stdout(&plain);
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("delta-new:"))
            .count(),
        20
    );
    assert!(
        text.contains(&format!(
            "truncated: delta.new=20/{total} expand=\"wright lint --all\""
        )),
        "{text}"
    );
    let plain_all = run(
        &[
            "lint",
            input,
            "--baseline",
            "empty",
            "--renderer",
            "plain",
            "--all",
        ],
        &[],
    );
    let text = stdout(&plain_all);
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("delta-new:"))
            .count(),
        total as usize
    );
    assert!(!text.contains("truncated: delta.new="), "{text}");

    let json = run(&["lint", input, "-f", "json", "--baseline", "empty"], &[]);
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let delta = value
        .get("result")
        .and_then(|result| result.get("delta"))
        .unwrap_or(&value["delta"]);
    assert_eq!(delta["new"].as_array().unwrap().len(), 20);
    assert_eq!(delta["truncated"]["new"]["total"], total);
    let json_all = run(
        &["lint", input, "-f", "json", "--baseline", "empty", "--all"],
        &[],
    );
    let value: serde_json::Value = serde_json::from_slice(&json_all.stdout).unwrap();
    let delta = value
        .get("result")
        .and_then(|result| result.get("delta"))
        .unwrap_or(&value["delta"]);
    assert_eq!(delta["new"].as_array().unwrap().len(), total as usize);
    assert!(delta.get("truncated").is_none(), "{delta}");

    let terminal = run(
        &[
            "lint",
            input,
            "--baseline",
            "empty",
            "--renderer",
            "terminal",
            "--color",
            "never",
        ],
        &[("COLUMNS", "100")],
    );
    let text = stdout(&terminal);
    assert!(
        text.contains(&format!("... {} more new (--all)", total - 20)),
        "{text}"
    );
    let terminal_all = run(
        &[
            "lint",
            input,
            "--baseline",
            "empty",
            "--renderer",
            "terminal",
            "--color",
            "never",
            "--all",
        ],
        &[("COLUMNS", "100")],
    );
    let text = stdout(&terminal_all);
    assert!(!text.contains("more new (--all)"), "{text}");

    let summary = dir.join("summary.md");
    let github = run(
        &["lint", input, "--baseline", "empty"],
        &[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_STEP_SUMMARY", summary.to_str().unwrap()),
        ],
    );
    assert!(github.status.success());
    let markdown = std::fs::read_to_string(&summary).unwrap();
    assert!(
        markdown.contains(&format!("- … {} more in the full report", total - 5)),
        "{markdown}"
    );
    let summary_all = dir.join("summary-all.md");
    let github_all = run(
        &["lint", input, "--baseline", "empty", "--all"],
        &[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_STEP_SUMMARY", summary_all.to_str().unwrap()),
        ],
    );
    assert!(github_all.status.success());
    let markdown = std::fs::read_to_string(&summary_all).unwrap();
    assert_eq!(
        markdown.matches("- `new`").count(),
        total as usize,
        "{markdown}"
    );
    assert!(!markdown.contains("more in the full report"), "{markdown}");
    let _ = std::fs::remove_dir_all(&dir);
}

const CHECK_TWO_ERRORS: &str = r#"rule ("x") {
    event {
        Ongoing - Global;
    }
    actions {
        Set Global Variable(A, FutureValueThing(2));
        Set Global Variable(B, AnotherThing(3));
    }
}
"#;

const CHECK_ONE_ERROR: &str = r#"rule ("x") {
    event {
        Ongoing - Global;
    }
    actions {
        Set Global Variable(A, FutureValueThing(2));
    }
}
"#;

const CHECK_CLEAN: &str = r#"rule ("clean") {
    event {
        Ongoing - Global;
    }
    actions {
        Wait(0.016);
    }
}
"#;

#[test]
fn failing_check_renders_the_baseline_delta_on_every_surface() {
    let dir = temp_dir("check-fail");
    let path = dir.join("p.ws");
    let input = path.to_str().unwrap();

    std::fs::write(&path, CHECK_TWO_ERRORS).unwrap();
    let save = run(
        &["check", input, "-f", "json", "--save-baseline", "two"],
        &[],
    );
    assert_eq!(save.status.code(), Some(1), "{}", stdout(&save));

    std::fs::write(&path, CHECK_ONE_ERROR).unwrap();
    let compare = run(&["check", input, "-f", "json", "--baseline", "two"], &[]);
    assert_eq!(compare.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&compare.stdout).unwrap();
    let delta = &value["result"]["delta"];
    assert_eq!(delta["reference"], "baseline:two");
    assert_eq!(delta["new"], serde_json::json!([]));
    let resolved = delta["resolved"].as_array().unwrap();
    assert_eq!(resolved.len(), 1, "{value}");
    assert_eq!(resolved[0]["severity"], "error");
    assert_eq!(
        resolved[0]["code"], "workshop.unknown-value.anotherthing",
        "{value}"
    );

    let bare = run(&["check", input, "--renderer", "plain"], &[]);
    let plain = run(
        &["check", input, "--baseline", "two", "--renderer", "plain"],
        &[],
    );
    assert_eq!(plain.status.code(), Some(1));
    assert_eq!(plain.status.code(), bare.status.code());
    let text = stdout(&plain);
    assert!(
        text.contains(
            "delta: reference=baseline:two baselineOk=false baselineExit=1 \
             baselineTotal=2 baselineError=2 baselineWarning=0 baselineInfo=0 \
             currentOk=false currentExit=1 currentTotal=1 currentError=1 \
             currentWarning=0 currentInfo=0 new=0 resolved=1 unchanged=1"
        ),
        "{text}"
    );
    assert!(
        text.contains("delta-resolved: error workshop.unknown-value.anotherthing"),
        "{text}"
    );
    assert!(!text.contains("delta-new:"), "{text}");

    let terminal = run(
        &[
            "check",
            input,
            "--baseline",
            "two",
            "--renderer",
            "terminal",
            "--color",
            "never",
        ],
        &[("COLUMNS", "100")],
    );
    assert_eq!(terminal.status.code(), Some(1));
    let text = stdout(&terminal);
    assert!(text.contains("Baseline comparison"), "{text}");
    assert!(
        text.contains("baseline:two · 0 new, 1 resolved, 1 unchanged"),
        "{text}"
    );
    assert!(
        text.contains("baseline: 2 diagnostics (2 errors, 0 warnings, 0 info) · failed, exit 1"),
        "{text}"
    );
    assert!(
        text.contains("current: 1 diagnostic (1 error, 0 warnings, 0 info) · failed, exit 1"),
        "{text}"
    );
    assert!(
        text.contains("error[workshop.unknown-value.anotherthing]"),
        "{text}"
    );

    let summary = dir.join("summary.md");
    let github = run(
        &["check", input, "--baseline", "two"],
        &[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_STEP_SUMMARY", summary.to_str().unwrap()),
        ],
    );
    assert_eq!(github.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&github.stderr);
    assert!(
        stderr.contains("delta: reference=baseline:two"),
        "the log group carries the plain records: {stderr}"
    );
    assert!(
        stderr.contains("delta-resolved: error workshop.unknown-value.anotherthing"),
        "{stderr}"
    );
    let markdown = std::fs::read_to_string(&summary).unwrap();
    assert!(
        markdown.contains(
            "**Baseline two**: 2 → 1 diagnostics (errors 2→1, warnings 0→0, info 0→0), \
             exit 1 → 1; 0 new, 1 resolved, 1 unchanged"
        ),
        "{markdown}"
    );
    assert!(
        markdown.contains("- `resolved` `error` `workshop.unknown-value.anotherthing`"),
        "{markdown}"
    );

    // A baseline saved clean reports the error as new on the failing run.
    std::fs::write(&path, CHECK_CLEAN).unwrap();
    let clean = run(
        &["check", input, "-f", "json", "--save-baseline", "clean"],
        &[],
    );
    assert_eq!(clean.status.code(), Some(0), "{}", stdout(&clean));
    std::fs::write(&path, CHECK_ONE_ERROR).unwrap();
    let compare = run(&["check", input, "-f", "json", "--baseline", "clean"], &[]);
    assert_eq!(compare.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&compare.stdout).unwrap();
    let delta = &value["result"]["delta"];
    assert_eq!(delta["resolved"], serde_json::json!([]));
    let new = delta["new"].as_array().unwrap();
    assert_eq!(new.len(), 1, "{value}");
    assert_eq!(new[0]["code"], "workshop.unknown-value.futurevaluething");
    let plain = run(
        &["check", input, "--baseline", "clean", "--renderer", "plain"],
        &[],
    );
    assert_eq!(plain.status.code(), Some(1));
    let text = stdout(&plain);
    assert!(
        text.contains("delta-new: error workshop.unknown-value.futurevaluething"),
        "{text}"
    );
    assert!(!text.contains("delta-resolved:"), "{text}");
    let terminal = run(
        &[
            "check",
            input,
            "--baseline",
            "clean",
            "--renderer",
            "terminal",
            "--color",
            "never",
        ],
        &[("COLUMNS", "100")],
    );
    assert_eq!(terminal.status.code(), Some(1));
    let text = stdout(&terminal);
    assert!(text.contains("Baseline comparison"), "{text}");
    assert!(
        text.contains("baseline:clean · 1 new, 0 resolved, 0 unchanged"),
        "{text}"
    );
    assert!(
        text.contains("error[workshop.unknown-value.futurevaluething]"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
