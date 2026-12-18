//! **`STOL-ask-ends`.** The reading of an answer of 200 to 299 (plan item
//! 40.7; decision 0059, the rows of its table for a 2xx, and points 3, 5, 6,
//! 7 and 13).
//!
//! Each rule names its reference by the id the note
//! `design/what-ask-follows.md` gives it: R1 is the pinned OpenAPI document,
//! R2 the official Python SDK, R4 the Rust crate `async-openai`, R5 the
//! Vercel AI SDK's `openai-compatible` provider, R7 OpenRouter's
//! documentation, R8 Ollama's and R9 llama.cpp's. The reading is loose (point 3): no closed set of
//! `finish_reason` values or of error codes, an `error.code` a string or a
//! number, and a field not known passed over. Reasoning, in `reasoning`,
//! `reasoning_content` or `reasoning_details`, is never read (point 6).

use serde_json::{Map, Value};

use super::Failed;
use crate::serve::STDERR_TAIL;

/// What a 2xx body says, read by the rows of decision 0059's table for a
/// 2xx, from the top.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Read {
    /// A reply with text: the ask completed.
    Completed {
        /// `choices[0].message.content`, as it came (R1).
        text: String,
        /// `usage`, as the service wrote it, when it wrote one (R1;
        /// decision 0059, point 6: reasoning's cost stays in it).
        usage: Option<Value>,
    },
    /// An `error` object whose `code` names a status from 400 to 599 (R7
    /// errors, read as R5 reads it; decision 0059, point 7): the ask ends
    /// as that status would, by the rows for a status (plan item 40.8).
    Status(u16),
    /// The ask failed with this word.
    Failed(Failed),
}

/// A 2xx body read: what it says, and what the record's log keeps of it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reply {
    /// What the body says.
    pub(crate) read: Read,
    /// What the record's log keeps (decision 0059, point 13).
    pub(crate) log: Map<String, Value>,
}

/// Reads the body of an answer of 200 to 299, with its headers, by the rows
/// of decision 0059's table for a 2xx, the first that fits deciding.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "plan item 40.10 puts the ending together")
)]
pub(crate) fn read(headers: &[(String, String)], body: &[u8]) -> Reply {
    let mut log = Map::new();
    keep_request_id(&mut log, headers);
    let read = match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(body)) => read_object(&body, &mut log),
        Ok(_) => Read::Failed(Failed::Malformed),
        // Not JSON is `malformed` (R1); the log keeps its end as text, as a
        // body that is not JSON may hold the cause (R4; decision 0059,
        // point 13).
        Err(_) => {
            keep_text(&mut log, body);
            Read::Failed(Failed::Malformed)
        }
    };
    Reply { read, log }
}

