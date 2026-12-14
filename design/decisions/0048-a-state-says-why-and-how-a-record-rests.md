# 0048 — A state says why it is there, and how a record rests in it

Date: 2026-12-14. Decided by the owner, in a design conversation that
day about a program that sits at the ends of a weave and shows a person
what became of each record. What is under "The owner's words" was said by
the owner as written. What is under "Chosen by the writer" the owner did
not settle, and may change. Adds to decisions 0020 and 0046; supersedes
nothing.

## Context

The words here are the glossary's (`design/glossary.md`), as they were on
`main` at `78178ca`. What bears on it, read from the tree that day:

- A state is closed: it may hold `run`, `take` or `query`, and `move`,
  and any other key is refused (`cue/weavecode.cue`, `#State`).
- A state with no way out holds a record until it is deleted or a post
  moves another there. A state whose ways out all wait on a field holds
  a record until a patch changes it (decision 0044).
- Nothing in a weave says what a state is for, and nothing says what it
  means that a record is held in one. A reader has only the state's name.
  `issues.stol.json` has `closed`, `sent-back` and `broken`: a person
  reads those three; a program cannot.
- A stol serves its weave as it was handed it, at `GET /weave`
  (decision 0044), so whatever a weave says of its states, a program
  that asks a running stol can read.
- A case already has `why`, one sentence that says what the case is for
  (decision 0042).

The program in the conversation is thread-flow, the owner's, which is to
start weaves, post records to them, and show a person where each record
came to rest. It must work with any weave, and so it cannot know a
weave's states by name.

## The owner's words

All on 2026-12-14.

1. **A weave says what each of its states is for.** The owner: "weave
   instances obviously need more self-doc around the purpose of each
   state".

2. **A weave has more ends than a start and a finish, and whoever sits
   at them must tell them apart.** The owner: "there's usually a begin,
   finish, but also error, often also just 'returned', not an error but
   needs more info, or 'forwarded' like 'not the problem of this flow',
   etc all get in there. but no matter what the specific weave calls for
   threadflow should be able to work with it and hook them together."

3. **Both are written in the weave, in weavecode.** Asked whether the
   notes should be a file beside the weave or part of the language, the
   owner: "Into weavecode now", and "notes should go in weavecode yes."

4. **Three items: the language, what is built on it, and its tests.**
   The owner: "add that as work items there. maybe 2-3 - lang, impl,
   test."

## Chosen by the writer

The owner may change any of these.

5. **Two keys on a state: `why` and `rests`.** `why` is one sentence
   that says what the state is for. `rests` says that a record held in
   the state has come to rest there, and which kind of rest it is:

   ```json
   {
     "weavecode": 0.1,
     "why": "An issue is checked, and comes back refused or goes on as work.",
     "start": "checking",
     "state": {
       "checking": {
         "why": "The free checks: words, fields, size.",
         "take": "mechanical",
         "move": [
           { "completed": "sent-back", "when": { "eq": ["result", "refused"] } },
           { "completed": "ready" },
           { "failed": "broken" }
         ]
       },
       "sent-back": {
         "why": "Refused, with the reasons; it goes on when the sender says more.",
         "rests": "returned",
         "move": [{ "go": "checking", "when": { "eq": ["said-more", true] } }]
       },
       "ready":  { "why": "Fit to be worked.", "rests": "finished" },
       "broken": { "why": "A check could not run.", "rests": "failed" }
     }
   }
   ```

   `why` is the word a case already uses for the same thing. `rests`
   reads as a sentence with the state before it: "sent-back rests
   returned".

6. **Four kinds of rest, the owner's four, and no other.**

   | `rests` | what it says of a record held there |
   |---|---|
   | `finished` | the weave did what it is for |
   | `failed` | something went wrong, and the weave could not |
   | `returned` | it is back with whoever sent it, who is asked for more; not an error |
   | `forwarded` | it is not this weave's to do, and belongs elsewhere |

   Any other word is refused where it is written, in words that list the
   four. A fifth kind is a later decision: a weave that needs one says
   the nearest of the four and says the rest in `why`.

