# 0063 — The adapter line between stol and clickhouse-loom

Date: 2027-01-01. Decided by the writer, for the owner to change. Adds to 0031 and 0037.

## Context

stol ships an events adapter at `adapters/clickhouse/` (0037): a command that
sends stol events to ClickHouse. The clickhouse-loom server is a different thing —
a code index and memory server that answers an HTTP API, and a weave needs to
reach it. Where the boundary sits between stol and that adapter is the question.

## Decision

The clickhouse-loom adapter is a CLI command, `loom`, installed on PATH.
A weave's leaf calls it as a subprocess through the existing `command` leaf type.
stol ships nothing for this adapter.

The adapter lives in its own repository, `hopecurrent/stol-adapter-loom`. It
owns the HTTP client for loom's API, the stand-in index that serves as a test
double, the fixture codebase, and the contract suite.

The adapter reads `CLICKHOUSE_LOOM_URL` and `CLICKHOUSE_LOOM_TOKEN` from the
environment, as 0031 requires. The token scope is `writer` for the design-loop
weave and `viewer` for workers.

This adapter is separate from `adapters/clickhouse/` in stol, which is a sink
for stol events. The loom adapter is an API surface for a code index and memory
server; it carries no stol events and holds no stol records.

## Consequences

- The adapter's own repository holds the contract — what `loom code.search`
  returns, what `loom memory.get` returns — and a weave is tested against the
  stand-in index.
- stol's event adapter does not grow a second concern. The loom adapter's CLI
  changes with its own release cycle.
- A weave's threading names no new adapter kind. The existing `command` leaf runs
  it as it runs any other program.
