use std::collections::HashMap;

use workshop_rs::{Action, Program, Rule, Value};

use super::analysis::Finding;
use super::symbols::{RuleId, ValueId};
use super::traversal::visit_value_tree;
use crate::registry::LOCAL_VALUE_STORED;

/// Canonical identities of client-local values: values whose catalog
/// descriptions state that they depend on the end user and cannot be stored in
/// variables (`Local Player`, `Input Binding String`).
const LOCAL_VALUE_NAMES: &[&str] = &["localPlayer", "inputBindingString"];

struct StoredValue<'a> {
    argument: usize,
    value: &'a Value,
    target: String,
}

fn stored_values(action: &Action) -> Vec<StoredValue<'_>> {
    match action {
        Action::SetGlobalVariable { variable, value } => vec![StoredValue {
            argument: 0,
            value,
            target: format!("global variable `{variable}`"),
        }],
        Action::ModifyGlobalVariable {
            variable, value, ..
        } => vec![StoredValue {
            argument: 0,
            value,
            target: format!("global variable `{variable}`"),
        }],
        Action::SetPlayerVariable {
            variable, value, ..
        } => vec![StoredValue {
            argument: 1,
            value,
            target: format!("player variable `{variable}`"),
        }],
        Action::ModifyPlayerVariable {
            variable, value, ..
        } => vec![StoredValue {
            argument: 1,
            value,
            target: format!("player variable `{variable}`"),
        }],
        Action::AssignMember { value, .. } => vec![StoredValue {
            argument: 1,
            value,
            target: "a variable member".to_string(),
        }],
        Action::Call { name, args } => {
            let (index, target) = match name.as_str() {
                "setGlobalVariableAtIndex" | "modifyGlobalVariableAtIndex" => {
                    (args.len().checked_sub(1), "global variable".to_string())
                }
                "setPlayerVariableAtIndex" | "modifyPlayerVariableAtIndex" => {
                    (args.len().checked_sub(1), "player variable".to_string())
                }
                "chaseAtRate" | "chaseOverTime" => (
                    Some(1),
                    if matches!(args.first(), Some(Value::PlayerVariable { .. })) {
                        "player variable".to_string()
                    } else {
                        "global variable".to_string()
                    },
                ),
                "chasePlayerVariableAtRate" | "chasePlayerVariableOverTime" => {
                    (Some(1), "player variable".to_string())
                }
                _ => return Vec::new(),
            };
            let Some(index) = index else {
                return Vec::new();
            };
            let Some(value) = args.get(index) else {
                return Vec::new();
            };
            vec![StoredValue {
                argument: index,
                value,
                target,
            }]
        }
        _ => Vec::new(),
    }
}

pub(crate) fn local_value_storage_findings(
    program: &Program,
    rule_id: RuleId,
    rule: &Rule,
    dead: &[bool],
    value_ids: &HashMap<usize, ValueId>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (action_id, action) in rule.actions.iter().enumerate() {
        if dead[action_id] {
            continue;
        }
        for stored in stored_values(action) {
            let mut local_values = Vec::new();
            visit_value_tree(stored.value, None, &mut |value, _, path| {
                if let Value::Call { name, .. } = value
                    && LOCAL_VALUE_NAMES.contains(&name.as_str())
                {
                    local_values.push((
                        name.clone(),
                        path.to_vec(),
                        value_ids.get(&(value as *const Value as usize)).copied(),
                    ));
                }
                0
            });
            let mut seen = Vec::new();
            for (name, path, value) in local_values {
                if seen.iter().any(|seen_name| seen_name == &name) {
                    continue;
                }
                let span = program
                    .action_argument_value_span(rule_id, action_id, stored.argument, &path)
                    .or_else(|| program.action_span(rule_id, action_id));
                findings.push(Finding {
                    code: LOCAL_VALUE_STORED.id.into(),
                    severity: LOCAL_VALUE_STORED.default_severity,
                    message: format!(
                        "`{name}` is a local value and cannot be stored in {}; the client rejects the build with \"local values can only be used for visual effects or HUD actions\" (70076)",
                        stored.target
                    ),
                    span,
                    rule: rule_id,
                    action: Some(action_id),
                    value,
                    evidence: LOCAL_VALUE_STORED.evidence,
                    boundedness: None,
                    fix: None,
                    repeated: None,
                });
                seen.push(name);
            }
        }
    }
    findings
}
