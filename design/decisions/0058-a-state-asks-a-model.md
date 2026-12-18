# 0058 — A state asks a model: `ask`, the first built-in call

Date: 2026-12-18. Decided by the writer, on the owner's word that the
work is approved and that asking a model comes first; confirmed by the
owner on 2026-12-18. Settles, for asking a model only, two points decision 0056
left open: the name of the built-in form of a call and what it takes and
gives, and what stands in for a model in a case. Settles, for this call
only, whether a Worker may make it. Adds to decisions 0036, 0044, 0045,
0048, 0053, and 0056. Superseded in part by decision 0059: its table of
how each ending ends, points 10, 12, 13, and 24, and "The service's
other settings" under "Not decided here"; 0059 adds to points 7, 9, 14,
and 22.

## Context

Decision 0056 gives a weave built-in forms of a call, which run no
program: asking a model, an HTTP request and a notice. It says the first
to be written is asking a model (point 12), that a weave says what it
reaches (point 16), and that a weave names an address only by a name
the threading binds (point 2). It leaves open the call's name, what it
takes and gives, and what stands in for a model in a case.

The first weave to use the call asks a model today from a shell script,
with `curl`. The service it asks is an OpenAI-compatible chat-completions
service: sometimes one that needs a key, sometimes one that needs none,
served on the person's own device. stol knows nothing of the product
that uses it (decision 0056, point 6 of the owner's words).

What a stol already has, read from the tree that day:

- A state has at most one call, `run`, `take` or `query`, and its ways
  out are `completed` when the command ended with status 0 and `failed`
  for any other end, a timeout included (`STOL-exit`). A `when` may
  follow either.
- A `query` hands what it brought back to the ways out for one try, read
  in a guard as `{ "query": "<field>" }`, and keeps none of it
  (`STOL-query`).
- A record whose call ended the way no open way out is written for is let
  go (`STOL-gone`). A host started again ends every command a record
  still holds as failed (decision 0053).
- A state that runs no call may say how a record rests there, one of four
  kinds (decision 0048). A patch is laid over a record as RFC 7396 says
  (decision 0044).
- Decision 0036 made a call in the threading either a command or a
  request, with a `url` read as an adapter's is, a `limit`, the answer's
  status kept in the log where an exit status is, and the end of its body
  where the stderr is. Nothing of it is built (plan item 29.1).
- A Worker runs no command, and a weave with a state that runs one does
  not start there (decision 0045).
- A case of `stol test` gives, under `answers`, how each call of a
  command ends for each record; a call with no answer left fails, and the
  case says so (decision 0042).

## The owner's words

- Of the order of work, 2026-12-18: "the built-in call for asking a model
  first".
- Of a model and a container, 2026-12-17 (decision 0056, point 13): "agree
  calling a model doesn't need to go through container".
- Of what a weave can reach, 2026-12-17 (decision 0056, point 15): "weave
  declares what it can reach, human approves".
- Of tests, 2026-12-17 (decision 0056, point 11): "clearly need a way to
  mock things out for basic q/a and testing right."
- Of this decision, 2026-12-18: "number 0058 sounds fine. Yeah, just pass
  it in the record".
- Of prompts, 2026-12-18: "generally speaking, weave code is not something
  that you would do prompt engineering with".
- Of building it, 2026-12-18: "I don't want that done at all, for example,
  without a very clear reference, a mature code base that is using good
  engineering principles when translating the spec into concrete actions",
  and "as soon as you pull in a spec, you pull it in and its entirety in
  the implementation".

## The shape

A weave:

```json
{
  "weavecode": 0.1,
  "why": "An idea is drafted by a model, and asked again when the service says to wait.",
  "reaches": { "models": ["writer"] },
  "start": "drafting",
  "state": {
    "drafting": {
      "why": "The model drafts the idea, with the brief as its instructions.",
      "ask": { "model": "writer", "system": "brief", "prompt": "idea", "into": "draft", "usage": "spent" },
      "move": [
        { "completed": "drafted" },
        { "failed": "waiting", "when": { "eq": [{ "query": "ended" }, "limited"] } },
        { "failed": "sent-back", "when": { "eq": [{ "query": "ended" }, "refused"] } },
        { "failed": "broken" }
      ]
    },
    "waiting":   { "why": "The service said to wait.", "move": [{ "after": "1m", "go": "drafting" }] },
    "drafted":   { "why": "The draft is in `draft`.", "rests": "finished" },
    "sent-back": { "why": "The service refused the question.", "rests": "returned" },
    "broken":    { "why": "No answer could be had.", "rests": "failed" }
  }
}
```

Its threading:

```json
{
  "weave": "draft.stol.json",
  "models": {
    "writer": {
      "url":   { "env": "MODEL_URL" },
      "model": "llama3.2",
      "key":   { "env": "MODEL_KEY" },
      "limit": "2m"
    }
  }
}
```

What it sends, a `POST` to the address `url` holds, with
`Content-Type: application/json` and, when `key` is written,
`Authorization: Bearer <the key>`:

```json
{
  "model": "llama3.2",
  "messages": [
    { "role": "system", "content": "<the record's brief>" },
    { "role": "user",   "content": "<the record's idea>" }
  ],
  "stream": false
}
```

What a record holds after `drafting` completed: its fields as they were,
with `draft` set to the reply's text and `spent` to the reply's `usage`,
as the service wrote it.

How each ending ends. Every one but the first is the way out `failed`,
as any command's is, and the ways out read `ended` (and `status` and
`wait` when there are) for that one try, as they read what a `query`
brought back:

