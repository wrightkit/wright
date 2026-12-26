//! Project record store for agent-facing baselines and validated edit
//! intents. Records live under `.wright/records/` beside the ADR-0027 run
//! cache. They are local convenience state: every filesystem failure is
//! swallowed, corrupt or incompatible records are treated as absent, and a
//! comparison never changes a command's verdict or exit code.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Severity;
use crate::diag::Diagnostic;
use crate::edit::SourcePreview;
use crate::input::{decode_source_text, sha256_hex};
use crate::input_identity;

const RECORD_VERSION: u32 = 1;
const RECORD_DIR: &str = ".wright";
const RECORDS_DIR: &str = "records";
const CHANGES_FILE: &str = "changes.json";
const MAX_CHANGES: usize = 20;
const MAX_PENDING: usize = 8;
const MAX_INTENT_CHARS: usize = 500;
const MAX_NAME_LEN: usize = 64;

/// Whether the process runs under CI and whether caching is disabled —
/// the same environment rules the run cache uses (ADR-0027, ADR-0030).
#[derive(Debug, Clone, Copy)]
pub(crate) struct RecordEnvironment {
    pub(crate) ci: bool,
    pub(crate) disabled: bool,
}

impl RecordEnvironment {
    pub(crate) fn from_env(no_cache: bool) -> Self {
        let ci = std::env::var("CI").ok().is_some_and(|value| truthy(&value));
        let env_no_cache = std::env::var("WRIGHT_NO_CACHE")
            .ok()
            .is_some_and(|value| !value.is_empty());
        Self {
            ci,
            disabled: no_cache || env_no_cache,
        }
    }
}

fn truthy(value: &str) -> bool {
    !matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "" | "0" | "false" | "no"
    )
}

/// Baseline controls on a `check` or `lint` run: compare against a stored
/// record and/or save the current complete result under a name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RecordOptions {
    pub(crate) baseline: Option<String>,
    pub(crate) save_baseline: Option<String>,
}

impl RecordOptions {
    pub(crate) fn is_active(&self) -> bool {
        self.baseline.is_some() || self.save_baseline.is_some()
    }

    pub(crate) fn from_run(config: &crate::SessionConfig) -> Self {
        Self {
            baseline: config.run.baseline.clone(),
            save_baseline: config.run.save_baseline.clone(),
        }
    }
}

/// The project-root/key pair a baseline record is stored and matched under.
#[derive(Debug, Clone)]
pub(crate) struct BaselineContext {
    pub(crate) root: PathBuf,
    pub(crate) key: String,
}

