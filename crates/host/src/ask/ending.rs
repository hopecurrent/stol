//! **`STOL-ask-ends`.** The ending of an answer (plan item 40.10; decision
//! 0059, its table of endings and points 4, 7, 13 and 14): the reading of a
//! 2xx body (40.7), the word for a status (40.8) and `wait` (40.9), put
//! together in the order of the table's rows.
//!
//! Each rule names its reference by the id the note
//! `design/what-ask-follows.md` gives it: R1 is the pinned OpenAPI document,
//! R2 the official Python SDK, R4 the Rust crate `async-openai`, R5 the
//! Vercel AI SDK's `openai-compatible` provider, R7 OpenRouter's
//! documentation. No IO: the answer, and the time it came, are handed in.

use serde_json::{Map, Value, json};
use stol_engine::Ask;

use super::reply::{self, Read};
use super::{Answer, Ending, Failed, Service, status, wait};
use crate::host::{End, Ran};

/// The most of a body an ask reads: 1 MiB (decision 0058, kept by 0059's
/// table). A place reads one byte past it, so a body longer than this says
/// the answer was longer.
pub const BODY_MOST: usize = 1024 * 1024;

impl Ending {
    /// **`STOL-ask-ends`.** How `ask` ended, for a model of `service`, by
    /// what a place says came back, `answer`, at `now`, the time the host
    /// got it, in Unix milliseconds. The rows of decision 0059's table go
    /// from the top, and the first that fits decides; `unasked`, the first
    /// row, is decided before anything is sent (plan item 40.6), so no
    /// answer gives it.
    #[must_use]
    pub fn of(ask: &Ask, service: Option<Service>, answer: &Answer, now: u64) -> Self {
        let (status, headers, body) = match answer {
            // No answer within the model's limit (0058).
            Answer::NoneCame {
                limit_passed: true, ..
            } => return failed(Failed::Timeout, None, None, Map::new()),
            // No answer: no connection, or the host stopped while it waited
            // (0058; decision 0053).
            Answer::NoneCame { .. } => return failed(Failed::Unanswered, None, None, Map::new()),
            Answer::Came {
                status,
                headers,
                body,
            } => (*status, headers.as_slice(), body.as_slice()),
        };
        // `wait` comes with any word whose answer gave a hint (point 14).
        let wait = wait::wait(headers, now);
        // An answer longer than 1 MiB is not read (0058): its end is kept
        // as for a body that is not JSON (R4; point 13).
        if body.len() > BODY_MOST {
            let mut log = Map::new();
            reply::keep_request_id(&mut log, headers);
            reply::keep_text(&mut log, body);
            return failed(Failed::Malformed, Some(status), wait, log);
        }
        if !(200..=299).contains(&status) {
            // The rows for a status, from 402 down (R2, R3, R4, R5, R6, R7).
            let worded = status::read(status, headers, body, service);
            return failed(worded.failed, Some(status), wait, worded.log);
        }
        // The rows for a 2xx, from an `error` object down (R1, R5, R7).
        let reply = reply::read(headers, body);
        match reply.read {
            Read::Completed { text, usage } => Self::Completed {
                patch: patch(ask, text, usage),
                log: reply.log,
            },
            // An error inside a 200 ends as the status its `code` names
            // (R7, read as R5 reads it; point 7). Its `code` is that
            // status, a number or digits, so it never names billing: no
            // code is handed on. `status` stays the one that came.
            Read::Status(named) => failed(
                status::word(named, None, service),
                Some(status),
                wait,
                reply.log,
            ),
            Read::Failed(word) => failed(word, Some(status), wait, reply.log),
        }
    }

    /// **`STOL-ask-stand-in`.** `ask` completed with the reply's `text`, and
    /// its `usage` when there is one, as a case names them: nothing is kept
    /// for the log (decision 0058, point 24).
    #[must_use]
    pub fn completed(ask: &Ask, text: &str, usage: Option<Value>) -> Self {
        Self::Completed {
            patch: patch(ask, text.to_string(), usage),
            log: Map::new(),
        }
    }

    /// **`STOL-ask-ends`.** The ending as the engine is told it, as a
    /// command's: completed exits 0 and prints the patch, laid over the
    /// record; failed exits 1 and prints `ended`, with `status` and `wait`
    /// when there are, which the ways out read for one try as
    /// `{ "query": "ended" }`; `timeout` ran past its limit, so the move
    /// says `TimedOut` (decision 0058, points 7 to 9; 0059, point 13).
    #[must_use]
    pub fn ran(&self) -> Ran {
        let (status, printed, timed_out) = match self {
            Self::Completed { patch, .. } => (0, patch.clone(), false),
            Self::Failed {
                failed,
                status,
                wait,
                ..
            } => {
                let mut printed = json!({ "ended": failed.word() });
                if let Some(said) = printed.as_object_mut() {
                    said.extend(status.map(|status| ("status".to_string(), json!(status))));
                    said.extend(wait.map(|wait| ("wait".to_string(), json!(wait))));
                }
                (1, printed, *failed == Failed::Timeout)
            }
        };
        Ran {
            end: End::Status(status),
            stdout: printed.to_string().into_bytes(),
            stderr: Vec::new(),
            timed_out,
        }
    }
}

/// An ending that failed.
const fn failed(
    failed: Failed,
    status: Option<u16>,
    wait: Option<u64>,
    log: Map<String, Value>,
) -> Ending {
    Ending::Failed {
        failed,
        status,
        wait,
        log,
    }
}

/// The patch an ask that completed lays over the record: `into` set to the
/// reply's text, and the field `usage` names set to the reply's `usage`
/// when both are written (decision 0058, point 7; 0059, point 13).
fn patch(ask: &Ask, text: String, usage: Option<Value>) -> Value {
    let mut patch = Map::new();
    patch.insert(ask.into.clone(), Value::String(text));
    if let (Some(field), Some(usage)) = (&ask.usage, usage) {
        patch.insert(field.clone(), usage);
    }
    Value::Object(patch)
}

#[cfg(test)]
mod tests;