| what happened | the way out | `ended` |
|---|---|---|
| an answer of 200 to 299, JSON, whose `choices[0].message.content` is a string | `completed` | none: nothing is handed |
| an answer of 200 to 299 whose `choices[0].finish_reason` is `content_filter` | `failed` | `refused` |
| an answer of 429 or 503 | `failed` | `limited`, with `wait`, the seconds the `Retry-After` header says, when it says a number |
| any other answer of 400 to 499 | `failed` | `refused` |
| an answer of 200 to 299 that is not JSON, holds no such string, or is longer than 1 MiB | `failed` | `malformed` |
| no answer within the model's `limit` | `failed` (the log says `TimedOut`) | `timeout` |
| any other answer (a redirect, which is not followed, or 500 to 599 but 503), no connection, or a host that stopped while it waited (decision 0053) | `failed` | `unanswered` |
| the record does not hold the fields the state names, in the type they need | `failed`, and no request is made | `unasked` |

`status` is the answer's status, when one came. A weave with no way out
open for how its ask ended lets the record go, as after any call
(`STOL-gone`). Where the record then rests is said by the state the weave
moves it to, with `rests` (decision 0048): the ask adds no kind of rest.

A case of `stol test` stands in for the model:

```json
{
  "post": [{ "id": "i1", "idea": "a lamp that dims itself", "brief": "Draft it in three lines." }],
  "answers": {
    "writer": {
      "i1": [
        { "ended": "limited", "status": 429, "wait": 20 },
        { "reply": "A lamp that learns your evenings.", "usage": { "total_tokens": 41 } }
      ]
    }
  },
  "expect": {
    "i1": {
      "trace": ["drafting", "waiting", "drafting", "drafted"],
      "record": { "draft": "A lamp that learns your evenings." },
      "rests": "finished"
    }
  }
}
```

## Chosen by the writer

The owner may change any of these.

1. **The call is named `ask`**, a verb as `run`, `take` and `query` are,
   so a state reads as what it does ("drafting asks writer"). The other
   name was `model`, which names a thing, not what the state does.

2. **`ask` is a fourth key beside `run`, `take` and `query`, and a state
   has at most one of the four**, because a state has one call
   (`STOL-verb`); `rests` beside `ask` is the fault `rests-beside-call`,
   as beside any call.

3. **`ask` holds an object (`model`, `prompt` or `messages`, `system`,
   `into`, `usage`)**, so that the state gains one key and every key of
   the call sits inside it. The other shape was the same keys flat on the
   state, which would open the closed state to five keys that mean
   nothing without `ask`.

4. **`model` is a name the threading binds, never an address or a
   service's model name**, because a weave names no address (decision
   0056, point 2) and the same weave asks a different model in each
   place.

5. **What is asked is read from the record's fields, and the weave holds
   no text of a prompt**: `prompt` names a field holding a string, sent
   as the one user message, after the string in the field `system` names
   as the system message when it is written; `messages` names a field
   holding the list of messages, each an object with `role` and
   `content`, sent as it is. A text built from fields is the language's
   to say (decision 0056, point 13), not this call's; until then a
   record's fields are set by a post, a patch or an earlier call. The
   other shape was a prompt written in the weave with fields put into
   it, which is a template language of its own.

