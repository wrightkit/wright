use std::path::PathBuf;

use wright_driver::service::{ToolRequest, ToolResponse, ToolService};
use wright_driver::{CompilerSession, InputSpec, SessionConfig, SourceKind};

fn result_of(service: &mut ToolService<'_>, request: &ToolRequest) -> serde_json::Value {
    match service.handle(request) {
        ToolResponse::Ok { result } => result,
        ToolResponse::Error { error } => panic!("{request:?} failed: {error:?}"),
    }
}

fn temp_workshop(name: &str, text: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "wright-driver-profile-references-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn short_circuit_folds_preserve_occurrences_for_references() {
    let path = temp_workshop(
        "or-fold.ws",
        "variables\n{\n    global:\n        0: g\n}\n\nrule (\"r\")\n{\n    conditions\n    {\n        Or(True, Global.g) == True;\n    }\n    actions\n    {\n        Wait(1, Abort When False);\n    }\n}\n",
    );
    let query = |profile: wright_driver::Profile| {
        let mut session = CompilerSession::new(SessionConfig {
            input: InputSpec::Path(path.clone()),
            kind: SourceKind::Workshop,
            profile,
            ..SessionConfig::default()
        })
        .expect("session creates");
        let mut service = ToolService::new(&mut session).expect("service");
        result_of(
            &mut service,
            &ToolRequest::References {
                snapshot: None,
                symbol: "g".into(),
                kind: None,
                rule: None,
                file: None,
                max: None,
                all: true,
            },
        )
    };

    let off_references = query(wright_driver::Profile::Off);
    let compat_references = query(wright_driver::Profile::Compat);
    assert_eq!(
        compat_references, off_references,
        "references see the same occurrences under both profiles"
    );
    assert!(
        off_references["references"]
            .as_array()
            .expect("reference list")
            .iter()
            .any(|reference| reference["kind"] == "read"),
        "the Or-folded operand keeps its authored read: {off_references:?}"
    );
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
