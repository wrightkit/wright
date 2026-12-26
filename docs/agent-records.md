# Project records: baselines and edit intents

Wright keeps a small project-local record store under `.wright/records/`
alongside the ADR-0027 run cache. Agents use it to compare findings after an
edit and to recover what a previous session changed and why, without copying
baselines through the model's context. It is convenience state: a read-only
directory, a full disk, or a corrupt record never fails a command or changes a
verdict.

## Baselines for `lint` and `check`

`lint` and `check` accept optional baseline controls:

- `baseline: "<name>"` compares the run's complete finding or diagnostic set
  against the named stored baseline and adds a `delta` member to the result.
- `saveBaseline: "<name>"` records the run's complete set, severity counts,
  and verdict under that name. It does not change the result without
  `baseline`; when both are sent, the comparison uses the existing record
  before the save replaces it.

The CLI exposes the same controls on `wright check` and `wright lint` as
`--baseline <NAME>` and `--save-baseline <NAME>`. They cannot be combined with
`lint --fix`.

Records are keyed to the resolved input path, input kind, locale, profile, and
the effective lint policy (Wright version, lint configuration, and the content
of local rule paths). A record for another key or policy is unusable. Baseline
names are 1–64 characters of ASCII letters, digits, `.`, `_`, or `-`; path
syntax and `..` are refused.

### Delta

When a usable baseline is compared, `result.delta` is:

```json
{
  "reference": "baseline:task",
  "baseline": {"ok": true, "exit": 0, "total": 2, "error": 0, "warning": 2, "info": 0},
  "current": {"ok": true, "exit": 0, "total": 3, "error": 1, "warning": 2, "info": 0},
  "new": [{"code": "min-wait-loop", "severity": "warning", "message": "...", "location": "main.ws:4:1"}],
  "resolved": [],
  "unchanged": 2
}
```

- The complete finding/diagnostic set is compared before selection or
  presentation capping. Verdicts and exit codes never depend on a baseline.
- Identity ignores source positions: a finding keeps its signature when lines
  move. Lint findings match by code, message, evidence, boundedness, repeated
  metadata, and canonical rule address; check diagnostics match by their
  serialized non-span fields. Repeated identical findings match as a multiset.
- `result.delta.new` and `result.delta.resolved` are capped at the normal
  default item bound in essential results; `all: true` / `--all` lifts it and
  `truncated` reports the full counts. The plain, terminal, and GitHub Actions
  renderers present the same reference, baseline/current counts, and capped
  items: plain emits `delta:`/`delta-new:`/`delta-resolved:` records, terminal
  emits a `Baseline comparison` section, and the GitHub Actions summary adds a
  `**Baseline <name>**` line (the bare baseline name) with leading items.
  JSON carries the same facts in `result.delta`; text never changes the
  verdict or exit code.
- `delta` is an additive result member; default results without baseline
  controls are unchanged.

### Usage errors, CI, and disabling

Outside CI an unknown, incompatible, disabled-cache, or invalid-name baseline
is a usage error (`invalid-selection`, exit 2; on `serve`/MCP the request
returns a structured `ToolResponse::Error`). Under a truthy `CI`, an unusable
record produces no `delta` silently and leaves the verdict unchanged; explicit
save/compare still read and write `.wright/` like ADR-0030 decision 14. An
invalid baseline name is always an argument error. `WRIGHT_NO_CACHE` or the
session's `no_cache` option disables record reads and writes (an explicit
`baseline` outside CI reports the disabled-cache usage error; a save alone is a
no-op). This includes `project`'s record summary: with caching disabled it
reads no baseline, does not promote pending changes, and returns no `record`
member. Corrupt, unknown-version, and differently keyed records are treated as
absent.

## Edit intent records

`validateEditTransaction`, `providerValidateEdit`, and `editStatements` accept
an optional `intent` field: one sentence from the caller describing the
change. A successful validation (`ok: true` with previews) that carries a non-empty
`intent` appends a pending entry containing the transaction, intent, source identities, and preview
identities to `.wright/records/changes.json`. Failed validations record
nothing.

When the current on-disk source texts match every previewed source identity,
the next record read (for example `project`) marks the entry `applied`.
Unapplied previews stay pending; pending entries are bounded (8) and the whole
change list is bounded (20, oldest dropped first). `lint --fix --write` records
each fix it applies directly as an `applied` entry with kind `lint-fix`.

## Reading the record

`project` (`wright_project` in MCP) adds a compact `record` member when the
project has usable baselines or changes:

```json
{
  "baselines": [
    {"kind": "lint", "name": "task", "verdict": {"ok": false, "exit": 1}, "counts": {"total": 3, "error": 1, "warning": 2, "info": 0}}
  ],
  "changes": [
    {"id": 2, "status": "applied", "kind": "edit", "intent": "slow the wait", "edits": 1, "sources": ["main.ws"]}
  ]
}
```

Only baselines usable for the current input and policy appear; changes are
listed newest first. The record store is local machine state and is not meant
to be committed. `project` never writes a baseline or a pending edit; reading a
record may promote a pending change to `applied` when its preview matches disk,
except when caching is disabled (`WRIGHT_NO_CACHE` or session `no_cache`), when
`project` neither reads nor writes `.wright/records/`.