6. **One of `prompt` and `messages`, never both and never neither, and
   `system` only beside `prompt`**, so that what is sent is never
   guessed.

7. **What comes back is laid over the record as a patch: `into` is set
   to the reply's text, and `usage`, when written, to the reply's `usage`
   object as the service wrote it**, so the fields the call did not name
   stand (decision 0056, point 5), and what a question cost is a field of
   the record (decision 0056, point 12). `into` is required; a reply
   with no `usage` sets nothing under `usage`'s field.

8. **An ask ends `completed` or `failed`, as a command does, and adds no
   way out and no kind of rest**, because the weave's way out after a
   failure, `STOL-gone` and the four kinds of rest already say all a
   weave needs of an end.

9. **How it failed is handed to the ways out for one try, as `{ "query":
   "ended" }`, beside `status` and `wait`, and kept nowhere**, because
   `query` already hands the ways out what came back for one try
   (`STOL-query`), and a weave that waits when the service says to needs
   to tell `limited` from the rest. The other shape was writing how it
   failed into a field of the record, which `STOL-take` forbids on a call
   that failed and which a patch would then have to clear.

10. **Six words for how an ask failed: `refused`, `limited`, `timeout`,
    `malformed`, `unanswered` and `unasked`**, one for each thing a weave
    may want to do differently, and no more. `limited` is 429 and 503,
    the two answers that say to wait; `unasked` is the record's fault,
    found before anything is sent.

11. **A redirect is not followed, and a reply longer than 1 MiB is
    `malformed`**, as decision 0036 has it for a request, and as the org
    spec asks a stated largest size of what crosses a boundary
    (`protocol-bounded-sizes`).

12. **The record's log and the events say an ask as they say a command:
    `started` and `ended`, the answer's status where an exit status is,
    and the end of its body where the stderr is**, as decision 0036,
    point 8 has it for a request, so `stol dash` and every adapter read
    an ask with no change. The address, when a variable holds it, and
    the key are never said (decision 0031).

13. **The request is the chat-completions one: `POST` to the threading's
    `url`, the body `model`, `messages` and `"stream": false`, and
    nothing else**, as that is what the first weave's `curl` sends and
    what services that say they are OpenAI-compatible take. The service's
    other settings (temperature, the longest reply) are not sent; see
    "Not decided here".

14. **A threading binds each model under `models`: `url` and `model`,
    each a string or `{ "env": "NAME" }`, `key` only as `{ "env": "NAME"
    }`, and `limit`**, written as an adapter's `url` and a call's `limit`
    are, so nothing new is learned to write one. `url` is the whole
    address of the chat-completions endpoint, to which stol adds nothing,
    as services differ in where it is.

15. **A model with no `key` is asked with no `Authorization` header**,
    for a service on the person's own device that needs none. A `key`
    whose variable is not set stops the stol at its start, as a token's
    does, since a secret named and not there is never read as no secret.

16. **A model's `limit` is a command's when left out, thirty minutes**,
    the one default a call has, as a model on a person's own device may
    be slow; a threading writes a shorter one.

17. **`reaches` is an object at the top of a weave, and this decision
    writes one key of it, `models`, the names the weave asks**, so that
    the key can hold the rest of decision 0056, point 16 (addresses,
    images, sub weaves) without a change of shape. Any other key in
    `reaches` is refused until a decision writes it.

18. **An `ask` of a model `reaches.models` does not list is a
    construction fault, `ask-not-reached`, placed at the ask**, because
    the model's name is written in the weave and known before anything
    runs; decision 0056's "fails as a command that could not be started
    does" is for an address known only when the call is made.

19. **A stol does not start with a model its weave reaches and its
    threading does not bind, and `stol check --host` says it first**, as
    it says a command it would not find. A model the threading binds and
    the weave does not reach is not used, and is not a fault.

20. **`stol check` prints what a weave reaches, and with `--host` each
    model's address (or `$NAME` for one a variable holds) and the name of
    its key's variable**, so whoever takes a weave in reads it before it
    runs (decision 0056, point 16). Approving it is the program over
    stol's, not stol's.

