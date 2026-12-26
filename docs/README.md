# Wright Documentation

This directory contains Wright's durable product/integration contracts and
supporting references. Keep architecture intent, decision history, current
implementation reality, and mutable execution state separate.

## Documentation model

```text
architecture/README.md       current Wright architecture routing
  ├─ ownership.md            product/repository ownership + dependency direction
  ├─ integration.md          language/provider integration + failure routing
  └─ tooling.md              Wright-owned tooling/edit/agent/CI/LSP model
cli.md / embedding.md / ...  focused public/product contracts
compatibility.md             Wright integration verification contract
adr/                         point-in-time decisions and rationale
source/tests/CI/integrations current implementation reality
Issues / PRs / releases      mutable execution state
```

For substantive implementation work, start from
[`architecture/README.md`](architecture/README.md), resolve the smallest
relevant current contract, then inspect the affected code/tests/owner and the
Issue contract.

## Current architecture

- [Architecture routing](architecture/README.md)
- [Ownership and dependency contract](architecture/ownership.md)
- [Language/provider integration contract](architecture/integration.md)
- [Wright tooling contract](architecture/tooling.md)
- [`architecture.md`](architecture.md) is retained as a compatibility pointer
  for older links, not a second current architecture authority.

## Focused product contracts

- [CLI & driver](cli.md): commands, exit behavior, and machine-readable result
  contracts.
- [Embedding/tool API](embedding.md): programmatic session/query/edit services.
- [Agent contract](agent-contract.md): versioned session requests, results, and
  transport mappings for coding agents and embedding consumers.
- [Project records](agent-records.md): `check`/`lint` baseline deltas and
  edit-intent records under `.wright/records/`.
- [MCP tool annotations and hints](agent-mcp-hints.md): per-tool MCP
  annotations and the conditional, throttled `<hint>` block.
- [Execution trace](agent-contract-trace.md): the `wright-trace/v1` stderr trace
  of `compile` and `check` (#1079).
- Agent benchmark: owned by the private `wrightkit/benchmark-suite`
  ([ADR-0026](adr/0026-agent-benchmark-ownership.md)); it measures a pinned
  Wright release through the released binary and `wright-agent/v1`.
- [Agent-facing metrics](agent-metrics.md): drift metrics over the
  `wright-agent/v1` surface and common CLI commands against a versioned
  corpus and committed baseline.
- [Language services & LSP](language-services.md): editor-neutral language
  services and LSP framing.
- Structured editor: the experimental web application at
  [web.wrightkit.dev](https://web.wrightkit.dev), built in the
  `wrightkit/editor` repository over the WebAssembly Wright core
  ([ADR-0037](adr/0037-web-editor-experiment.md)); its design
  documentation lives there.
- [Integration verification](compatibility.md): owner boundaries and
  Wright-owned tests.
- [Licensing/provenance boundary](licensing.md): third-party reference and
  licensing constraints.
- [Extensible lint rules](specs/SPEC-309-extensible-lint-rules.md): canonical
  facts, local declarative rules, metadata, and project configuration.
- [Development priorities](spec/development-priorities.md): how real-project
  failures are triaged across owning repositories.
- [Lessons](LESSONS.md): short queue of reusable failure classes from merged
  work, pruned once promoted into tests or standards.
- [Release/distribution](release.md): packaging and publication contract.
- [Agent-team governance](agent-team.md): role/authority coordination where
  still applicable.

## Language implementation evidence

Wright is not the durable owner of OPY, DEL/OSTW, or raw Workshop semantics.
Current language support claims must come from the owning repositories:

- `wrightkit/opy-rs` for OverPy syntax/semantics/compiler/reconstruction;
- `wrightkit/deltin-rs` for DEL/OSTW project/type/runtime/compiler/reconstruction;
- `wrightkit/workshop-rs` for canonical raw Workshop/WIR/catalog/settings/
  localization/validation/emission.

Older Wright-side OPY/OSTW/Workshop paths may remain only as concise compatibility
pointers when external links still need a landing page. They must route to the
owning repository instead of retaining duplicate semantic, HIR, catalog, or
compatibility authority. Do not keep historical implementation documents current
inside Wright after ownership has moved.

## Architecture decision history

[`docs/adr/`](adr/README.md) preserves point-in-time decisions and rationale.
Accepted ADRs are historical decision records; they are not proof that current
code still implements the decision. Materially changed architecture is
represented in current contracts and, when needed, a new/superseding ADR rather
than retroactively rewriting history.

## Current reality and execution state

Source, Cargo metadata, tests, CI, provider integrations, releases, and
real-project workflows establish current implementation reality. GitHub Issues
and PRs carry scope, acceptance, sequencing, and transient progress.

Do not maintain feature counts, versions, migration progress, PR state, or
roadmap snapshots in durable architecture documents.

## Repository entry points

- [`README.md`](../README.md): public product overview and quick start.
- [`CONTRIBUTING.md`](CONTRIBUTING.md): contributor onboarding and checks.
- [`AGENTS.md`](../AGENTS.md): implementation routing, ownership, verification,
  and delivery rules.
- [`LICENSE`](../LICENSE): repository license.