/// A baseline identity key: resolved input path, input kind, locale,
/// profile, and the effective lint-policy fingerprint.
pub(crate) fn baseline_key(
    input_path: Option<&Path>,
    kind: &str,
    locale: &str,
    profile: &str,
    policy: &str,
) -> String {
    let path = input_path
        .map(|path| {
            path.canonicalize()
                .unwrap_or_else(|_| path.to_path_buf())
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| "<stdin>".to_string());
    let material = format!("{path}|{kind}|{locale}|{profile}|{policy}");
    sha256_hex(material.as_bytes())[..16].to_string()
}

/// A stable canonical form for hashing JSON with sorted object keys.
pub(crate) fn canonical_json(value: &Value) -> String {
    fn write(value: &Value, out: &mut String) {
        match value {
            Value::Object(object) => {
                let mut keys: Vec<&String> = object.keys().collect();
                keys.sort();
                out.push('{');
                for (index, key) in keys.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(*key).unwrap_or_default());
                    out.push(':');
                    write(&object[*key], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
        }
    }
    let mut out = String::new();
    write(value, &mut out);
    out
}

/// The complete result a baseline record captures.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BaselinePayload {
    pub(crate) input_identity: String,
    pub(crate) verdict: Verdict,
    pub(crate) counts: Counts,
    pub(crate) entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Verdict {
    pub(crate) ok: bool,
    pub(crate) exit: u8,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Counts {
    pub(crate) total: usize,
    pub(crate) error: usize,
    pub(crate) warning: usize,
    pub(crate) info: usize,
}

/// One finding or diagnostic in a baseline: a semantic signature that
/// ignores source positions plus the compact row shown in a delta.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) signature: String,
    pub(crate) severity: Severity,
    pub(crate) item: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredRecord {
    version: u32,
    kind: String,
    name: String,
    key: String,
    payload: Value,
}

fn record_dir(root: &Path) -> PathBuf {
    root.join(RECORD_DIR).join(RECORDS_DIR)
}

fn valid_baseline_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && !name.contains("..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if valid {
        Ok(())
    } else {
        Err(format!(
            "invalid baseline name '{name}': use 1-{MAX_NAME_LEN} characters of letters, digits, '.', '_' or '-'"
        ))
    }
}

fn signature(value: &Value) -> String {
    sha256_hex(canonical_json(value).as_bytes())[..32].to_string()
}

fn location(span: &Value) -> Option<String> {
    let path = span.get("path")?.as_str()?;
    let start = span.get("start")?;
    Some(format!(
        "{path}:{}:{}",
        start.get("line")?.as_u64()?,
        start.get("col")?.as_u64()?
    ))
}

fn selected_fields(value: &Value, keys: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    for key in keys {
        if let Some(field) = value.get(*key).filter(|field| !field.is_null()) {
            out.insert((*key).to_string(), field.clone());
        }
    }
    out
}

/// Build baseline entries from lint finding rows with resolved span paths.
pub(crate) fn lint_entries(rows: &[Value], meta: &[crate::FindingMeta]) -> Vec<Entry> {
    rows.iter()
        .zip(meta.iter())
        .map(|(row, meta)| {
            let semantic = selected_fields(
                row,
                &[
                    "code",
                    "message",
                    "evidence",
                    "boundedness",
                    "repeated",
                    "ruleAddress",
                ],
            );
            let mut item = Map::new();
            for key in [
                "code",
                "severity",
                "message",
                "evidence",
                "boundedness",
                "repeated",
                "ruleAddress",
            ] {
                if let Some(field) = row.get(key).filter(|field| !field.is_null()) {
                    item.insert(key.to_string(), field.clone());
                }
            }
            if let Some(span) = row.get("span")
                && let Some(location) = location(span)
            {
                item.insert("location".to_string(), json!(location));
            }
            Entry {
                signature: signature(&Value::Object(semantic)),
                severity: meta.severity,
                item: Value::Object(item),
            }
        })
        .collect()
}

/// Build baseline entries from check diagnostics. The signature keeps the
/// diagnostic identity and structured fields but drops the span, so a
/// diagnostic that only moved lines stays unchanged.
pub(crate) fn check_entries(diagnostics: &[Diagnostic]) -> Vec<Entry> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let value = serde_json::to_value(diagnostic).unwrap_or(Value::Null);
            let mut object = value.as_object().cloned().unwrap_or_default();
            let span = object.remove("span");
            let location = span.as_ref().and_then(location);
            let signature_value = Value::Object(object.clone());
            if let Some(location) = location {
                object.insert("location".to_string(), json!(location));
            }
            Entry {
                signature: signature(&signature_value),
                severity: diagnostic.severity,
                item: Value::Object(object),
            }
        })
        .collect()
}

pub(crate) fn counts(entries: &[Entry]) -> Counts {
    let count = |severity: Severity| entries.iter().filter(|e| e.severity == severity).count();
    Counts {
        total: entries.len(),
        error: count(Severity::Error),
        warning: count(Severity::Warning),
        info: count(Severity::Info),
    }
}

fn diff(baseline: &[Entry], current: &[Entry]) -> (Vec<Value>, Vec<Value>, usize) {
    let mut remaining: HashMap<&str, usize> = HashMap::new();
    for entry in baseline {
        *remaining.entry(entry.signature.as_str()).or_default() += 1;
    }
    let mut new = Vec::new();
    let mut unchanged = 0usize;
    for entry in current {
        match remaining.get_mut(entry.signature.as_str()) {
            Some(count) if *count > 0 => {
                *count -= 1;
                unchanged += 1;
            }
            _ => new.push(entry.item.clone()),
        }
    }
    let mut resolved = Vec::new();
    for entry in baseline {
        if let Some(count) = remaining.get_mut(entry.signature.as_str())
            && *count > 0
        {
            *count -= 1;
            resolved.push(entry.item.clone());
        }
    }
    (new, resolved, unchanged)
}

fn verdict_json(verdict: Verdict, counts: &Counts) -> Value {
    json!({
        "ok": verdict.ok,
        "exit": verdict.exit,
        "total": counts.total,
        "error": counts.error,
        "warning": counts.warning,
        "info": counts.info,
    })
}

fn compare(payload: &BaselinePayload, current: &BaselinePayload, name: &str) -> Value {
    let (new, resolved, unchanged) = diff(&payload.entries, &current.entries);
    json!({
        "reference": format!("baseline:{name}"),
        "baseline": verdict_json(payload.verdict, &payload.counts),
        "current": verdict_json(current.verdict, &current.counts),
        "new": new,
        "resolved": resolved,
        "unchanged": unchanged,
    })
}

