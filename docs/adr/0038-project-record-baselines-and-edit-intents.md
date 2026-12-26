# ADR-0038: Project record store for finding baselines and edit intents

- Status: Accepted
- Date: 2026-12-25
- Related: [ADR-0027](0027-project-run-cache.md), [ADR-0030](0030-renderers-and-the-cli-action-boundary.md), [Issue #1162](https://github.com/wrightkit/wright/issues/1162), [Agent contract](../agent-contract.md), [Project records](../agent-records.md)

## Context

ADR-0027 deferred cross-run comparison for `lint`/`check` and matching lint
findings across runs, noting that a file path is not a stable agent input and
that the agent guide told the model to take a baseline before editing and
compare afterwards. Holding the baseline in the model's context is lossy: the
model must copy large JSON, and a new session or another agent cannot see the
previous session's baseline or why an edit was made.

The `.wright/` run cache already proves a local, generic, failure-tolerant
record store at the project root. What remains is to decide finding/diagnostic
identity, the explicit baseline controls, and how edit validation intents are
recorded and promoted when a caller applies a preview.

## Decision

1. **Records live under `.wright/records/`**, beside the ADR-0027 run cache.
   Records are local convenience state, are not committed, honor
   `WRIGHT_NO_CACHE` and the session `no_cache` option, and never change a
   verdict, exit code, or default result without an explicit request.
2. **`check` and `lint` accept explicit baseline controls.**
   `baseline: "<name>"` compares the complete diagnostic/finding set against
   the stored record and adds `delta` to the result; `saveBaseline: "<name>"`
   stores the complete set, counts, and final verdict. The CLI exposes them as
   `--baseline`/`--save-baseline` on `wright check` and `wright lint` (not with
   `lint --fix`). The record key covers resolved input path, kind, locale,
   profile, and the effective lint-policy fingerprint (Wright version, lint
   configuration, and local rule-path content).
3. **Identity ignores source positions.** Lint findings match by code,
   severity, message, evidence, boundedness, repeated-value metadata, and
   canonical rule address; check diagnostics match by serialized fields
   excluding `span`. Matching is a multiset, so duplicates consume
   occurrences. A different key or policy makes a record unusable.
4. **`delta` is additive and verdict-neutral.** It carries `reference`,
   `baseline`/`current` verdict-and-count summaries, `new`, `resolved`, and
   `unchanged`. Essential results cap `new`/`resolved` at the normal default
   item bound; `all` lifts it. Default JSON and results without baseline
   controls stay deterministic.
5. **Baseline error policy follows ADR-0030 decision 14.** Outside CI an
   unusable or disabled-cache explicit baseline is a usage error
   (`invalid-selection`, exit 2; structured `ToolResponse::Error` on
   `serve`/MCP). Under a truthy `CI`, an unusable record yields no comparison
   silently, while explicit saves/compares still use `.wright/`. Invalid
   baseline names are always argument errors; names are 1–64 ASCII
   alphanumeric/`._-` characters and refuse path syntax and `..`.
6. **Edit validation requests carry optional caller intent.**
   `validateEditTransaction`, `providerValidateEdit`, and `editStatements`
   accept `intent`. A successful validation with previews appends the
   transaction, intent, and preview source identities to
   `.wright/records/changes.json` as `pending`. When every previewed source
   identity matches the current on-disk text, the next record read marks the
   entry `applied`. Failed validations write nothing. `lint --fix --write`
   records each applied fix directly as `applied` (`kind: "lint-fix"`). The
   store bounds pending entries (8) and total changes (20), dropping the
   oldest entries.
7. **`project` exposes a compact record summary.** When usable baselines or
   changes exist for the current input/policy, `project` adds `record` with
   baseline names/kinds/verdicts/counts and recent changes (newest first:
   id, status, kind, optional intent, edit count, sources). `project` itself
   never writes a baseline or pending change.

## Consequences

- Agents call `lint`/`check` before and after edits with a baseline name instead
  of pasting baseline JSON, and a new session can read `project.record` for
  saved baselines, recent validated edits, and their stated intent.
- `.wright/records/` gains user-visible local state; corrupt, unreadable, or
  differently keyed files are ignored as absent. Baseline files can be large
  for projects with many findings, but remain local and contain compact
  summaries rather than full spans or source text.
- Baseline matching is deliberately conservative: renamed rules or changed
  messages appear as resolved + new, and a different lint policy invalidates
  the comparison instead of reporting spurious deltas.
- Docs updated: `agent-records.md`, `agent-contract.md`,
  `agent-contract-edits.md`, `cli/commands.md`, `cli/machine-contract.md`,
  and `agent-contract` schema/generated TypeScript types.

## Compatibility impact

Additive request fields and result members only; no source-language, diagnostic,
verdict, or default-output change. `wright-agent/v1` adds optional
`baseline`/`saveBaseline` on `check`/`lint`, optional `intent` on the three edit
validation requests, `delta` on `check`/`lint` results, and `record` on
`project`. Tests cover round-trip baselines, line shifts, duplicates, policy
mismatch, CI/disabled behavior, pending-to-applied promotion, failed
validation, `lint --fix --write`, and `project.record`.
