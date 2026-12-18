# Weavecode

Weavecode is the language you write a weave in: JSON. A weave is one file
of it, data and not code: the states a record may be in, the ways out of
each, and the one command a state may run. A weave's file ends in
`.stol.json`.

## An example

Say you're hiring. An applicant goes through stages: received, phone
screen, interview, offer. The interview only happens if the phone screen
passed. The offer only goes out if the panel approved and the references
came back. Written as a weave, that is:

- **The states.** `received`, `screened`, `interviewed`, `offered`,
  `rejected`. A record, the applicant, is always in exactly one.
- **The ways out.** From each state, the ways a record may leave it, each
  behind the condition that opens it, tried in the order written. The
  record takes the first open one.
- **The commands.** A state may run one command, handed the record. How
  the command ended picks the way out: `completed` when it ended with
  status 0, `failed` when it did not.

A record cannot reach `offered` except by a way out the weave writes, and
the record's log keeps every move, with the time, the reason, and what
each command said.

This is the weave of [`examples/issues/`](../examples/issues), whole. It
takes an issue in and checks that it follows a format:

```json
{
  "weavecode": 0.1,
  "start": "posted",
  "state": {
    "posted": {
      "run": "validate",
      "move": [
        { "completed": "accepted" },
        { "failed": "rejected" }
      ]
    },
    "accepted": {},
    "rejected": {}
  }
}
```

## The top of a weave

| key | what it says |
|---|---|
| `weavecode` | the weavecode version, `0.1`. Required: stol refuses a weave that says any other, `1` included |
| `start` | the state a posted record starts in. A post may name another, `POST /records?state=<state>`, and the stol refuses a state the weave does not have |
| `why` | one sentence that says what the weave is for. Optional |
| `state` | the states, by name. Each may have one command and its ways out |
| `says` | each name the weave may say, with the fields of the record that go with it: `{ "answered": ["model", "usage"] }`. `trace` names the fields every one of the stol's six events carries |
| `$schema` | the address of the JSON Schema, for an editor; a stol does not read it |

## A state's command

A state may have one command, under one of three keys. The host hands the
command the record on its standard input.

| key | what it does |
|---|---|
| `run` | runs the command and leaves the record unchanged |
| `take` | replaces the record with what the command printed, on exit 0 only |
| `query` | brings back JSON the ways out after it may read, as `{ "query": … }` |

