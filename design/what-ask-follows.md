# What `ask` follows

Date: 2026-12-18. The note decision 0058 asks for in "A condition before it is built": it names
the specification `ask` follows, the references stol checks it against, and which behaviours
are the specification's and which are one service's extensions. Decision 0059 makes the choices
that follow from it. The writer read every source below on 2026-12-18. A claim this note did not
check against a source says **unverified**.

The references and rules below carry an id, `R1` to `R9`. Code that keeps a rule names the id
in a comment beside it, so a reader finds where each rule came from.

## The specification

The specification is OpenAI's OpenAPI document for its API, pinned by commit:

- The repository is [openai/openai-openapi](https://github.com/openai/openai-openapi), MIT licence.
- Pinned commit: [`6cb34f093610f5c3885658754b398ff7a58eb730`](https://github.com/openai/openai-openapi/commit/6cb34f093610f5c3885658754b398ff7a58eb730),
  made 2026-12-18 17:05 UTC, message trailer `OpenAI-API-Ref-Source-Revision: 1726726`.
  The file at that commit:
  [`openapi.yaml`](https://raw.githubusercontent.com/openai/openai-openapi/6cb34f093610f5c3885658754b398ff7a58eb730/openapi.yaml),
  OpenAPI 3.1.0, `info.version: 2.3.0`, 4,726,885 bytes. The writer fetched it by that commit
  on 2026-12-18; the commit exists.
- The document has no releases and no tags. OpenAI's own tooling makes it, with more than one
  commit a day, and `info.version` does not change between them. stol cites a commit, never
  "latest".
- The operation: `createChatCompletion`, `POST /chat/completions`. The schemas `ask` reads and
  writes: `CreateChatCompletionRequest`, `CreateChatCompletionResponse`,
  `ChatCompletionResponseMessage`, `CompletionUsage`, `Error`, and `ErrorResponse`.
- A person reads three pages beside it, [create a chat completion](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create.md),
  [error codes](https://developers.openai.com/api/docs/guides/error-codes), and
  [rate limits](https://developers.openai.com/api/docs/guides/rate-limits). This note counts
  the first with the document, R1, and the other two as R3.

**Chat Completions, not Responses.** OpenAI recommends its Responses API for new projects and
keeps Chat Completions supported, with no end date
([migrate to Responses](https://developers.openai.com/api/docs/guides/migrate-to-responses)).
Every service read here that calls itself OpenAI-compatible serves Chat Completions. Some serve
Responses too, and some do not. Chat Completions is what they share.

**What "pulled in whole" means here.** The whole document at the pinned commit is the
specification. `ask` uses one operation of it. Three things hold `ask` to that operation:

1. A request body holds only names the request schema at the pin defines, or names this note
   lists as an extension of the service a threading names (decision 0059).
2. Every recorded reply from a real service passes through the response schemas at the pin. A
   reply that fails names the extensions that account for it, and each is a row of the table
   below.
3. Moving the pin is a change of its own. It checks every recorded reply again.

stol's tests hold a copy of the six schemas named in this section, from the pinned file. No
generator makes any code of stol from the document.

## The references

| id | reference | pinned at | the reference for | what it does not decide |
|---|---|---|---|---|
| R1 | [the OpenAPI document](https://github.com/openai/openai-openapi) | `6cb34f0` | the request and reply fields, the `finish_reason` values, the error body | how to retry; other services |
| R2 | [openai-python](https://github.com/openai/openai-python), the official Python SDK, Apache-2.0 | [`f907aad`](https://github.com/openai/openai-python/tree/f907aad645e766ac8d46cbd8e49955a2295ac5ce) | which answers waiting may fix, `Retry-After` in each form, the ceiling on it, timeouts, errors by status | billing inside a 429 (R3 does) |
| R3 | OpenAI's guides: [error codes](https://developers.openai.com/api/docs/guides/error-codes), [rate limits](https://developers.openai.com/api/docs/guides/rate-limits) | read 2026-12-18 | the 429 codes that mean billing, "honor `Retry-After`", one layer retries | other services |
| R4 | [async-openai](https://github.com/64bit/async-openai) 0.43.0, the most used Rust crate, MIT | [`3b4542d`](https://github.com/64bit/async-openai/tree/3b4542d885269a0176ccad3283de35abf2a81949) | in Rust: a 429 `insufficient_quota` never retried; a 5xx body kept as text, as it may not be JSON | how to read other services: its closed types fail there (below) |
| R5 | the [`openai-compatible` provider](https://github.com/vercel/ai/tree/main/packages/openai-compatible) of the Vercel AI SDK, Apache-2.0 | [`c059f5a`](https://github.com/vercel/ai/tree/c059f5a24fc76061e54e9bba1b33507918bed307/packages/openai-compatible) | reading replies of services that are not OpenAI: a `stop` with a refusal is a content filter, an unknown `finish_reason` is "other", reasoning in `reasoning_content` or `reasoning`, an error object read in place of a reply, retry on 408, 409, 429, and 5xx | the specification itself |
| R6 | [LiteLLM's exception mapping](https://docs.litellm.ai/docs/exception_mapping), the multi-provider layer | [`d857104`](https://github.com/BerriAI/litellm/tree/d85710469cdc5c2d4bf6867e76f842f7af4925d0) | split a failure by what the caller can do next, not by status; context overflow and content policy each have a name | how it detects them (its page does not say) |
| R7 | OpenRouter's docs: [errors](https://openrouter.ai/docs/api/reference/errors-and-debugging), [API overview](https://openrouter.ai/docs/api/reference/overview), [provider routing](https://openrouter.ai/docs/guides/routing/provider-selection), [reasoning](https://openrouter.ai/docs/guides/best-practices/reasoning-tokens), [usage](https://openrouter.ai/docs/guides/administration/usage-accounting), [fallbacks](https://openrouter.ai/docs/guides/routing/model-fallbacks), [variants](https://openrouter.ai/docs/guides/routing/model-variants) | read 2026-12-18; the docs carry no version | OpenRouter's extensions | anything another service does |
| R8 | Ollama's pages, [OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility), [context length](https://docs.ollama.com/context-length), and its source, [`openai/openai.go`](https://github.com/ollama/ollama/blob/f15458bf676886a48e2d8792f8cf6735fae19794/openai/openai.go), [`server/prompt.go`](https://github.com/ollama/ollama/blob/f15458bf676886a48e2d8792f8cf6735fae19794/server/prompt.go), [`server/routes.go`](https://github.com/ollama/ollama/blob/f15458bf676886a48e2d8792f8cf6735fae19794/server/routes.go) | [`f15458b`](https://github.com/ollama/ollama/tree/f15458bf676886a48e2d8792f8cf6735fae19794) | Ollama's extensions, and how it cuts a long prompt | anything another service does |
| R9 | [llama.cpp's server README](https://github.com/ggml-org/llama.cpp/blob/5dc06f60e3f02e04ff3a571343f91a11529229d3/tools/server/README.md) | [`5dc06f6`](https://github.com/ggml-org/llama.cpp/tree/5dc06f60e3f02e04ff3a571343f91a11529229d3) | llama.cpp's extensions | anything another service does |

What each teaches, in the rules `ask` keeps:

- **R2, which answers waiting may fix.** `_should_retry` in `src/openai/_base_client.py`
  retries 408, 409, 429, and every status from 500, and nothing else. It reads
  `retry-after-ms` first, then `retry-after` as seconds, then `retry-after` as an HTTP date.
  It does not retry when the hint passes `MAX_RETRY_AFTER_DELAY`, two minutes
  (`src/openai/_constants.py`). With no hint it waits 0.5 s, doubling to 8 s, less up to a
  quarter at random. Its timeout is 600 s, and 5 s to connect. It sends no idempotency key for
  a chat completion: a second try is a second generation, billed again.
- **R3, which answers waiting cannot fix.** A 429 whose code is `insufficient_quota`,
  `credit_balance_exhausted`, `organization_usage_limit_exceeded`, or a code ending in
  `_spend_limit_exceeded` is billing; in the guide's words, "Retrying won't restore access".
  When a program retries by itself, the guide asks that only one layer retry.
- **R4, what not to copy.** Its `FinishReason` holds five values and no catch-all, under
  serde's `rename_all`; its `ApiError.code` is `Option<String>`. Read from its source at the
  pin, not run: serde refuses a value outside a closed enum, so OpenRouter's
  `finish_reason: "error"` and its number `code` would fail to read. `ask` reads loosely.
- **R5, how to read a reply from a service that is not OpenAI.** Its
  `map-openai-compatible-finish-reason.ts` maps `stop` with a refusal to a content filter, and
  any value it does not know to `other`. Its chat model reads reasoning as
  `reasoning_content ?? reasoning`, and treats an `error` object as the reply's failure.
- **R6, names by what comes next.** A context too long and a content policy each have a name,
  and each allows a fallback. A status alone does not say what to do next.

## Specification or extension

"Specification" means the document at the pin defines it, or OpenAI's guides (R3) say it of the
service the document describes. "Extension of X" means service X adds it. The table covers
OpenRouter, Ollama, and llama.cpp, the services `ask` names (decision 0059).

**What a request may carry**

| behaviour | specification or extension | source |
|---|---|---|
| `model`, `messages`, `stream` | specification | R1 |
| `max_completion_tokens`: caps the reply and the reasoning together | specification | R1 |
| `max_tokens` | specification, deprecated in favour of `max_completion_tokens`; o-series models refuse it. OpenRouter documents it. Ollama 0.35.0 stops at it: `max_tokens: 120` gave 120 tokens and `finish_reason: "length"` | R1, R7; recorded `ollama/2026-12-18-cut.json` |
| `max_completion_tokens` not obeyed: Ollama 0.35.0 answers past it, with `finish_reason: "stop"`; `max_completion_tokens: 8` gave 214 completion tokens. This note said before, from R8's source, that Ollama takes both and prefers `max_completion_tokens` | Ollama departs from the specification | recorded `ollama/2026-12-18-max-completion-tokens-ignored.json`, Ollama 0.35.0, 2026-12-18 |
| `reasoning_effort`: `none` to `max`, "support varies by model" | specification. Ollama maps it to its thinking | R1, R8 |
| `n`: newer models refuse it, even `n: 1` | specification | R1 |
| `provider`: `order`, `only`, `ignore`, `allow_fallbacks`, `require_parameters`, `data_collection`, `zdr`, `quantizations`, `sort`, `max_price`, `preferred_min_throughput`, `preferred_max_latency` | extension of OpenRouter | R7 routing |
| `models` with `route: "fallback"`: other models tried in order | extension of OpenRouter | R7 fallbacks |
| `reasoning`: `effort`, `max_tokens`, `exclude`, `enabled` | extension of OpenRouter; Ollama reads `reasoning.effort` only | R7 reasoning, R8 |
| `plugins`, `context-compression` among them, on by default for endpoints of 8k context or less | extension of OpenRouter | R7 overview |
| a suffix on the model's name: `:free`, `:nitro`, `:floor`, `:exacto` | extension of OpenRouter, written in `model` | R7 variants |
| `session_id`, and `cache_control` on a message part | extension of OpenRouter | R7 |
| the headers `HTTP-Referer` and `X-OpenRouter-Title`, for attribution only | extension of OpenRouter; an answer comes without them | R7 |
| `keep_alive` | extension of Ollama | R8 `openai.go` |
| `num_ctx`, the context size | not possible through Ollama's `/v1`: a Modelfile or `OLLAMA_CONTEXT_LENGTH` sets it | R8 compatibility page |
| `reasoning_format`, `chat_template_kwargs` | extension of llama.cpp | R9 |

**What a reply holds**

| behaviour | specification or extension | source |
|---|---|---|
| `choices[0].message.content`, a string, or null | specification | R1 |
| `choices[0].message.refusal`, a string or null, with `content` null | specification | R1 |
| `finish_reason`: `stop`, `length`, `tool_calls`, `content_filter`, `function_call` | specification | R1 |
| `finish_reason: "error"`, a failure after the answer started | extension of OpenRouter | R7 errors |
| a `finish_reason` passed through as the model's runner said it | extension of Ollama (its `done_reason`) and of OpenRouter ("Some models may return additional values") | R8, R7 overview |
| `native_finish_reason`, and `provider`, the service behind OpenRouter that answered | extension of OpenRouter | R7 overview |
| `model`: the model that answered, which may differ from the one asked | specification; differs under OpenRouter's fallbacks | R1, R7 fallbacks |
| `id`; the header `x-request-id` | specification; OpenRouter looks a reply up by its `id` | R1, R2, R7 |
| `usage`: `prompt_tokens`, `completion_tokens`, `total_tokens`, `cached_tokens`, `reasoning_tokens` | specification | R1 |
| `logprobs` left out of each choice, which `CreateChatCompletionResponse` requires (`choices[].logprobs`, an object or null) | Ollama departs from the specification; stol reads a reply loosely and does not need it | recorded `ollama/2026-12-18-*.json`, every 2xx, Ollama 0.35.0, 2026-12-18 (`ollama-no-logprobs`) |
| `usage.cost`, `cost_details`, `is_byok` | extension of OpenRouter | R7 usage |
| `message.reasoning`, the text of the model's reasoning | extension of OpenRouter and of Ollama | R7 reasoning, R8 `openai.go` |
| `message.reasoning_details` | extension of OpenRouter | R7 reasoning |
| `message.reasoning_content` | extension of llama.cpp | R9 |
| `timings` | extension of llama.cpp | R9 |
| thinking on by default for a model that can think, when the request says nothing | extension of Ollama | R8 `routes.go` |
| a prompt longer than the context loses its oldest messages but the system ones and the last, with no error | extension of Ollama, on by default | R8 `prompt.go` |

**What an error is**

| behaviour | specification or extension | source |
|---|---|---|
| the body `{"error": {"code", "message", "param", "type"}}`, `code` a string or null | specification | R1 |
| `error.code` a number equal to the status, and `error.metadata` | extension of OpenRouter | R7 errors |
| an error in the body of a 200 | extension of OpenRouter | R7 errors |
| a 200 with empty content: a cold start, or a reasoning model that spent the whole cap thinking (with `length`) | extension of OpenRouter, documented | R7 errors |
| 402: no credits left | extension of OpenRouter | R7 errors |
| 503: no provider meets the routing the request asked for | extension of OpenRouter; OpenAI's 503 means overloaded | R7 errors, R3 |
| 408: the request timed out | extension of OpenRouter; R2 retries it | R7 errors, R2 |
| 429 with a billing code | specification | R3 |
| `Retry-After` in seconds | specification | R3 |
| `retry-after-ms`; `Retry-After` as an HTTP date | read by R2; not in R1 or R3 | R2 |
| the error types `invalid_request_error` (400), `not_found_error` (404), `api_error` | Ollama, in the specification's shape | R8 `openai.go` |
| `not_supported_error` (501); `/health` says 503 while a model loads | extension of llama.cpp | R9 |

**Other services read and not followed.** vLLM puts reasoning in `reasoning`, renamed from
`reasoning_content` ([reasoning outputs](https://docs.vllm.ai/en/latest/features/reasoning_outputs/)).
LM Studio serves `/v1/chat/completions` and accepts `top_k`
([its page](https://lmstudio.ai/docs/developer/openai-compat)). Anthropic's layer calls itself
not production-ready and returns no thinking
([its page](https://platform.claude.com/docs/en/api/openai-sdk)). Gemini's layer is in beta,
and its newest models cannot turn reasoning off
([its page](https://aistudio.google.com/docs/openai)). None is a service `ask` names. A threading
may still point at one, as at any service, and gets the specification alone.

## Checked on 2026-12-18, left open before

- R2's ceiling on a server's hint: `MAX_RETRY_AFTER_DELAY = 2 * 60`, two minutes, in
  `src/openai/_constants.py` at `f907aad`.
- R4's types: `FinishReason` holds five values with no catch-all, and `ApiError.code` is
  `Option<String>`, in `src/types/chat/chat_.rs` and `src/error.rs` at `3b4542d`. Read, not run.
- R8's cut of a long prompt: `chatPrompt` in `server/prompt.go` at `f15458b` drops the oldest
  messages but the system ones until the prompt fits, and logs it at debug level only.

## Corrected by the recorded replies, 2026-12-18

The first recorded replies (plan item 40.4, `crates/host/tests/recorded/ollama/`, from Ollama
0.35.0, recorded 2026-12-18) showed two things this note had wrong or left out. Each is now a row
of the tables above.

- Ollama leaves `logprobs` out of every choice, which the pinned response schema requires. The
  recorded-replies test names it `ollama-no-logprobs`.
- Ollama does not obey `max_completion_tokens`, and does stop at `max_tokens`. The note had said,
  from R8's source, that it takes both and prefers `max_completion_tokens`. The test names it
  `ollama-ignores-max-completion-tokens`. Decision 0059, point 12, is corrected to match.

## Unverified

- Whether Ollama's source at R8's pin, `f15458b`, is newer than the release 0.35.0 that was
  recorded, and so whether a later release obeys `max_completion_tokens`. A recording from that
  release settles it.

- What Ollama does when the last message alone is longer than the context.
- What llama.cpp says when a chat is longer than its context; vLLM's parameters and its answer
  to the same; how LM Studio returns reasoning; where Gemini's layer puts its thoughts.
- Whether OpenRouter still accepts `transforms`; how OpenRouter makes its SDKs; where it
  publishes an OpenAPI document of its own.
- Whether OpenRouter's 503 carries a `Retry-After`. The first recorded 503 settles it.
- A Worker's limits on a long request: how long a subrequest may wait, and how a Durable
  Object's request ends at the model's `limit`.
- The second copy of the document at `platform.openai.com/docs/static/api-definition.yaml`.
  stol does not use it.
