# 0061 — stol writes the scaffold a new weave starts from

Date: 2026-12-21. Decided by the writer. Adds to 0026 and 0027.

## Context

A weave lives in its own repository, and the scaffold a weave starts from
ships with stol: a generator that lives inside one app repeats the same
mistake in the other direction. Today the binary has `check`, `graph`,
`test`, `lsp`, `dash` and serving a weave, and nothing that writes a
weave. A weave begun by hand does not pass its own checks from the first
commit: there is no weave, no case, and no layout to grow into.

A weave's document is what a person or an agent reads to understand the
weave, because the app that runs it holds no weave knowledge of its own,
and the document's format belongs to a version of stol. The scaffold must
be self-documenting: each prose field says what its part is for, in plain
words.

## The choice

`stol new <name>` writes the scaffold in the folder `<name>`:

- a weave `stol check` accepts with no fault: the least that is still a
  whole weave, one state and one way out, with a `why` on the weave and
  on each state, and `rests` on the state a record comes to rest in;
- one case `stol test` runs and passes with no command run and no wait;
- the folders a weave grows into — `leaves/`, `lib/`, `guidelines/` and
  `prompts/` — empty and present, since git carries no empty folder;
- a README that says what each part is and how to check and run it.

It writes nothing that is already there: a folder, or a file where the
folder would go, is refused, and what was found is said. Each path
written is printed on standard output, one a line. The status is 0 when
the scaffold was written, 1 when the folder, or a file where it would go,
is already there, and 2 when the name is not one a folder may have or a
file could not be written.

## Consequences

- `specs/stol.md` gains `STOL-new`.
- `crates/server/src/new.rs` is `stol new`; `crates/server/src/new/tests.rs`
  and `crates/server/tests/new.rs` hold it.
- A way out has no `why` of its own in weavecode, so a way out's purpose
  is said in the `why` of the state it leaves (finding 177).
- Plan section 41.