21. **A Worker may ask a model**: an ask runs no program, so it is not a
    command and decision 0045 does not refuse it, and a Worker makes the
    request with its own `fetch`. A model served on the person's own
    device is not reachable from a Worker; its ask ends `unanswered`,
    and stol does not try to know that beforehand.

22. **What the host decides of an ask is in `stol-host`: the request's
    body and headers, and how each answer ends**, and a place only sends
    the request and says what came back, or that none did, as it runs a
    command and says how it ended (decision 0035).

23. **The engine knows an ask only as a call that ends, with a patch
    when it completed and what failed when it did not**; it knows no HTTP
    and no service, as it knows no process.

24. **A case stands in for a model under `answers`, by the name the
    weave asks, for each record: `reply` (the text) and `usage`, or
    `ended` (one of the six words) with `status` and `wait`**, because
    `answers` is already how a case says how each call ends, and a case
    that names the reply is the smallest stand-in. `exit`, `stderr`,
    `set` and `post` are refused in an answer for an ask, and `reply` and
    `ended` in one for a command. An ask with no answer left ends
    `unanswered`, and the case says so, as a command with no answer left
    does.

25. **The weavecode version stays 0.1**: `ask` and `reaches` are new and
    optional, and no weave written before this is read to mean something
    else (decision 0046, point 14).

## What an ask adds to an HTTP request

The owner asked, 2026-12-18: "What separates asking a model versus any
HTTP?" On the wire, nothing: an ask is one `POST`. What `ask` adds is
around it. The weave writes no request body and reads no reply's JSON,
as the host knows the chat-completions shape (point 13); the reply's
text and its usage land in the fields the ask names (point 7); a failure
comes as one of six words a way out can read, so a weave waits on
`limited` (points 9 and 10); the key stays in the threading (point 14);
a weave lists a model by name under `reaches` (point 17); and a case
stands in with a reply's text (point 24). The sending of a request and
the reading of an answer are built so that the HTTP request of decision
0056 (decision 0036, point 8; plan item 29.1) reuses them: what a place
sends and what it says came back hold an address, headers, a body, a
limit, a status and a body, and nothing of a model (plan items 40.1 and
40.8), and only the host's making of the body and reading of the answer
know the chat-completions shape (plan item 40.6). `ask` is that request
with a known body and a known reading.

## A condition before it is built

No item of plan section 40 that sends a request or reads an answer (40.6,
40.8 and the items that depend on them) is built until a note names the
specification the call follows, the reference implementation it is
checked against, and which behaviours are the specification's and which
are one service's extensions. A specification pulled in is pulled in
whole.

The note is `design/what-ask-follows.md`, and decision 0059 makes the
choices that follow from it. Plan section 40 has a new cut after 0059:
the item numbers in this decision are those of the first cut.

## Not decided here

- A prompt written in the weave, with fields put into it: the language's
  expressions, decision 0056, point 13.
- The service's other settings: temperature, the longest reply, a
  format for the reply. A threading may later lay a `body` over what is
  sent, as decision 0036 has for a request.
- A reply that streams, tools a model may call, and a reply read as JSON
  into several fields (decision 0056 leaves tools open).
- Services that are not OpenAI-compatible. A second shape is a key of
  the model in the threading, added when a weave needs one.
- Waiting exactly as long as `Retry-After` says. `after` takes a written
  time; `wait` lets a way out choose between states that wait different
  times.
- Counting tries in a record. A weave bounds its tries with states
  today.
- What `reaches` writes for an address, a sub weave, an image and the
  device.

## Consequences

- Plan section 40.
- `specs/stol.md` gains `STOL-ask`, `STOL-ask-ends`, `STOL-reaches` and
  `STOL-ask-stand-in`.
- The glossary gains **ask** and **reaches**, and **call** names `ask`
  as a form of it that runs no program.
- `schema/weavecode.schema.json` gains `ask` and `reaches`,
  `schema/threading.schema.json` gains `models`, and
  `schema/case.schema.json` gains the answer for an ask.
- A weave whose only calls are asks needs no container and no `sh`, and
  starts on a Worker.
- A stol whose weave has no `ask` does exactly what it does today.

## Confirmed

The owner confirmed this decision, as it is written, on 2026-12-18.
