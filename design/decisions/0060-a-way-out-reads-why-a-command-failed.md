# 0060 — A way out reads why a command failed

Date: 2026-12-18. Chosen by the writer, for the owner to change. Plan item 38.7, on the owner's
word that day. Adds to decisions 0018 and 0053. Supersedes, in decision 0059, the words "or the
host stopped while it waited (decision 0053)" in the row of its table that ends `unanswered`.

## Context

A host started again ends every command a record still holds as failed (decision 0053). A
command that failed by itself, with a non-zero status, is failed too, and a way out cannot tell
the two apart: the ways out after a command read only whether it completed. A weave that goes
round again on `failed`, so as to try again a call a restart cut off, also tries again a call
that failed for its own reasons. When the call costs money, it may pay twice.

An ask already says why it failed. Its ways out read one word for one try, as
`{ "query": "ended" }`: `timeout`, `unanswered`, `refused` and six more (decision 0059). A
command says nothing.

## The owner's words

- On plan item 38.7, 2026-12-18: "ofc don't pay twice".
- On the shape, 2026-12-18: "\"retry\" is probably too vague. retry when failed, retry when
  disconnect, etc better?"

## Decision

1. **A command that failed says why, in one word, under `ended`.** The ways out of its state
   read it for the one try after it ended, as `{ "query": "ended" }`, as they read an ask's word,
   and it is then gone: it is never kept, held or served. A command that completed says none.
   Nothing is called a retry, and a restart is not a case apart: a weave names, in a guard on its
   `failed` way out, each failure it goes round again on.
2. **The words for a command.** The first row that fits decides.

   | how the command ended | `ended` |
   |---|---|
   | its host stopped while it ran, and the host started next ended it (decision 0053) | `restarted` |
   | it was still running at its limit, and the host ended it | `timeout` |
   | it could not be started, or the place lost it before its end | `unstarted` |
   | status 0, but a `take` or a `query` printed what stol cannot read | `malformed` |
   | any other end: a status that is not 0, or a signal stol did not send | `exited` |

3. **How the two sets line up.** A word means one thing whichever call says it. `timeout` and
   `malformed` are an ask's words with the same meaning: no end within the limit; an answer, or
   what was printed, that stol cannot read. `restarted` is new to both: **an ask its host stopped
   while it waited ends `restarted`, not `unanswered`**, so that one guard,
   `{ "eq": [{ "query": "ended" }, "restarted"] }`, reads the same over a command and an ask.
   `unanswered` keeps the rest of its row: no connection. `exited` and `unstarted` are a
   command's only, as an ask has no exit and no program to start; `refused`, `limited`, `spent`,
   `cut`, `empty`, `unanswered` and `unasked` are an ask's only.
4. **No new way out, no counter, no keyword.** `failed` is open on any of the words; a guard
   beside it picks some. A weave that goes round a set number of times counts in a field of its
   record, as it can today.
5. **The host says the word; the engine shows it.** A place says how a command ended as it does
   now; the host reads the word from that ending, and the host started again says `restarted`
   itself. The engine says `malformed`, as only it reads what a `take` or a `query` printed. A
   failed ask shows the word its answer gave, or `restarted`.
6. **A case can say it.** A command's answer in a case of `stol test` may say `ended`, one of
   `timeout`, `unstarted` and `restarted`, in place of `exit`: the case stands in for the place,
   and for the host before. `exited` is said by `exit`, and `malformed` cannot be: an answer
   prints the record with `set` laid over it. It is the key an ask's answer writes (plan item
   40.19), and the word tells the two apart: a command's answer with an ask's word, or an ask's
   with `unstarted` or `restarted`, is refused. `stderr` may stand beside it.

## Consequences

- `STOL-ended` in `specs/stol.md`; `STOL-exit`, `STOL-restart`, `STOL-query` and
  `STOL-ask-ends` say it too. Plan item 40.14 ends an ask that was waiting as `restarted`.
- A weave that tests `{ "query": "ended" }` after a failed command runs the same on every place.
  A stol of a release before this shows nothing under `ended`: the guard does not hold there, so
  a weave that relies on it needs a release that holds this.
- What a `query` brought back and the word share `{ "query": … }`, but never one try: a `query`
  that completed shows what it printed, one that failed shows only `ended`.

## Not decided here

- Waiting before going round again, as `wait` says for an ask (as in 0058).
- A word for a command a person stopped by deleting its record: its ending is shown to nothing.
