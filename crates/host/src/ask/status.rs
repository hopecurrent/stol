//! **`STOL-ask-ends`.** The word an ask fails with for an answer's status
//! (plan item 40.8; decision 0059, the rows of its table for a status, and
//! points 4, 8 and 13).
//!
//! Each rule names its reference by the id the note
//! `design/what-ask-follows.md` gives it: R2 is the official Python SDK, R3
//! OpenAI's guides to error codes and rate limits, R4 the Rust crate
//! `async-openai`, R5 the Vercel AI SDK's `openai-compatible` provider, R6
//! LiteLLM's exception mapping, R7 OpenRouter's documentation. The reading
//! is loose (point 3): no closed set of error codes, and `error.code` a
//! string or a number.

use serde_json::{Map, Value};

use super::reply::{keep_error, keep_request_id, keep_text};
use super::{Failed, Service};

/// The codes of a 429 that mean billing, which waiting never fixes (R3:
/// "Retrying won't restore access"; R4 never retries `insufficient_quota`).
const BILLING: [&str; 3] = [
    "insufficient_quota",
    "credit_balance_exhausted",
    "organization_usage_limit_exceeded",
];

/// The end of any other code of a 429 that means billing (R3).
const BILLING_ENDING: &str = "_spend_limit_exceeded";

/// An answer that is not a 2xx, worded: how the ask failed, and what the
/// record's log keeps of the answer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Worded {
    /// How the ask failed.
    pub(crate) failed: Failed,
    /// What the record's log keeps (decision 0059, point 13).
    pub(crate) log: Map<String, Value>,
}

/// Words an answer whose status is not 200 to 299, with its headers and
/// its body, for a model of `service`: the body is read for its `error`
/// object, whose `code` may name billing, and the log keeps it.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "plan item 40.10 puts the ending together")
)]
pub(crate) fn read(
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
    service: Option<Service>,
) -> Worded {
    let mut log = Map::new();
    keep_request_id(&mut log, headers);
    let mut code = None;
    match serde_json::from_slice::<Value>(body) {
        // The error body of R1, `{"error": {"code", "message", "param",
        // "type"}}`; OpenRouter's adds `metadata` (R7 errors).
        Ok(Value::Object(body)) => {
            if let Some(error) = body.get("error").and_then(Value::as_object) {
                keep_error(&mut log, error);
                code = error.get("code").cloned();
            }
        }
        Ok(_) => {}
        // A body that is not JSON, as a 5xx body may not be (R4): its end
        // as text.
        Err(_) => keep_text(&mut log, body),
    }
    Worded {
        failed: word(status, code.as_ref(), service),
        log,
    }
}

/// The word for a status, by the rows of decision 0059's table for a
/// status, from the top, the first that fits deciding. `code` is the error
/// body's `error.code`, a string or a number (point 3), when there is one;
/// `service` the model's (point 9). Plan item 40.10 words an error inside a
/// 200 with it too, by the status its `code` names.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "plan item 40.10 puts the ending together")
)]
pub(crate) fn word(status: u16, code: Option<&Value>, service: Option<Service>) -> Failed {
    match status {
        // No credits left (R7 errors).
        402 => Failed::Spent,
        // A 429 for billing (R3, R4); a number never names billing.
        429 if code.and_then(Value::as_str).is_some_and(is_billing) => Failed::Spent,
        // A rate limit, which waiting may fix (R2 retries a 429; R3).
        429 => Failed::Limited,
        // OpenRouter's 503: no provider meets the routing asked for (R7
        // errors), which waiting does not fix.
        503 if service == Some(Service::OpenRouter) => Failed::Refused,
        // OpenAI's 503: overloaded (R3).
        503 => Failed::Limited,
        // R2's `_should_retry` retries 408, 409 and every status from 500,
        // as R5 does: a fault of the service, which waiting may fix.
        408 | 409 | 500.. => Failed::Unanswered,
        // Any other 4xx: the service refuses the request as stol sent it
        // (R2 raises it with no retry; R6 names it by what comes next).
        400..=499 => Failed::Refused,
        // A redirect, never followed, or any other status below 400 (the
        // table's row, from R2 and R5: no reply to read).
        _ => Failed::Unanswered,
    }
}

/// Whether a 429's `error.code` means billing (R3).
fn is_billing(code: &str) -> bool {
    BILLING.contains(&code) || code.ends_with(BILLING_ENDING)
}

#[cfg(test)]
mod tests;