Where the host finds the command itself is the threading's business:
[running a stol](running-a-stol.md#where-the-host-finds-a-command).

## The ways out

A state's ways out are under `move`, tried in the order written. The
record takes the first open one.

| way out | open when |
|---|---|
| `{ "completed": "<state>" }` | the command ended with status 0 |
| `{ "failed": "<state>" }` | the command ended with any other status, a timeout included |
| `{ "when": <condition>, "go": "<state>" }` | the condition holds |
| `{ "after": "30m", "go": "<state>" }` | the record has been in the state that long |
| `{ "otherwise": "<state>" }` | always |

You build a condition from `field`, `query`, `eq`, `ne`, `lt`, `le`, `gt`,
`ge`, `all`, `any` and `not`.

The host lets go of a record with no way out open after its command ends,
and says so in one line.

## Why a command failed, and going round again

A command that failed says why, in one word. The ways out of its state
read it as `{ "query": "ended" }`, for the one try after the command
ended. stol keeps it nowhere.

| `ended` | why the command failed |
|---|---|
| `restarted` | its host stopped while it ran, and the host started next ended it |
| `timeout` | the host ended it at its limit |
| `unstarted` | the place could not start it |
| `malformed` | it exited 0, but a `take` or a `query` printed what stol cannot read |
| `exited` | it ended with a status that is not 0, or a signal stol did not send |

A command that completed says no word. A `query` that failed brings
nothing back but this word.

stol never runs a command again by itself: when a host starts again, it
ends each command the host before left running as failed, with
`restarted`, as it cannot know what that command did. Whether to go round
again is the weave's choice. Name each failure the weave goes round again
on, in a guard on `failed`, before the way out for every other failure.
This weave goes round again only when a restart cut the payment off, so a
payment that failed for its own reasons is never made twice:

```json
{
  "weavecode": 0.1,
  "start": "paying",
  "state": {
    "paying": {
      "run": "pay",
      "move": [
        { "completed": "paid" },
        { "failed": "paying", "when": { "eq": [{ "query": "ended" }, "restarted"] } },
        { "failed": "refused" }
      ]
    },
    "paid":    { "rests": "finished" },
    "refused": { "rests": "failed" }
  }
}
```

This one also goes round again when the payment ran past its limit:

```json
{
  "weavecode": 0.1,
  "start": "paying",
  "state": {
    "paying": {
      "run": "pay",
      "move": [
        { "completed": "paid" },
        { "failed": "paying", "when": { "any": [
          { "eq": [{ "query": "ended" }, "restarted"] },
          { "eq": [{ "query": "ended" }, "timeout"] }
        ] } },
        { "failed": "refused" }
      ]
    },
    "paid":    { "rests": "finished" },
    "refused": { "rests": "failed" }
  }
}
```

A weave that goes round a set number of times counts in a field of its
record: a `take` that adds one, and a guard that reads the field. A state
that asks a model reads its own words the same way, and shares
`restarted` and `timeout` with a command: one guard reads the same over
both. A case of `stol test` says `"ended": "restarted"`, `"timeout"` or
`"unstarted"` in a command's answer, in place of `exit`.

## What a state is for, and how a record rests

A state may say two more things. `why` is one sentence that says what the
state is for. `rests` says that a record held in the state has come to
rest there, and names the kind of rest:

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

`rests` reads as a sentence with the state before it: "sent-back rests
returned". Rest has four kinds, and no other:

| `rests` | what it says of a record held there |
|---|---|
| `finished` | the weave did its job |
| `failed` | something went wrong, and the weave could not |
| `returned` | the record is back with whoever sent it, with a request for more; not an error |
| `forwarded` | the record is not this weave's to do, and belongs elsewhere |

stol refuses any other word at the place you wrote it, in words that list
the four. A weave that needs a fifth says the nearest of the four and says
the rest in `why`.

Neither key decides anything. A record moves as the ways out say, and a
weave with both runs, event for event, as the same weave without them. A
program that asks a running stol reads both from `GET /weave`, which gives
the weave as the stol received it.

- Write `rests` only on a state that runs no call: beside `run`, `take` or
  `query`, `rests` is a fault, as a record whose call runs is not at rest.
  A state with `rests` may have ways out, as `sent-back` has: a returned
  record goes on when a patch opens one.
- `forwarded` names nowhere. Whoever reads it decides where the record
  goes, and posts it there.
- A `why` is at most 500 bytes and holds no control character. stol
  refuses an empty one: leave the key out. The weave may have one of its
  own, at its top.

## Saying

A weave has three kinds of thing, which are calls (`run`, `take`,
`query`), control flow (`go`, `when`, `after`, `completed`, `failed`,
`otherwise`), and one statement, `say`. A way out may say a name that
`says` defines:

```json
{
  "weavecode": 0.1,
  "says": { "answered": ["model", "usage"], "refused": ["reason"] },
  "start": "asking",
  "state": {
    "asking": {
      "take": "ask",
      "move": [
        { "completed": "done",   "say": "answered" },
        { "failed":    "broken", "say": "refused" }
      ]
    },
    "done": {}, "broken": {}
  }
}
```

When a record takes that way out, the stol says the name, with the fields
`says` gives it, to whoever hears it. This is a notice: nothing in the
weave waits for it, and it chooses no way out. Who hears it fetches the
record from the stol, at `GET /records/{id}`, for anything more. A `say`
of a name `says` does not define is a fault, and so is a `say` of `trace`,
which the stol says itself. A name is not empty and holds no `.`.

stol refuses `event`, which a weave wrote in both places before, with
words that say what to write.

## Checking and drawing a weave

`stol` says what a weave does, and touches no clock and no network doing
it:

- `stol check <weave>` prints every fault, `file:line:column: message`,
  then each warning: a way out to a state the weave does not write
  (`unwritten-state`), a state only a post reaches
  (`reached-only-by-a-post`), and, in a weave that says `rests` anywhere,
  a state with no way out that says none (`rest-not-said`). A warning
  does not change the exit code. `--json` prints them as data; `--host <threading>`
  also says each command the host would not find, each name an adapter
  hears that no way out says, and warns of each name said that no adapter
  hears.
- `stol graph <weave>` draws every state and every way out, as Mermaid, or
  with `--format dot` or `--format svg`. The drawing shows the kind of a
  state that says `rests` under the state's name, and leaves `why` out.
- `stol test <cases>…` runs a weave's cases with no command run and no
  wait. A case is one JSON file: the records posted, how each command
  ends, and for each record's `id` where it must go, under `expect`: its
  `trace`, the states it entered in order, and, when written, the fields
  it holds (`record`), the names said for it (`said`) and how it rests
  (`rests`), as in `"expect": { "i1": { "trace": ["checking",
  "sent-back"], "rests": "returned" } }`. `rests` is one of the four
  words, and the test compares it with the `rests` of the state the trace
  ends in: a record whose last state says no `rests` matches no kind. Each
  record's line says how it rests after its trace,
  `checking > sent-back  rests returned`.
- `stol lsp` is a language server: an editor gets the faults as you type a
  weave, goes to a state, renames one, and shows on hover what it does.

[`schema/`](../schema) holds a JSON Schema for a weave, for a
threading and for a case, which an editor reads.

## A weave runs commands

A weave can run commands, and a host runs every weave the same way,
wherever it came from. Do not run a weave you do not trust.
