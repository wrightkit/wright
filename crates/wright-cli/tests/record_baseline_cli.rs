use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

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
        Else If(Compare(Global.index, ==, 0));
            Set Global Variable(other, 2);
        Else;
            Set Global Variable(other, 3);
        End;
        While(Compare(Global.index, <, 3));
            Set Global Variable(other, Distance Between(Position Of(Event Player), Vector(0, 0, 0)));
            Wait(0.016, Ignore Condition);
        End;
    }
}
"#;

fn temp_workshop(text: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "wright-cli-record-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("program.ws");
    std::fs::write(&path, text).unwrap();
    path
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_wright"))
        .args(args)
        .stdin(Stdio::null())
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("WRIGHT_NO_CACHE")
        .output()
        .expect("wright runs")
}

fn run_env(args: &[&str], key: &str, value: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_wright"))
        .args(args)
        .stdin(Stdio::null())
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("WRIGHT_NO_CACHE")
        .env(key, value)
        .output()
        .expect("wright runs")
}

fn json(output: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "not JSON ({error}): stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn cli_lint_and_check_baselines_report_delta_and_usage_errors() {
    let path = temp_workshop(SOURCE);
    let input = path.to_str().unwrap();
    let save = run(&["lint", input, "-f", "json", "--save-baseline", "v1"]);
    assert!(
        save.status.success(),
        "{}",
        String::from_utf8_lossy(&save.stderr)
    );
    let saved = json(&save);
    let total = saved["result"]["counts"]["findings"]["total"]
        .as_u64()
        .unwrap();
    assert!(total > 0);
    let first_code = saved["result"]["findings"][0]["code"]
        .as_str()
        .unwrap()
        .to_string();

    // A line shift alone compares unchanged.
    let shifted = format!("\n\n{SOURCE}");
    std::fs::write(&path, &shifted).unwrap();
    let same = run(&["lint", input, "-f", "json", "--baseline", "v1"]);
    assert_eq!(same.status.code(), Some(0));
    let value = json(&same);
    let delta = &value["result"]["delta"];
    assert_eq!(delta["reference"], "baseline:v1");
    assert_eq!(delta["unchanged"], total);
    assert_eq!(delta["new"], serde_json::json!([]));
    assert_eq!(delta["resolved"], serde_json::json!([]));

    // A different policy invalidates the record outside CI.
    let mismatch = run(&[
        "lint",
        input,
        "-f",
        "json",
        "--baseline",
        "v1",
        "--disable-rule",
        &first_code,
    ]);
    assert_eq!(mismatch.status.code(), Some(2));
    let value = json(&mismatch);
    assert!(
        value["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("unknown baseline 'v1'"),
        "{value}"
    );

    // Unknown and invalid baseline names are usage errors outside CI.
    let unknown = run(&["check", input, "-f", "json", "--baseline", "missing"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&unknown.stderr).contains("unknown baseline 'missing'")
            || json(&unknown)["diagnostics"][0]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("unknown baseline 'missing'")
    );
    let invalid = run(&["lint", input, "-f", "json", "--save-baseline", "../x"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&invalid.stderr).contains("invalid baseline name")
            || json(&invalid)["diagnostics"][0]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("invalid baseline name")
    );

    // WRIGHT_NO_CACHE leaves .wright untouched and reports disabled caching.
    let dir = path.parent().unwrap();
    std::fs::remove_dir_all(dir.join(".wright")).unwrap();
    let disabled = run_env(
        &["lint", input, "-f", "json", "--save-baseline", "off"],
        "WRIGHT_NO_CACHE",
        "1",
    );
    assert!(disabled.status.success());
    assert!(!dir.join(".wright").exists());

    // Under CI an unknown baseline degrades silently to the bare result.
    let bare = run(&["lint", input, "-f", "json"]);
    let ci = run_env(
        &["lint", input, "-f", "json", "--baseline", "missing"],
        "CI",
        "true",
    );
    assert_eq!(ci.status.code(), bare.status.code());
    assert_eq!(json(&ci), json(&bare));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cli_check_baseline_saves_and_compares_diagnostics() {
    let path = temp_workshop(SOURCE);
    let input = path.to_str().unwrap();
    let save = run(&["check", input, "-f", "json", "--save-baseline", "base"]);
    assert!(
        save.status.success(),
        "{}",
        String::from_utf8_lossy(&save.stderr)
    );
    let baseline = json(&save);
    let total = baseline["diagnostics"].as_array().map_or(0, Vec::len);

    std::fs::write(
        &path,
        format!("{SOURCE}\nrule (\"extra\") {{\n    event {{ Ongoing - Global; }}\n    actions {{ While(True); Set Global Variable(index, 1); End; }}\n}}\n"),
    )
    .unwrap();
    let compare = run(&["check", input, "-f", "json", "--baseline", "base"]);
    assert_eq!(compare.status.code(), Some(0));
    let value = json(&compare);
    let delta = &value["result"]["delta"];
    assert_eq!(delta["reference"], "baseline:base");
    assert_eq!(delta["baseline"]["total"], total);
    assert!(!delta["new"].as_array().unwrap().is_empty(), "{value}");
    let _ = std::fs::remove_dir_all(Path::new(input).parent().unwrap());
}