/// The rows of the table for a 2xx whose body is a JSON object.
fn read_object(body: &Map<String, Value>, log: &mut Map<String, Value>) -> Read {
    // What the log keeps of any reply: the model that answered, which may
    // differ from the one asked (R1; R7 fallbacks), the reply's `id` (R1,
    // R7), and OpenRouter's `provider` (R7 overview).
    keep(log, body, "model");
    keep(log, body, "id");
    keep(log, body, "provider");
    let choice = body
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(Value::as_object);
    if let Some(choice) = choice {
        keep(log, choice, "finish_reason");
        // An extension of OpenRouter (R7 overview).
        keep(log, choice, "native_finish_reason");
    }
    // An `error` object at the body's top, or in `choices[0]`, is the
    // reply's failure (R7 errors; R5 reads an error object in place of a
    // reply): it ends as the status its `code` names, or `unanswered`.
    let error = body
        .get("error")
        .and_then(Value::as_object)
        .or_else(|| choice.and_then(|choice| choice.get("error")?.as_object()));
    if let Some(error) = error {
        keep_error(log, error);
        return match status_of(error.get("code")) {
            Some(status) => Read::Status(status),
            None => Read::Failed(Failed::Unanswered),
        };
    }
    let finish = choice
        .and_then(|choice| choice.get("finish_reason"))
        .and_then(Value::as_str);
    // `finish_reason: "error"` with no error object: a failure after the
    // answer started (R7 errors).
    if finish == Some("error") {
        return Read::Failed(Failed::Unanswered);
    }
    // No `choices[0].message` is not a reply (R1: `choices` and `message`
    // are required): `choices` absent, empty, or not a list of objects.
    let Some(message) = choice
        .and_then(|choice| choice.get("message"))
        .and_then(Value::as_object)
    else {
        return Read::Failed(Failed::Malformed);
    };
    // `content` is a string or null (R1). One not written says no more than
    // null (decision 0059, point 3: read loosely); any other type is not a
    // reply.
    let content = match message.get("content") {
        None | Some(Value::Null) => None,
        Some(Value::String(content)) => Some(content.as_str()),
        Some(_) => return Read::Failed(Failed::Malformed),
    };
    // A refusal: `refusal` a string with text (R1), and `stop` with a
    // refusal is a content filter (R5); or `content_filter` (R1).
    let refusal = message
        .get("refusal")
        .and_then(Value::as_str)
        .filter(|refusal| !refusal.trim().is_empty());
    if let Some(refusal) = refusal {
        log.insert("refusal".to_string(), Value::from(refusal));
        return Read::Failed(Failed::Refused);
    }
    match finish {
        Some("content_filter") => return Read::Failed(Failed::Refused),
        // The cap reached, whatever `content` holds (R1; R7: a reasoning
        // model that spent the cap thinking sends `length` and no text;
        // decision 0059, point 5).
        Some("length") => return Read::Failed(Failed::Cut),
        // `ask` sends no tools, so a call of one is not a reply it reads
        // (R1).
        Some("tool_calls" | "function_call") => return Read::Failed(Failed::Malformed),
        _ => {}
    }
    match content {
        // No text: a cold start, or a model that spent its cap (R7 errors).
        None => Read::Failed(Failed::Empty),
        Some(text) if text.trim().is_empty() => Read::Failed(Failed::Empty),
        // Text, with `stop`, null, or a value not known, which the log
        // keeps (R1; R5 reads a value it does not know as "other").
        Some(text) => Read::Completed {
            text: text.to_string(),
            usage: body.get("usage").filter(|usage| !usage.is_null()).cloned(),
        },
    }
}

/// The status an error's `code` names, when it names one from 400 to 599:
/// a number, as OpenRouter writes it (R7 errors), or a string of digits
/// (decision 0059, point 3: `code` may be a string or a number; R1 writes
/// it a string).
fn status_of(code: Option<&Value>) -> Option<u16> {
    let code = match code? {
        Value::Number(code) => code.as_u64()?,
        Value::String(code) => code.trim().parse::<u64>().ok()?,
        _ => return None,
    };
    let status = u16::try_from(code).ok()?;
    (400..=599).contains(&status).then_some(status)
}

/// Keeps a field of `from` in the log, as it was written, when it was.
fn keep(log: &mut Map<String, Value>, from: &Map<String, Value>, name: &str) {
    if let Some(value) = from.get(name).filter(|value| !value.is_null()) {
        log.insert(name.to_string(), value.clone());
    }
}

/// Keeps what the log keeps of an error object, under `error`: its `code`
/// as written, `type` and `message` (R1), and OpenRouter's `metadata` (R7
/// errors; decision 0059, point 13).
pub(crate) fn keep_error(log: &mut Map<String, Value>, error: &Map<String, Value>) {
    let mut kept = Map::new();
    for name in ["code", "type", "message", "metadata"] {
        keep(&mut kept, error, name);
    }
    log.insert("error".to_string(), Value::Object(kept));
}

/// Keeps the end of a body that is not JSON as text, as much of it as a
/// command's stderr ([`STDERR_TAIL`] bytes), trimmed: a 5xx body may not be
/// JSON (R4; decision 0059, point 13).
pub(crate) fn keep_text(log: &mut Map<String, Value>, body: &[u8]) {
    let end = body
        .get(body.len().saturating_sub(STDERR_TAIL)..)
        .unwrap_or_default();
    let text = String::from_utf8_lossy(end).trim().to_string();
    if !text.is_empty() {
        log.insert("body".to_string(), Value::from(text));
    }
}

/// Keeps the header `x-request-id`, by its name in any case (R1, R2;
/// decision 0059, point 13).
pub(crate) fn keep_request_id(log: &mut Map<String, Value>, headers: &[(String, String)]) {
    if let Some((_, value)) = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-request-id"))
    {
        log.insert("x-request-id".to_string(), Value::from(value.as_str()));
    }
}

#[cfg(test)]
mod tests;
