# 0059 — An ask follows the references

Date: 2026-12-18. Decided by the writer, on the owner's word that day to build `ask` by hand
against named references. Meets the condition decision 0058 set before anyone builds it, with
the note `design/what-ask-follows.md`. Supersedes, in decision 0058, its table of how each ending
ends, points 10, 12, 13, and 24, and the line "The service's other settings" under "Not decided
here". Adds to points 7, 9, 14, and 22 of 0058. The rest of 0058 stands: the call `ask` and its
keys, `reaches`, a model bound by name in the threading, the six words that stay, a Worker that
asks, and the engine that knows no HTTP. Superseded in part by decision 0060: an ask its host
stopped while it waited ends `restarted`, not `unanswered`.

## Context

Decision 0058 took the call from what one `curl` sends. Before anyone builds what sends a request
or reads an answer, the owner asked for a note naming the specification, the reference
implementation, and which behaviours are the specification's and which are one service's
extensions. That note is `design/what-ask-follows.md`. Its ids, `R1` to `R9`, name the sources
below.

Read against those sources, 0058's table has gaps:

- A reply cut off at its token cap ends `completed`, its half written into the record as if
  whole. An empty string counts as a reply.
- A reasoning model may spend the whole cap on reasoning and send back no text (R7). Its
  reasoning comes outside `content`, in a field each service names in its own way (R7, R8, R9).
  0058 sends no cap, and Ollama thinks by default (R8).
- A refusal (`content` null, `refusal` a string, R1) ends `malformed`.
- OpenRouter sends a 200 and then an error in the body, or `finish_reason: "error"` (R7). 0058
  calls it `malformed`, and loses the cause.
- 0058 makes every 429 `limited`, a wait. A 429 for billing never ends by waiting (R3), nor does
  OpenRouter's 402. OpenRouter's 503 means no provider meets the routing (R7), not overloaded.
  0058 calls 408 and 409 `refused`; every SDK read retries them (R2, R5).
- 0058 reads `Retry-After` only as whole seconds. It may come as an HTTP date, and R2 reads
  `retry-after-ms` first. 0058 puts no cap on it.
- The body holds three keys and nothing else. stol cannot send a token cap, a reasoning effort,
  or OpenRouter's routing, data policy, and price limits.
- stol keeps nothing of a reply but its text and its `usage`. It loses the model that answered,
  the reply's `id`, and an error's code and message.
- A case cannot stand in with a whole reply, so no case tests the reading itself.

## The owner's words

- Of the route, 2026-12-18, asked "Build `ask` hand-written against the references, as
  recommended?": "yes".
- Of building it, 2026-12-18 (decision 0058): "I don't want that done at all, for example,
  without a very clear reference, a mature code base that is using good engineering principles
  when translating the spec into concrete actions", and "as soon as you pull in a spec, you
  pull it in and its entirety in the implementation".
- Of prompts, 2026-12-18 (decision 0058): "generally speaking, weave code is not something that
  you would do prompt engineering with".

## The shape

The weave of decision 0058 does not change. Its threading may now say which service a model is,
and what else the request carries:

```json
{
  "weave": "draft.stol.json",
  "models": {
    "writer": {
      "url":     { "env": "MODEL_URL" },
      "model":   "openai/gpt-oss-20b",
      "key":     { "env": "MODEL_KEY" },
      "limit":   "2m",
      "service": "openrouter",
      "body": {
        "max_tokens": 800,
        "reasoning": { "effort": "low" },
        "provider": { "data_collection": "deny", "max_price": { "prompt": 1, "completion": 2 } }
      }
    }
  }
}
```

A service on the person's own device:

```json
{
  "models": {
    "writer": {
      "url":     { "env": "MODEL_URL" },
      "model":   "gpt-oss:20b",
      "limit":   "10m",
      "service": "ollama",
      "body":    { "max_completion_tokens": 800, "reasoning_effort": "low", "keep_alive": "30m" }
    }
  }
}
```

How each answer ends. The rows go from the top, and the first that fits decides. Every ending
but `completed` is the way out `failed`, and the ways out read its word as `{ "query": "ended" }`
for one try, with `status` and `wait` when there are, as in 0058:

