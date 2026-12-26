use serde_json::{Map, Value, json};

const AGENT_SCHEMA: &str = include_str!("../../../schemas/wright-agent-v1.schema.json");

/// MCP tool annotations (spec `ToolAnnotations`): behavioral hints a host
/// may rely on without calling the tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ToolAnnotations {
    pub(crate) read_only: bool,
    pub(crate) destructive: bool,
    pub(crate) idempotent: bool,
    pub(crate) open_world: bool,
}

impl ToolAnnotations {
    /// The MCP `annotations` object for one tool.
    pub(crate) fn to_json(self) -> Value {
        json!({
            "readOnlyHint": self.read_only,
            "destructiveHint": self.destructive,
            "idempotentHint": self.idempotent,
            "openWorldHint": self.open_world,
        })
    }
}

/// Every MCP-exposed operation is a local read or a validation: it never
/// writes an input file, so a host may treat it as read-only,
/// non-destructive, idempotent, and closed-world.
pub(crate) const READ_ONLY_LOCAL: ToolAnnotations = ToolAnnotations {
    read_only: true,
    destructive: false,
    idempotent: true,
    open_world: false,
};

pub(crate) struct ToolSpec {
    pub(crate) op: &'static str,
    pub(crate) request_def: &'static str,
    pub(crate) drop_fields: &'static [&'static str],
    pub(crate) mcp: bool,
    pub(crate) annotations: ToolAnnotations,
    pub(crate) description: &'static str,
    #[allow(dead_code)]
    pub(crate) result: &'static str,
}