fn read_record(dir: &Path, file: &str) -> Option<StoredRecord> {
    let text = fs::read_to_string(dir.join(file)).ok()?;
    let record: StoredRecord = serde_json::from_str(&text).ok()?;
    (record.version == RECORD_VERSION).then_some(record)
}

fn write_atomic(dir: &Path, file: &str, value: &Value) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!(".{file}.tmp-{}", std::process::id()));
    let bytes = match serde_json::to_vec(value) {
        Ok(bytes) => bytes,
        Err(_) => return,
    };
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, dir.join(file));
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

fn baseline_file(kind: &str, name: &str) -> String {
    format!("{kind}-baseline-{name}.json")
}

/// Compare against the requested baseline (when usable) and record the
/// current result under the requested save name. Returns the delta, or the
/// usage-error message outside CI when an explicit baseline is unusable.
pub(crate) fn apply_baseline(
    context: &BaselineContext,
    kind: &str,
    options: &RecordOptions,
    environment: RecordEnvironment,
    current: BaselinePayload,
) -> Result<Option<Value>, String> {
    if let Some(name) = &options.baseline {
        valid_baseline_name(name)?;
    }
    if let Some(name) = &options.save_baseline {
        valid_baseline_name(name)?;
    }
    if environment.disabled {
        if let Some(name) = &options.baseline
            && !environment.ci
        {
            return Err(format!(
                "cannot use baseline '{name}': caching is disabled (--no-cache or WRIGHT_NO_CACHE)"
            ));
        }
        return Ok(None);
    }
    let dir = record_dir(&context.root);
    let mut delta = None;
    if let Some(name) = &options.baseline {
        let usable = read_record(&dir, &baseline_file(kind, name)).and_then(|record| {
            let expected_kind = format!("{kind}-baseline");
            if record.kind != expected_kind || record.key != context.key {
                return None;
            }
            serde_json::from_value::<BaselinePayload>(record.payload).ok()
        });
        match usable {
            Some(payload) => delta = Some(compare(&payload, &current, name)),
            None if !environment.ci => {
                return Err(format!(
                    "unknown baseline '{name}': no usable {kind} baseline under .wright/records for this input, locale, profile, and lint policy"
                ));
            }
            None => {}
        }
    }
    if let Some(name) = &options.save_baseline {
        let record = StoredRecord {
            version: RECORD_VERSION,
            kind: format!("{kind}-baseline"),
            name: name.clone(),
            key: context.key.clone(),
            payload: serde_json::to_value(&current).unwrap_or(Value::Null),
        };
        if let Ok(value) = serde_json::to_value(&record) {
            write_atomic(&dir, &baseline_file(kind, name), &value);
        }
    }
    Ok(delta)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ChangeStatus {
    Pending,
    Applied,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangePreview {
    source: String,
    identity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangeEntry {
    id: u64,
    status: ChangeStatus,
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    intent: Option<String>,
    edits: usize,
    sources: Vec<String>,
    previews: Vec<ChangePreview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transaction: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangeFile {
    version: u32,
    next_id: u64,
    changes: Vec<ChangeEntry>,
}

impl Default for ChangeFile {
    fn default() -> Self {
        Self {
            version: RECORD_VERSION,
            next_id: 1,
            changes: Vec::new(),
        }
    }
}

fn read_changes(dir: &Path) -> ChangeFile {
    let parsed = fs::read_to_string(dir.join(CHANGES_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<ChangeFile>(&text).ok());
    match parsed {
        Some(file) if file.version == RECORD_VERSION => file,
        _ => ChangeFile::default(),
    }
}

fn write_changes(dir: &Path, file: &ChangeFile) {
    if let Ok(value) = serde_json::to_value(file) {
        write_atomic(dir, CHANGES_FILE, &value);
    }
}

fn normalize_source(root: &Path, source: &str) -> String {
    let uri_path = crate::source_provider::provider_uri_path(source);
    let path = PathBuf::from(uri_path);
    let candidate = if path.is_absolute() || path.exists() {
        path
    } else {
        root.join(path)
    };
    fs::canonicalize(&candidate)
        .unwrap_or(candidate)
        .to_string_lossy()
        .into_owned()
}

fn display_source(root: &Path, normalized: &str) -> String {
    let path = Path::new(normalized);
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    path.strip_prefix(&canonical)
        .or_else(|_| path.strip_prefix(root))
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn sanitized_intent(intent: Option<&str>) -> Option<String> {
    let intent = intent?.trim();
    if intent.is_empty() {
        return None;
    }
    Some(intent.chars().take(MAX_INTENT_CHARS).collect())
}

fn preview_refs(root: &Path, previews: &[SourcePreview]) -> (Vec<String>, Vec<ChangePreview>) {
    let mut sources = Vec::new();
    let mut out = Vec::new();
    for preview in previews {
        let source = normalize_source(root, &preview.source);
        let display = display_source(root, &source);
        if !sources.contains(&display) {
            sources.push(display);
        }
        out.push(ChangePreview {
            source,
            identity: preview.source_identity.clone(),
        });
    }
    (sources, out)
}

/// Append one validated or applied edit transaction to the project change
/// record. Returns `true` when the record was written.
pub(crate) fn record_change(
    root: &Path,
    kind: &str,
    status: ChangeStatus,
    intent: Option<&str>,
    edits: usize,
    transaction: Option<&Value>,
    previews: &[SourcePreview],
) -> bool {
    let dir = record_dir(root);
    let mut file = read_changes(&dir);
    let (sources, previews) = preview_refs(root, previews);
    let entry = ChangeEntry {
        id: file.next_id,
        status,
        kind: kind.to_string(),
        intent: sanitized_intent(intent),
        edits,
        sources,
        previews,
        transaction: transaction.cloned(),
    };
    file.next_id += 1;
    file.changes.push(entry);
    while file
        .changes
        .iter()
        .filter(|change| change.status == ChangeStatus::Pending)
        .count()
        > MAX_PENDING
        && let Some(index) = file
            .changes
            .iter()
            .position(|change| change.status == ChangeStatus::Pending)
    {
        file.changes.remove(index);
    }
    while file.changes.len() > MAX_CHANGES {
        file.changes.remove(0);
    }
    write_changes(&dir, &file);
    true
}

fn is_applied(change: &ChangeEntry) -> bool {
    !change.previews.is_empty()
        && change.previews.iter().all(|preview| {
            fs::read(&preview.source)
                .is_ok_and(|bytes| input_identity(&decode_source_text(&bytes)) == preview.identity)
        })
}

/// Promote pending changes whose previewed sources now match disk.
fn reconcile_changes(root: &Path) -> ChangeFile {
    let dir = record_dir(root);
    let mut file = read_changes(&dir);
    let mut changed = false;
    for change in &mut file.changes {
        if change.status == ChangeStatus::Pending && is_applied(change) {
            change.status = ChangeStatus::Applied;
            changed = true;
        }
    }
    if changed {
        write_changes(&dir, &file);
    }
    file
}

/// Compact project record summary for `project`: usable baselines for this
/// input/policy plus recent changes (newest first). `None` when the project
/// has neither.
pub(crate) fn project_record(context: &BaselineContext) -> Option<Value> {
    let dir = record_dir(&context.root);
    let mut baselines = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(String::from) else {
                continue;
            };
            if !name.ends_with(".json") || !name.contains("-baseline-") || name == CHANGES_FILE {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(record) = serde_json::from_str::<StoredRecord>(&text) else {
                continue;
            };
            if record.version != RECORD_VERSION || record.key != context.key {
                continue;
            }
            let Some(kind) = record.kind.strip_suffix("-baseline") else {
                continue;
            };
            let Ok(payload) = serde_json::from_value::<BaselinePayload>(record.payload) else {
                continue;
            };
            baselines.push(json!({
                "kind": kind,
                "name": record.name,
                "verdict": payload.verdict,
                "counts": payload.counts,
            }));
        }
    }
    baselines.sort_by(|a, b| {
        (a["kind"].as_str(), a["name"].as_str()).cmp(&(b["kind"].as_str(), b["name"].as_str()))
    });
    let file = reconcile_changes(&context.root);
    let changes: Vec<Value> = file
        .changes
        .iter()
        .rev()
        .map(|change| {
            let mut item = json!({
                "id": change.id,
                "status": change.status,
                "kind": change.kind,
                "edits": change.edits,
                "sources": change.sources,
            });
            if let Some(intent) = &change.intent {
                item["intent"] = json!(intent);
            }
            item
        })
        .collect();
    if baselines.is_empty() && changes.is_empty() {
        return None;
    }
    Some(json!({"baselines": baselines, "changes": changes}))
}

#[cfg(test)]
mod tests;
