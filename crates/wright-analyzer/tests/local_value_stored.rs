use std::sync::Arc;

use serde_json::Value;
use workshop_rs::catalog::{Catalog, Locale};
use workshop_rs::parser;
use wright_analyzer::registry::{LintConfig, LintRegistry};
use wright_analyzer::service::{Origin, SemanticService};

fn service_for_source(source: &str) -> SemanticService<'static> {
    let catalog = Catalog::builtin_ref().unwrap();
    let program = parser::parse_with_context(source, catalog, &Locale::new("en-US"), catalog)
        .unwrap_or_else(|error| panic!("Workshop source must parse: {error}"));
    SemanticService::with_shared_program(
        Arc::new(program),
        Origin {
            kind: "workshop".to_string(),
            locale: Some(Locale::new("en-US").to_string()),
        },
        LintConfig::default(),
        Arc::new(LintRegistry::default()),
    )
}

fn local_value_findings(service: &SemanticService<'_>) -> Vec<Value> {
    let response: Value =
        serde_json::from_str(&service.handle_json(
            &serde_json::to_string(&serde_json::json!({"op": "getFindings"})).unwrap(),
        ))
        .unwrap();
    assert!(
        response.get("error").is_none(),
        "query must succeed: {response}"
    );
    response["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|finding| finding["code"] == "local-value-stored")
        .cloned()
        .collect()
}

#[test]
fn local_values_stored_in_variables_are_rejected_as_errors() {
    let source = r#"
variables {
    global:
        0: storage
    player:
        0: playerStorage
}
rule ("local value stored") {
    event {
        Ongoing - Global;
    }
    actions {
        Set Global Variable(storage, Local Player);
        Modify Global Variable(storage, Append To Array, Custom String("{0}{1}", Input Binding String(Button(Primary Fire)), Input Binding String(Button(Interact))));
        Set Player Variable(Event Player, playerStorage, Local Player);
        Set Global Variable At Index(storage, 0, Input Binding String(Button(Interact)));
        Modify Player Variable At Index(Event Player, playerStorage, 0, Append To Array, Local Player);
        Chase Player Variable At Rate(Event Player, playerStorage, Local Player, 1, Destination And Rate);
        Chase Global Variable Over Time(storage, Local Player, 1, Destination And Duration);
        Chase Player Variable Over Time(Event Player, playerStorage, Input Binding String(Button(Primary Fire)), 1, Destination And Duration);
        Set Global Variable(storage, Custom String("{0}", Local Player));
        Modify Player Variable(Event Player, playerStorage, Append To Array, Custom String("{0}\n{1}", If-Then-Else(Compare(0, ==, 0), Input Binding String(Button(Primary Fire)), Input Binding String(Button(Secondary Fire))), "desc"));
    }
}
rule ("local value only outside stores") {
    event {
        Ongoing - Global;
    }
    conditions {
        Compare(Local Player, !=, Null);
    }
    actions {
        Create HUD Text(Event Player, Custom String("{0}", Input Binding String(Button(Primary Fire))), Null, Null, Top, 0, Color(White), Null, Null, Visible To and String, Default Visibility);
        Set Global Variable(storage, Position Of(Event Player));
        Set Player Variable(Local Player, playerStorage, 1);
    }
}
"#;
    let stored = local_value_findings(&service_for_source(source));
    assert_eq!(
        stored.len(),
        10,
        "one finding per local value identity per variable-writing action: {stored:?}"
    );
    assert!(stored.iter().all(|finding| {
        finding["severity"] == "error" && finding["evidence"] == "runtime-validated"
    }));
    let actions: Vec<_> = stored
        .iter()
        .map(|finding| finding["action"].as_u64().unwrap())
        .collect();
    assert_eq!(actions, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert!(
        stored[0]["message"]
            .as_str()
            .unwrap()
            .contains("`localPlayer` is a local value")
    );
    assert!(
        stored[0]["message"]
            .as_str()
            .unwrap()
            .contains("global variable `storage`")
    );
    assert!(
        stored[1]["message"]
            .as_str()
            .unwrap()
            .contains("`inputBindingString` is a local value"),
        "two occurrences in one store yield one finding: {stored:?}"
    );
    assert!(
        stored[2]["message"]
            .as_str()
            .unwrap()
            .contains("player variable `playerStorage`")
    );
    assert!(
        stored
            .iter()
            .all(|finding| finding["action"].as_u64().unwrap() < 10),
        "the clean rule's HUD action, condition, non-stored player argument, and \
         plain value must not be reported: {stored:?}"
    );
}