pub(crate) const TOOL_SPECS: &[ToolSpec] = &[
    ToolSpec {
        op: "capabilities",
        request_def: "CapabilitiesRequest",
        drop_fields: &[],
        mcp: false,
        annotations: READ_ONLY_LOCAL,
        description: "The service contract: name and version, the advertised operations, the result-schema map, languages, and profiles.",
        result: "the service contract payload",
    },
    ToolSpec {
        op: "project",
        request_def: "ProjectRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "The loaded canonical program summary: origin, `sourceFiles` (the loaded source paths, entry file first), file count, and counts of variables, subroutines, rules, symbols, and findings under the session's effective lint policy. `findingCounts` splits those findings by severity, `lint` and `check` carry their `ok`/`exit` verdicts, and `record` summarizes stored baselines and recent edit intents when present. Its `snapshot` scopes the numeric ids the program reports.",
        result: "the loaded program's origin, source files, counts, and issuing snapshot",
    },
    ToolSpec {
        op: "rules",
        request_def: "RulesRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "The canonical Workshop rules in the loaded program, optionally narrowed by `rule`, `file`, or `max`; `content` adds each rule's conditions and actions as canonical call trees. `rule` accepts a numeric id, a name, or a `NAME#N` ordinal; a numeric `rule` requires the `snapshot` generation that issued it.",
        result: "the program's rules and issuing snapshot, `selection` joined when a selector or `content` was sent",
    },
    ToolSpec {
        op: "symbols",
        request_def: "SymbolsRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Every symbol in the loaded program, optionally narrowed by `kind` (`globalVariable`, `playerVariable`, `subroutine`, `rule`), `file`, or `max`. Issues the numeric ids other tools accept, scoped by the response's `snapshot`.",
        result: "the program's symbols and issuing snapshot, `selection` joined when `file`/`max` was sent",
    },
    ToolSpec {
        op: "references",
        request_def: "ReferencesRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "References to a symbol, addressed by its numeric id, its `NAME`, or `KIND:NAME`, optionally narrowed by `kind` (`declaration`, `definition`, `read`, `write`, `call`), `rule` (a numeric id, `NAME`, or `NAME#N`), `file`, or `max`. A numeric `symbol` or `rule` requires the `snapshot` generation that issued it.",
        result: "the symbol's usage header, references, and issuing snapshot; `selection` joined when a selector was sent",
    },
    ToolSpec {
        op: "usage",
        request_def: "UsageRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Usage counts for a symbol, addressed by its numeric id, its `NAME`, or `KIND:NAME`. A numeric `symbol` requires the `snapshot` generation that issued it.",
        result: "the symbol's usage counts, its resolved id and kind, and the issuing snapshot",
    },
    ToolSpec {
        op: "cfg",
        request_def: "CfgRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "The control-flow graph of one rule, addressed by its numeric id, `NAME`, or `NAME#N`, optionally narrowed by `kind` (`entry`, `exit`, `block`, `if`, `while`, `for`) or `max`. A numeric `rule` requires the `snapshot` generation that issued it.",
        result: "the rule's control-flow graph plus selection when a selector was sent",
    },
    ToolSpec {
        op: "findings",
        request_def: "FindingsRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "The project's check and analysis findings, optionally narrowed by `severity` (`info`, `warning`, `error`), `rule`, `file`, or `max`.",
        result: "the project's findings and issuing snapshot, `selection` joined when a selector was sent",
    },
    ToolSpec {
        op: "persistentObjects",
        request_def: "PersistentObjectsRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "The program's persistent Workshop object facts.",
        result: "the program's persistent object facts and issuing snapshot",
    },
    ToolSpec {
        op: "lint",
        request_def: "LintRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Lint findings with effective severities, optionally narrowed by `severity` (`info`, `warning`, `error`), `rule`, `file`, or `max`; `all` returns every selected finding and lifts caps. `baseline` compares against a stored `.wright/records` baseline (`delta`), and `saveBaseline` stores the complete finding set.",
        result: "finding counts, selected findings, and the issuing snapshot; `all` lifts the default cap",
    },
    ToolSpec {
        op: "lintRules",
        request_def: "LintRulesRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "The registered lint rules with full metadata and the effective configuration for this project.",
        result: "the registered lint rules, effective configuration, and issuing snapshot",
    },
    ToolSpec {
        op: "callGraph",
        request_def: "CallGraphRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "The subroutine call graph: caller rules mapped to callee subroutines, optionally narrowed by `caller`, `callee`, or `max`.",
        result: "the subroutine call-graph edges, selection-wrapped when a selector was sent",
    },
    ToolSpec {
        op: "costEstimate",
        request_def: "CostEstimateRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Generated-resource cost estimates: exact counts plus findings.",
        result: "generated-resource counts, findings, and the issuing snapshot, `selection` joined when a selector was sent",
    },
    ToolSpec {
        op: "targetMetadata",
        request_def: "TargetMetadataRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Canonical target and catalog metadata used to address edit targets.",
        result: "the canonical target/catalog metadata",
    },
    ToolSpec {
        op: "compile",
        request_def: "CompileRequest",
        drop_fields: &[],
        mcp: false,
        annotations: READ_ONLY_LOCAL,
        description: "Compile the loaded project, write the program to a file, and report status, diagnostics, path and digest. `to` selects the Workshop output locale (e.g. \"en-US\", \"zh-CN\") to convert client-localized text; the input locale is unchanged.",
        result: "the wright-result/v1 compile envelope",
    },
    ToolSpec {
        op: "check",
        request_def: "CheckRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Check the loaded project and report diagnostics. `baseline` compares against a stored diagnostic baseline (`delta`), and `saveBaseline` stores the complete diagnostic set.",
        result: "the wright-result/v1 check envelope",
    },
    ToolSpec {
        op: "analyze",
        request_def: "AnalyzeRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Workshop cost, complexity hotspots, risk indicators, and cross-cutting state, optionally narrowed by `severity` (`info`, `warning`, `error`), `rule`, `file`, or `max`; `all` expands every selected list. The envelope's `snapshot` scopes the ids the report issues.",
        result: "the essential wright-result/v1 analysis report and issuing snapshot",
    },
    ToolSpec {
        op: "inspect",
        request_def: "InspectRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Program overview and leading rule names; `all` returns every rule name. The envelope's `snapshot` scopes the ids the overview issues.",
        result: "the essential wright-result/v1 inspection overview and issuing snapshot",
    },
    ToolSpec {
        op: "validateEditTransaction",
        request_def: "ValidateEditTransactionRequest",
        drop_fields: &["sources"],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Validate and preview a source-edit transaction atomically against the session's project; no filesystem writes. Sources default to the on-disk text. A successful validation with `intent` records a pending project change.",
        result: "the transaction's validation status, diagnostics, and previews when valid",
    },
    ToolSpec {
        op: "providerValidateEdit",
        request_def: "ProviderValidateEditRequest",
        drop_fields: &["documents", "sources"],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Validate a caller-proposed source-edit transaction for a provider-owned language through the provider-backed pipeline: the provider validates each edited document and the edited project is rechecked; no filesystem writes. The document set defaults to the session's loaded project (every member's disk text at version 0, keyed by `file://` URI), so every `edits[].source` must be one of those URIs and each `source_identity` verifies against the member's disk text — errors in any member document block the transaction. A successful validation with `intent` records a pending project change.",
        result: "the provider-validated transaction or a structured refusal",
    },
    ToolSpec {
        op: "editStatements",
        request_def: "EditStatementsRequest",
        drop_fields: &["sources"],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Insert, replace, or delete a raw Workshop rule's `conditions`/`actions` statements with `rule-content-v1` statement nodes — the same shape `rules` returns — instead of composing Workshop source by hand. Every `rule`+`list`+`index` address names a position in the program before any edit; `inputIdentity` must be the current `project` identity and `rule` accepts a numeric id, `NAME`, or `NAME#N`; a numeric `rule` needs the `snapshot` generation that issued it. Returns the assembled source-edit transaction and its validation preview; nothing is written. A successful validation with `intent` records a pending project change.",
        result: "the assembled transaction, the validation status and diagnostics, and its preview when valid",
    },
    ToolSpec {
        op: "lookup",
        request_def: "LookupRequest",
        drop_fields: &[],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Resolve a display name, near spelling, or guess to the language owner's accepted spelling and signature. Use it before writing in an unfamiliar language and when a name is rejected.",
        result: "the ranked matches with owner spellings, signatures, and vocabulary facts",
    },
    ToolSpec {
        op: "listEntries",
        request_def: "ListEntriesRequest",
        drop_fields: &[],
        mcp: false,
        annotations: READ_ONLY_LOCAL,
        description: "List the owner's vocabulary of one kind in owner order, page by page, for editors; agents use `lookup`.",
        result: "one page of entries in the `lookup` entry shape, with the total and the next cursor",
    },
    ToolSpec {
        op: "simulate",
        request_def: "SimulateRequest",
        drop_fields: &["sources"],
        mcp: true,
        annotations: READ_ONLY_LOCAL,
        description: "Simulate the loaded project under `athena` (ADR-0033): send `seconds` for a scenario-free run or an `athena` `scenario` (which owns the simulated time) — never both. `inputIdentity` must be the current `project` identity; a stale one refuses `edit-stale-source`. The loaded program's canonical Workshop text runs — for a source-language project that is the provider-compiled Workshop output.",
        result: "the wright-result/v1 simulate envelope carrying the unchanged `athena` trace — `outcome` (`complete`, `not_modeled` with `construct`/`tick`, or `missing_input`), `logs`, `globals`, `players`, `hud`, `effects`, `timeline`, `missingInputs`, `expectations`",
    },
];