| what happened | `ended` | from |
|---|---|---|
| the record does not hold the fields the ask names, in the type they need; stol sends nothing | `unasked` | 0058 |
| no answer within the model's `limit` | `timeout` | 0058 |
| no answer: no connection, or the host stopped while it waited (decision 0053; superseded by 0060 for the host that stopped, which ends `restarted`) | `unanswered` | 0058 |
| an answer longer than 1 MiB | `malformed` | 0058 |
| 200 to 299, whose JSON holds an `error` object, at its top or in `choices[0]` | as the status its `code` names, by the rows below, when `code` holds a status from 400 to 599; else `unanswered` | R7 errors, R5 |
| 200 to 299, `finish_reason` `error` with no `error` object | `unanswered` | R7 |
| 200 to 299 that is not JSON, has no `choices[0].message`, or whose `content` is neither a string nor null | `malformed` | R1 |
| 200 to 299, `refusal` a string with text, or `finish_reason` `content_filter` | `refused` | R1, R5 |
| 200 to 299, `finish_reason` `length`, whatever `content` holds | `cut` | R1; R7 for reasoning that spent the cap |
| 200 to 299, `finish_reason` `tool_calls` or `function_call` | `malformed`: `ask` sends no tools | R1 |
| 200 to 299, `content` null, empty, or only white space | `empty` | R7 errors |
| 200 to 299, `content` with text, `finish_reason` `stop`, null, or any other value | `completed` | R1; R5 for a value it does not know |
| 402; or 429 whose `error.code` is `insufficient_quota`, `credit_balance_exhausted`, `organization_usage_limit_exceeded`, or ends in `_spend_limit_exceeded` | `spent` | R3, R4, R7 |
| 429 otherwise | `limited` | R2, R3 |
| 503, from a model whose `service` is `openrouter` | `refused` | R7 |
| 503 otherwise | `limited` | R3 |
| 408, 409, 500 to 599 but 503, a redirect (never followed), or any other status below 400 | `unanswered` | R2, R5 |
| 400 to 499 otherwise | `refused` | R2, R6 |

What a weave may do after each word:

| `ended` | what it says | waiting may fix it |
|---|---|---|
| `limited` | the service said to wait; `wait` says how long, when it said | yes |
| `unanswered` | no answer, or a fault of the service | often |
| `timeout` | no answer within the limit | often |
| `empty` | an answer with no text | sometimes: a cold start, not a model that spent its cap |
| `cut` | the reply reached its token cap | no: a model bound with a larger cap may |
| `spent` | the account cannot pay | no: a person must act |
| `refused` | the service refuses this question as stol sent it | no |
| `malformed` | an answer stol cannot read as a reply | no |
| `unasked` | the record lacks what the ask reads | no: a patch may |

## Chosen by the writer

The owner may change any of these.

1. **stol writes `ask` by hand in `stol-host`, as two pure functions, and depends on no Rust
   client crate.** One makes the request from a model and a record; the other turns an answer,
   with the time it came, into an ending. Neither does IO, so both places run them unchanged. A
   client crate does IO and retries of its own, which would fight the weave's ways out (R3: one
   layer retries). The most used crate also reads with closed types that refuse OpenRouter's and
   Ollama's replies (R4). Types a generator makes from the document hold closed sets, and OpenAI's alone.

2. **Each rule in that code cites the reference it came from, by its id in the note.** A rule
   with no reference is not written. The note's table of specification and extensions is the
   list to cite from.

3. **stol reads a reply loosely.** No closed set of `finish_reason` values, no closed set of
   error codes. `error.code` may be a string or a number (R1, R7). stol passes over a field it
   does not know. An
   unknown `finish_reason` with text is `completed`, and the value goes to the log (R5).

4. **Nine words for how an ask failed**, in place of 0058's six: `refused`, `limited`, `spent`,
   `cut`, `empty`, `timeout`, `malformed`, `unanswered`, and `unasked`. The three new ones each
   ask a weave for a different next step (R6): `spent` never ends by waiting, `cut` needs a
   larger cap, and `empty` may end by asking again. A refusal stays `refused`, with its text
   kept (point 13). A context too long or a content policy (R6) stays `refused`: a weave cannot
   shorten a prompt it does not write.

5. **A reply cut off at its cap is `cut`, and the record does not change**, whatever `content`
   holds, as a half written draft is not a draft. A reasoning model that spent its whole cap
   reasoning sends `length` with no text (R7), and ends `cut` too.

