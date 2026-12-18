//! **`STOL-ask-body`.** The names a model's `body` may write (decision
//! 0059, point 11): the properties of the specification's request schema
//! at the pin, the ten of them stol keeps for itself, and each service's
//! extensions, as the note `design/what-ask-follows.md` lists them. The
//! check that reads a threading's `body` against these lists is in
//! `threading.rs`.

use super::Service;

/// Every property of `CreateChatCompletionRequest` in the pinned
/// specification, R1: `openapi.yaml` of openai/openai-openapi at commit
/// `6cb34f093610f5c3885658754b398ff7a58eb730`, with the properties of
/// `CreateModelResponseProperties` and `ModelResponseProperties` it takes
/// in through `allOf`. The tests hold the same schema
/// (`tests/spec/chat-completions.schemas.json`) and check this list against
/// it. Moving the pin moves this list (decision 0059, "Consequences").
pub(crate) const REQUEST: [&str; 37] = [
    "audio",
    "frequency_penalty",
    "function_call",
    "functions",
    "logit_bias",
    "logprobs",
    "max_completion_tokens",
    "max_tokens",
    "messages",
    "metadata",
    "modalities",
    "model",
    "moderation",
    "n",
    "parallel_tool_calls",
    "prediction",
    "presence_penalty",
    "prompt_cache_key",
    "prompt_cache_options",
    "prompt_cache_retention",
    "reasoning_effort",
    "response_format",
    "safety_identifier",
    "seed",
    "service_tier",
    "stop",
    "store",
    "stream",
    "stream_options",
    "temperature",
    "tool_choice",
    "tools",
    "top_logprobs",
    "top_p",
    "user",
    "verbosity",
    "web_search_options",
];

/// The properties of [`REQUEST`] a `body` may not write (decision 0059,
/// point 11): stol writes `model` and `messages` (decision 0058, point 13;
/// R1), and reads one text reply, not a stream, not several choices, and no
/// call of a tool.
pub(crate) const REFUSED: [&str; 10] = [
    "model",
    "messages",
    "stream",
    "stream_options",
    "n",
    "tools",
    "tool_choice",
    "functions",
    "function_call",
    "parallel_tool_calls",
];

/// The names the note lists as an extension of OpenRouter in a request.
/// `cache_control`, which the note lists too, is written on a part of a
/// message, which a `body` may not write, so it is not here.
const OPENROUTER: [&str; 5] = [
    "provider",   // R7 routing: order, only, ignore, data_collection, max_price, …
    "models",     // R7 fallbacks: other models tried in order
    "reasoning",  // R7 reasoning: effort, max_tokens, exclude, enabled
    "plugins",    // R7 overview: context-compression among them
    "session_id", // R7
];

/// The names the note lists as an extension of Ollama in a request.
const OLLAMA: [&str; 2] = [
    "keep_alive", // R8 `openai.go`
    "reasoning",  // R8: Ollama reads `reasoning.effort` only
];

/// The names the note lists as an extension of llama.cpp in a request.
const LLAMA_CPP: [&str; 2] = [
    "reasoning_format",     // R9
    "chat_template_kwargs", // R9
];

/// The names `service` adds to a request, as the note lists them; a model
/// with no `service` is the specification alone (decision 0059, point 9).
pub(crate) const fn extensions(service: Service) -> &'static [&'static str] {
    match service {
        Service::OpenRouter => &OPENROUTER,
        Service::Ollama => &OLLAMA,
        Service::LlamaCpp => &LLAMA_CPP,
    }
}

#[cfg(test)]
mod tests;
