# MCP tool annotations and hints

`wright serve --transport mcp` maps each advertised operation to one tool
([agent contract](agent-contract.md)). This page describes the two members the
adapter adds beyond the service result: per-tool `annotations`, and the
optional trailing `<hint>` block.

## Annotations

Every entry in `tools/list` carries `annotations` in the MCP
`ToolAnnotations` shape, sourced from the tool catalog
(`crates/wright-cli/src/tooldefs.rs`):

| Member | Value for every MCP tool |
| --- | --- |
| `readOnlyHint` | `true` — the tool never writes an input file |
| `destructiveHint` | `false` |
| `idempotentHint` | `true` — the same arguments give the same result |
| `openWorldHint` | `false` — the tool reads the local project only |

The MCP surface is deliberately write-free: edit tools validate a proposed
transaction and return a preview; `compile` is not exposed over MCP.

## Hints

A tool result has `content[0]` equal to the service result JSON, byte for byte
(the invariant `mcp_payload(response) == stdio_result` holds). When a
condition holds, a second text block follows:

```text
<hint>
<hint sentence addressed to the MCP client>
</hint>
```

Hint sentences name only `wright_*` tools and MCP request fields — never CLI
command lines. The CLI's `next` array remains the CLI follow-up list.

### Conditions

| Hint | Trigger |
| --- | --- |
| Truncated | a `selection.withheld > 0` or a non-empty `truncation` record in the result |
| Fix available | a finding row carries `fix` (a top-level `findings` list or an array payload) |
| Edit unapplied | `validateEditTransaction`, `providerValidateEdit`, or `editStatements` returned `ok: true` with a non-empty `preview` |
| Stale id | the service refused with `stale-id` |
| Edit stale source | a top-level `diagnostics` entry carries `edit-stale-source` |
| Name rejected | a top-level `diagnostics` entry carries an `unknown-*` code (not `unknown-language`) |

A clean result carries no hint block.

### Throttle

- At most three hints per result.
- Each hint kind is emitted at most once per program generation per session:
  a repeated identical call under the same `snapshot` generation gets no
  repeated hint. An emitted hint that was dropped by the three-hint cap stays
  available for a later response.
- A reload advances the generation (`snapshot`), which clears the throttle.

## Verification

- Unit tests: `crates/wright-cli/src/mcp/hints.rs` (`cargo test -p wright-cli --bin wright mcp`).
- MCP contract tests: `crates/wright-cli/tests/serve_mcp.rs`
  (`mcp_transport_lists_the_initial_tool_set_within_capabilities`,
  `mcp_hints_are_conditional_throttled_and_separate_from_the_data_block`).