6. **Reasoning is never the answer.** `reasoning` (R7, R8), `reasoning_content` (R9, R5), and
   `reasoning_details` (R7) are not read into `into` and not kept. What they cost stays in
   `usage`, as the service wrote it (`reasoning_tokens`, R1). A threading turns reasoning down or
   off in `body` (point 9); a weave never does.

7. **An error inside a 200 ends as the status it names** (R7, read as R5 reads it), so a rate
   limit inside a 200 is `limited` and a moderation block is `refused`. With no number to read,
   the ask ends `unanswered`.

8. **Which failures waiting may fix follows R2, and billing follows R3.** 408, 409, 429, and
   every status from 500 may end by waiting, as R2's `_should_retry` has it. A 429 with a
   billing code, and 402, are `spent` (R3, R4, R7). stol still asks once and never again by
   itself: a weave's ways out are the one layer that retries (R3). A second ask is a second
   generation, billed again (R2: no idempotency key).

9. **A threading's model may carry `service` and `body`.** `service` is `openrouter`, `ollama`,
   or `llama.cpp`, and left out means the specification alone. It turns on that service's
   extensions and nothing more. Of the table's rows, only the 503 row reads it, as OpenRouter's
   503 and OpenAI's mean different things (R7, R3). `body` is a JSON object laid over the request
   body as a merge patch (RFC 7396), as 0058 foresaw under "Not decided here". This is where a
   token cap goes, and a reasoning effort, and a service's own settings, such as OpenRouter's
   routing, data policy, and price limits under `provider`, or Ollama's `keep_alive`.

10. **The weave holds no prompt text and no service settings.** A service's settings live in
    the threading, by the model's name. The text asked lives in the record (0058, point 5). A
    weave that asks the same model in another place changes only its threading.