7. **Neither key decides anything.** A record moves as the ways out
   say, and a stol reads `why` and `rests` only to keep them and to
   refuse what is wrong in them. A weave with both runs, event for
   event, as the same weave without them. `STOL-state-only` stands: the
   engine reads nothing of a record but its state, and nothing of a
   state's `why` or `rests` to choose a way out.

8. **`rests` is written only on a state that runs no call.** A record
   in a state with a call is not at rest: its call runs, and how it
   ends takes it on. `rests` beside `run`, `take` or `query` is a fault,
   placed at the key. A state with `rests` may have ways out, as
   `sent-back` has above: a returned record goes on when a patch opens
   one (decision 0044).

9. **A weave has a `why` of its own, at its top.** One sentence that
   says what the weave is for. Optional, as a state's is.

10. **A `why` is at most 500 bytes and holds no control character.**
    The org spec asks every text that crosses a boundary for a stated
    largest size (`protocol-bounded-sizes`), and a weave is served at
    `GET /weave`. An empty `why` is refused: leave the key out.

11. **`forwarded` names nowhere.** A weave is not stols chained
    together (decisions 0003 and 0022), so a state does not name the
    weave a forwarded record should go to. Whoever reads `forwarded`
    decides where it goes, and posts it there.

12. **`stol check` warns of a state with no way out that says no
    `rests`, in a weave that says `rests` anywhere.** Code
    `rest-not-said`, placed at the state's key. A weave that says
    `rests` nowhere is told nothing, so no weave written before this
    decision gains a warning. A warning, not a fault: the stol starts
    the weave.

13. **`stol graph` draws how a state rests.** A state with `rests` is
    drawn with its kind beside its name, in each of the three formats.
    `why` is not drawn: a drawing with a sentence in every box is not
    read.

14. **`stol test` checks how a record came to rest.** A case may write,
    beside `trace`, `"rests": "returned"` for a record: the `rests` of
    the state its trace ends in. Left out, it is not checked. A record
    whose last state says no `rests` matches no kind.

15. **Nothing a stol serves or says changes.** `GET /weave` already
    gives the weave as it was handed, with both keys in it. The
    records, the health, the manifest and the events are as they were:
    who wants a state's `why` or `rests` reads the weave once and keeps
    it.

16. **The weavecode version stays 0.1.** Both keys are new and
    optional: no weave written before this decision is read to mean
    something else (decision 0046, point 14, gives the rule).

## Open

- **The word `rests`.** `ends` is shorter, and wrong for `returned`,
  which goes on. `rest` as a noun reads less well beside a state's name.
  The writer chose `rests`; the owner did not.
- **Whether four kinds are enough.** The owner's "etc all get in there"
  leaves room for more. None is added until a weave needs one.

## Not in this decision

- **A `why` on a way out.** A way out already says where it goes and
  when; what it says aloud is `say` (decision 0046).
- **`why` and `rests` in an event, or in what `GET /records` gives.**
  Point 15.
- **`stol dash` and `stol lsp` showing them.** Each is a later item.
- **Where a forwarded record goes.** Point 11.
- **A `rests` the stol acts on**: letting a finished record go, or
  counting the failed. Point 7.

## Consequences

Plan section 37, nine items, each one concept:

- The language. `specs/stol.md`, the glossary and `guides/weavecode.md`
  say both keys (37.1). `crates/engine` reads and keeps `why` (37.2)
  and `rests` (37.3), and refuses `rests` beside a call (37.4).
  `cue/weavecode.cue` and `schema/weavecode.schema.json` take both
  (37.5).
- What is built on it. `stol check` warns as point 12 says (37.6), and
  `stol graph` draws as point 13 says (37.7).
- Its tests. `stol test` checks `rests` as point 14 says (37.8), and
  the example weaves say `why` and `rests`, so every example is a test
  of both (37.9).
- The design loop weave's repository writes `why` on each state and
  `rests` on each state a record rests in, in a change of its own.
  Thread-flow reads both from `GET /weave`.
