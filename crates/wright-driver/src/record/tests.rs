use super::*;

fn payload(entries: &[(&str, Severity, &str)], verdict: Verdict) -> BaselinePayload {
    let entries: Vec<Entry> = entries
        .iter()
        .map(|(signature, severity, item)| Entry {
            signature: (*signature).to_string(),
            severity: *severity,
            item: json!(item),
        })
        .collect();
    let counts = counts(&entries);
    BaselinePayload {
        input_identity: "identity".into(),
        verdict,
        counts,
        entries,
    }
}

#[test]
fn delta_matches_duplicates_as_a_multiset() {
    let baseline = payload(
        &[
            ("a", Severity::Warning, "a1"),
            ("a", Severity::Warning, "a2"),
            ("b", Severity::Info, "b1"),
        ],
        Verdict { ok: true, exit: 0 },
    );
    let current = payload(
        &[
            ("a", Severity::Warning, "a1"),
            ("a", Severity::Warning, "a2"),
            ("a", Severity::Warning, "a3"),
        ],
        Verdict { ok: true, exit: 0 },
    );
    let delta = compare(&baseline, &current, "v1");
    assert_eq!(delta["reference"], "baseline:v1");
    assert_eq!(delta["unchanged"], 2);
    assert_eq!(delta["new"], json!(["a3"]));
    assert_eq!(delta["resolved"], json!(["b1"]));
    assert_eq!(delta["baseline"]["total"], 3);
    assert_eq!(delta["current"]["total"], 3);
}

#[test]
fn apply_baseline_round_trips_and_rejects_a_different_key_or_policy() {
    let root = std::env::temp_dir().join(format!("wright-record-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let context = BaselineContext {
        root: root.clone(),
        key: "key-a".into(),
    };
    let env = RecordEnvironment {
        ci: false,
        disabled: false,
    };
    let save = RecordOptions {
        baseline: None,
        save_baseline: Some("v1".into()),
    };
    let data = payload(
        &[("a", Severity::Warning, "a1")],
        Verdict { ok: true, exit: 0 },
    );
    assert!(apply_baseline(&context, "lint", &save, env, data.clone()).is_ok());
    let compare_opts = RecordOptions {
        baseline: Some("v1".into()),
        save_baseline: None,
    };
    let delta = apply_baseline(
        &context,
        "lint",
        &compare_opts,
        env,
        payload(
            &[("b", Severity::Error, "b1")],
            Verdict { ok: false, exit: 1 },
        ),
    )
    .expect("usable baseline")
    .expect("delta");
    assert_eq!(delta["new"], json!(["b1"]));
    assert_eq!(delta["resolved"], json!(["a1"]));
    assert_eq!(delta["unchanged"], 0);

    let other = BaselineContext {
        root: root.clone(),
        key: "key-b".into(),
    };
    assert!(apply_baseline(&other, "lint", &compare_opts, env, data.clone()).is_err());
    let ci_env = RecordEnvironment {
        ci: true,
        disabled: false,
    };
    assert!(
        apply_baseline(&other, "lint", &compare_opts, ci_env, data.clone())
            .expect("CI degrades silently")
            .is_none()
    );
    assert!(apply_baseline(&context, "lint", &compare_opts, env, data).is_ok());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn records_are_ignored_when_disabled_or_corrupt() {
    let root = std::env::temp_dir().join(format!("wright-record-test2-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let context = BaselineContext {
        root: root.clone(),
        key: "key".into(),
    };
    let env = RecordEnvironment {
        ci: false,
        disabled: false,
    };
    let save = RecordOptions {
        baseline: None,
        save_baseline: Some("v1".into()),
    };
    let data = payload(&[], Verdict { ok: true, exit: 0 });
    let disabled = RecordEnvironment {
        ci: false,
        disabled: true,
    };
    assert!(apply_baseline(&context, "lint", &save, disabled, data.clone()).is_ok());
    assert!(!root.join(".wright").exists());
    apply_baseline(&context, "lint", &save, env, data.clone()).unwrap();
    let path = record_dir(&root).join("lint-baseline-v1.json");
    fs::write(&path, "not json").unwrap();
    let compare = RecordOptions {
        baseline: Some("v1".into()),
        save_baseline: None,
    };
    assert!(apply_baseline(&context, "lint", &compare, env, data.clone()).is_err());
    let ci = RecordEnvironment {
        ci: true,
        disabled: false,
    };
    assert!(
        apply_baseline(&context, "lint", &compare, ci, data)
            .expect("corrupt record is absent")
            .is_none()
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn pending_change_becomes_applied_only_when_the_preview_identity_matches() {
    let root = std::env::temp_dir().join(format!("wright-record-test3-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let source = root.join("main.ws");
    fs::create_dir_all(&root).unwrap();
    fs::write(&source, "rule(\"a\") {}").unwrap();
    let new_text = "rule(\"a\") { }";
    let preview = SourcePreview {
        source: source.to_string_lossy().into_owned(),
        new_text: new_text.to_string(),
        source_identity: input_identity(new_text),
    };
    assert!(record_change(
        &root,
        "edit",
        ChangeStatus::Pending,
        Some("intent text"),
        1,
        None,
        &[preview],
    ));
    let context = BaselineContext {
        root: root.clone(),
        key: "key".into(),
    };
    let before = project_record(&context).expect("summary");
    assert_eq!(before["changes"][0]["status"], "pending");
    assert_eq!(before["changes"][0]["intent"], "intent text");
    fs::write(&source, new_text).unwrap();
    let after = project_record(&context).expect("summary");
    assert_eq!(after["changes"][0]["status"], "applied");
    assert!(source.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn baseline_names_reject_paths() {
    assert!(valid_baseline_name("task-1_a.b").is_ok());
    assert!(valid_baseline_name("").is_err());
    assert!(valid_baseline_name("../escape").is_err());
    assert!(valid_baseline_name("a/b").is_err());
    assert!(valid_baseline_name(&"x".repeat(65)).is_err());
}