11. **`body` names only what the specification or the named service defines.** Each key of
    `body` is a property of `CreateChatCompletionRequest` at the pinned commit, or an extension
    the note lists for the model's `service`. Any other key stops the start, and `stol check
    --host` says it first. `body` may not write `model`, `messages`, `stream`,
    `stream_options`, `n`, `tools`, `tool_choice`, `functions`, `function_call`, or
    `parallel_tool_calls`: stol writes the first two and reads one text reply. stol checks the
    names, not the values: the service answers a bad value with a 400, which is `refused`.

12. **stol warns of a model with no token cap, and does not refuse it.** `stol check --host` warns of a
    model whose `body` writes neither `max_completion_tokens` nor `max_tokens`. stol does not
    choose between the two. OpenAI deprecates `max_tokens`, and OpenRouter documents it (R1,
    R7).

    **Corrected on 2026-12-18, by the recorded replies of plan item 40.4.** This point said
    Ollama takes both (R8). Ollama 0.35.0 answers past `max_completion_tokens` and stops at
    `max_tokens` (`crates/host/tests/recorded/ollama/2026-12-18-max-completion-tokens-ignored.json`
    and `2026-12-18-cut.json`; the note's table has the row). So `stol check --host` also warns
    of a model whose `service` is `ollama` and whose `body` writes `max_completion_tokens` and
    not `max_tokens`: Ollama does not obey that cap. stol still sends what the threading wrote,
    and refuses neither.

13. **What stol keeps of an answer goes to the record's log, not the record.** Where a command's
    stderr goes, the log of an ask keeps one JSON object: the `model` that answered, the reply's
    `id`, the header `x-request-id`, `finish_reason`, and, when written, `native_finish_reason`,
    `provider`, and a `refusal`'s text. For an error it keeps `error.code` as written, `type`,
    `message`, and OpenRouter's `metadata`. A body that is not JSON keeps its end as text, as a
    5xx body may not be JSON (R4). The log's bound holds it (decision 0025). The event `ended`
    says what the log says. The ways out get only `ended`, `status`, and `wait`: a weave chooses
    by the word, never by one service's code. On `completed` the record gets `into` and `usage`
    as in 0058.

14. **stol reads `Retry-After` in each form R2 reads, and caps it at one hour.** First
    `retry-after-ms` in milliseconds, then `retry-after` as seconds, whole or decimal, then
    `retry-after` as an HTTP date, measured from the time the host gets with the answer. `wait` is the hint in whole seconds, rounded up. A hint of zero or less, or one
    that does not read, gives no `wait`. A hint over one hour gives `wait` of one hour. R2 stops
    retrying past two minutes, as it waits on an open connection; a weave waits in a state at no
    cost, so stol's cap is longer, and it still stops a wrong header from holding a record for
    days. `wait` comes with any word whose answer gave a hint.

15. **stol does not detect Ollama's cut of a long prompt.** Its `/v1` cannot set the context
    size, and it drops the oldest messages with no error (R8). The guide says to set the context
    with a Modelfile or `OLLAMA_CONTEXT_LENGTH`, and that `usage.prompt_tokens` close to the
    context is the only sign.

16. **stol keeps real replies as recorded replies, and tests its reading against them.** A
    recorded reply is one JSON file under `crates/host/tests/recorded/<service>/`: the service,
    its version when it says one, the date, the body sent, the status, a few headers, the body
    as it came, the ending it must give (`ends`), and the extensions it shows (`extends`). A test
    checks each body against the pinned schemas (`CreateChatCompletionResponse` for a 2xx,
    `ErrorResponse` otherwise). A body that fails names in `extends` each extension that
    accounts for it, and each is a row of the note's table. A second test reads each file with
    the host's own reading and checks `ends`. The tests hold a copy of the six schemas, taken
    from the pinned file, with the commit written beside them. A JSON Schema crate is a
    dependency of the tests only.

17. **A recorded reply holds no secret and nothing personal.** One script makes each, which
    asks a question written for recording and keeps only `content-type`, `retry-after`,
    `retry-after-ms`, `x-request-id`, and `date` of the headers. It writes no key, no
    `Authorization`, no cookie, no account, organization or project header, and no user field. The
    publication check reads it as it reads every file pushed.

18. **A case may stand in with a whole recorded reply**: an answer for an ask may be
    `{ "recorded": "<file>" }`, a path from the case's folder to a file of point 16's shape,
    read through the host's own reading. `reply` with `usage`, and `ended` with `status` and
    `wait`, stay as in 0058; `ended` takes the nine words.

19. **Asking a model sends `Content-Type` and, with a key, `Authorization`, and no other
    header.** OpenRouter's attribution headers are for its rankings and not needed for an
    answer (R7).

## What the owner has not confirmed

- The nine words, `spent`, `cut`, and `empty` first of all, and the order of the table's rows.
- `service` and `body` as the threading's keys, and the keys `body` refuses.
- The cap of one hour on `Retry-After`.
- The warning for an Ollama model whose cap is only `max_completion_tokens` (point 12, as
  corrected).
- What stol keeps, and that it goes to the log, not the record.
- A JSON Schema crate for the tests.
- Who records the replies of the services that need a key, and with which account.

## Not decided here

- A reply that streams, tools a model may call, and a reply read as JSON into more than one field
  (as in 0058).
- The Responses API, and services that are not OpenAI-compatible.
- The model that answered, or the reply's `id`, written into the record.
- A value in `body` read from a variable.
- Waiting as long as `wait` says, in place of a written `after` (as in 0058).
- A crate shared with another project, when two need the same reading.
- Whether an ask that a host started again ended keeps the word `unanswered`; plan item 38.7
  proposes a word a way out can read for a command, and an ask may take the same. Settled by
  0060: it ends `restarted`.

## Consequences

- `design/what-ask-follows.md` is the note 0058 asks for. Moving its pin, or adding a service,
  is a change of its own that checks every recorded reply again.
- Plan section 40 has a new cut, in smaller items: the contract first, then the recorded replies.
  The held branch `feat/ask-contract-held` is redone against this decision.
- Item 40.1 writes into `specs/stol.md` the ids `STOL-ask`, `STOL-ask-ends` (by this table),
  `STOL-reaches`, `STOL-ask-stand-in` (with `recorded`), `STOL-ask-body` (point 11), and
  `STOL-ask-recorded` (points 16 and 17).
- The glossary gains **recorded reply** and **extension**.
- `schema/threading.schema.json` takes `service` and `body`, and `schema/case.schema.json`
  takes `recorded`, in plan item 40.20.
- A weave with no `ask` does exactly what it does today.
