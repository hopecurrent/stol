# 0051 — One definition of the language

Date: 2026-12-14. Decided by the owner. Adds to decision 0026, point 7,
and settles how its schema is made.

stol's own reader says what a weave is. `cue/` said it again, by hand, in
another language: every change to weavecode was written twice, `cue` was
installed on every machine and in the pipeline, and the JSON Schemas
editors read were made from it, with what `cue` could not carry over
lost. `stol check` says every fault `cue/check` said of a weave, with its
line and column.

`cue/`, the pinned `cue` and `schema/make` are removed. The Rust readers
are the only definition. `schema/` holds one JSON Schema for each file a
person writes, a weave, a threading and a case, for editors and nothing
else. `crates/server/tests/schema.rs` holds each to the readers: whatever
stol reads, its schema passes.

The schemas are written by hand and not made from the Rust types. The
readers are written by hand where weavecode is not a plain struct (a way
out, a condition), so a library that derives a schema would need each of
those said again for it, beside a new dependency in every crate that holds
a type.

One warning goes with `cue/check --strict` and is in nothing else: a
leaf of the threading that no state's command names. Such a leaf does
nothing. Its other warning, a way out to a state not written, is `stol
check`'s `unwritten-state`.