pub(crate) fn schema_defs() -> Map<String, Value> {
    serde_json::from_str::<Value>(AGENT_SCHEMA).expect("committed agent schema parses")["$defs"]
        .as_object()
        .expect("schema $defs")
        .clone()
}

fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for ch in name.chars() {
        if ch.is_uppercase() {
            out.push('_');
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn tool_name(op: &str) -> String {
    format!("wright_{}", snake_case(op))
}

fn collect_refs(value: &Value, defs: &Map<String, Value>, needed: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key == "$ref" {
                    if let Some(name) = child
                        .as_str()
                        .and_then(|reference| reference.strip_prefix("#/$defs/"))
                        && !needed.iter().any(|seen| seen == name)
                    {
                        needed.push(name.to_string());
                        if let Some(def) = defs.get(name) {
                            collect_refs(def, defs, needed);
                        }
                    }
                } else {
                    collect_refs(child, defs, needed);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_refs(item, defs, needed);
            }
        }
        _ => {}
    }
}

pub(crate) fn input_schema(defs: &Map<String, Value>, spec: &ToolSpec, drop: &[&str]) -> Value {
    let request = &defs[spec.request_def];
    let mut properties = request["properties"].clone();
    let object = properties
        .as_object_mut()
        .expect("request properties object");
    object.remove("op");
    for field in drop {
        object.remove(*field);
    }
    let required: Vec<Value> = request["required"]
        .as_array()
        .map(|required| {
            required
                .iter()
                .filter(|name| {
                    name.as_str() != Some("op")
                        && !drop.contains(&name.as_str().unwrap_or_default())
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    });
    if !required.is_empty() {
        schema["required"] = Value::Array(required);
    }
    let mut needed = Vec::new();
    collect_refs(&schema, defs, &mut needed);
    if !needed.is_empty() {
        let mut sub = Map::new();
        for name in needed {
            sub.insert(name.clone(), defs[&name].clone());
        }
        schema["$defs"] = Value::Object(sub);
    }
    schema
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tooldefs::test_support::assert_no_recursive_refs;
    use wright_driver::service::OPERATIONS;

    #[test]
    fn catalog_covers_every_advertised_operation_in_order() {
        let catalog: Vec<&str> = TOOL_SPECS.iter().map(|spec| spec.op).collect();
        assert_eq!(catalog, OPERATIONS, "tool catalog misses an advertised op");
        for spec in TOOL_SPECS {
            let defs = schema_defs();
            assert!(
                defs.contains_key(spec.request_def),
                "{} has no schema def {}",
                spec.op,
                spec.request_def
            );
            assert!(!spec.description.is_empty() && !spec.result.is_empty());
        }
    }

    #[test]
    fn emitted_schemas_have_no_recursive_refs() {
        let defs = schema_defs();
        for spec in TOOL_SPECS {
            assert_no_recursive_refs(&input_schema(&defs, spec, &[]), spec.op);
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use serde_json::Value;
    use std::collections::{HashMap, HashSet};

    pub(crate) fn assert_no_recursive_refs(schema: &Value, context: &str) {
        let mut edges: HashMap<String, HashSet<String>> = HashMap::new();
        fn walk(value: &Value, from: Option<&str>, edges: &mut HashMap<String, HashSet<String>>) {
            match value {
                Value::Object(map) => {
                    for (key, child) in map {
                        if key == "$ref" {
                            if let Some(target) =
                                child.as_str().and_then(|r| r.strip_prefix("#/$defs/"))
                            {
                                edges
                                    .entry(from.unwrap_or("<root>").to_string())
                                    .or_default()
                                    .insert(target.to_string());
                            }
                        } else {
                            walk(child, from, edges);
                        }
                    }
                }
                Value::Array(items) => {
                    for item in items {
                        walk(item, from, edges);
                    }
                }
                _ => {}
            }
        }
        walk(schema, None, &mut edges);
        if let Some(defs) = schema.get("$defs").and_then(Value::as_object) {
            for (name, def) in defs {
                walk(def, Some(name), &mut edges);
            }
        }
        fn visit<'a>(
            node: &'a str,
            edges: &'a HashMap<String, HashSet<String>>,
            path: &mut Vec<&'a str>,
            done: &mut HashSet<&'a str>,
        ) -> Option<Vec<String>> {
            if path.contains(&node) {
                let mut cycle: Vec<String> = path.iter().map(|s| s.to_string()).collect();
                cycle.push(node.to_string());
                return Some(cycle);
            }
            if done.contains(node) {
                return None;
            }
            path.push(node);
            if let Some(targets) = edges.get(node) {
                for target in targets {
                    if let Some(cycle) = visit(target, edges, path, done) {
                        return Some(cycle);
                    }
                }
            }
            path.pop();
            done.insert(node);
            None
        }
        let mut done = HashSet::new();
        for node in edges.keys() {
            assert!(
                visit(node, &edges, &mut Vec::new(), &mut done).is_none(),
                "{context}: recursive $ref cycle through {node}"
            );
        }
    }
}
