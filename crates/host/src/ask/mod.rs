//! **`STOL-ask`.** What the host decides of an ask, and what a place is
//! told and says of one (decisions 0058 and 0059): the model a threading
//! binds a name to ([`Model`]) and the service it is ([`Service`]), the
//! request a place sends ([`Request`]), what a place says came back
//! ([`Answer`]), the nine words an ask that failed ends with ([`Failed`]),
//! and how an ask ended ([`Ending`]).
//!
//! A place only sends the request and says what came back, or that nothing
//! did, as it runs a command and says how it ended (decision 0035). The
//! request and the answer hold an address, headers, a body, a limit and a
//! status, and nothing of a model, so an HTTP request of a threading
//! (decision 0036) is sent and read through them too. Only the files of
//! this module know the chat-completions shape, each one plan item's.

use std::fmt;
use std::time::Duration;

use serde_json::{Map, Value};

use crate::threading::{FromEnv, UrlValue};

mod ending;
mod reply;
mod request;
pub(crate) mod spec;
mod status;
mod wait;

pub use ending::BODY_MOST;
pub(crate) use request::request;

/// **`STOL-ask-body`.** The service a threading says a model is, under its
/// `service`: it turns on that service's extensions and nothing more
/// (decision 0059, point 9). Left out, a model is the specification alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    /// OpenRouter (`openrouter`).
    OpenRouter,
    /// Ollama (`ollama`).
    Ollama,
    /// llama.cpp's server (`llama.cpp`).
    LlamaCpp,
}

impl Service {
    /// The three, in the decision's order.
    pub const ALL: [Self; 3] = [Self::OpenRouter, Self::Ollama, Self::LlamaCpp];

    /// The word a threading writes under `service`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::Ollama => "ollama",
            Self::LlamaCpp => "llama.cpp",
        }
    }
}

impl fmt::Display for Service {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.word())
    }
}

/// **`STOL-ask`.** What a threading binds a model's name to, under
/// `models` (decision 0058, point 14; decision 0059, point 9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// The whole address of the chat-completions endpoint, to which stol
    /// adds nothing.
    pub url: UrlValue,
    /// The service's own name for the model, sent as the body's `model`.
    pub model: ModelValue,
    /// The variable that holds the key, sent as `Authorization: Bearer
    /// <the key>`; none for a service that needs no key.
    pub key: Option<FromEnv>,
    /// How long an answer is waited for.
    pub limit: Duration,
    /// The service the model is, when the threading says one.
    pub service: Option<Service>,
    /// What the request carries beyond what stol writes, laid over its
    /// body as a merge patch (RFC 7396); empty when not written.
    pub body: Map<String, Value>,
}

/// The service's name for a model as a threading writes it: the name, or
/// the environment variable that holds it, `{ "env": "NAME" }`, as an
/// address is written ([`UrlValue`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelValue {
    /// The name, written in the threading.
    Text(String),
    /// The variable that holds the name.
    Env(FromEnv),
}

/// **`STOL-ask`.** A request for a place to send: one `POST`, with no
/// redirect followed and no answer waited for past `limit`.
///
/// Its `Debug` never says the address or a header's value: either may be
/// read from a variable, and a header may hold the key (decision 0031).
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    /// The ask's number, the [`Asked`](stol_engine::Asked)'s: the place
    /// hands it back with the [`Answer`].
    pub number: u64,
    /// The address the request is sent to.
    pub url: String,
    /// Each header sent, its name and its value, in the order sent.
    pub headers: Vec<(String, String)>,
    /// The body sent, as bytes.
    pub body: Vec<u8>,
    /// How long the answer is waited for.
    pub limit: Duration,
}

impl fmt::Debug for Request {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<&str> = self.headers.iter().map(|(name, _)| name.as_str()).collect();
        formatter
            .debug_struct("Request")
            .field("number", &self.number)
            .field("url", &"..")
            .field("headers", &headers)
            .field("body", &format_args!("{} bytes", self.body.len()))
            .field("limit", &self.limit)
            .finish()
    }
}

/// **`STOL-ask-ends`.** What a place says came back for a [`Request`]: an
/// answer, or that none came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// An answer came.
    Came {
        /// Its status.
        status: u16,
        /// Each header, its name and its value, as it came.
        headers: Vec<(String, String)>,
        /// Its body, as bytes, as far as the place read it.
        body: Vec<u8>,
    },
    /// No answer came.
    NoneCame {
        /// Why, in the place's words: no connection, a host that stopped
        /// while it waited.
        why: String,
        /// Whether the request's limit passed before an answer came.
        limit_passed: bool,
    },
}

/// **`STOL-ask-ends`.** How an ask that failed ended: one of nine words,
/// one for each thing a weave may want to do next (decision 0059, point 4).
/// The ways out read it as `{ "query": "ended" }` for one try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// The service refuses this question as stol sent it.
    Refused,
    /// The service said to wait.
    Limited,
    /// The account cannot pay.
    Spent,
    /// The reply reached its token cap.
    Cut,
    /// An answer with no text.
    Empty,
    /// No answer within the model's limit.
    Timeout,
    /// An answer stol cannot read as a reply.
    Malformed,
    /// No answer, or a fault of the service.
    Unanswered,
    /// The record lacks what the ask reads, and nothing was sent.
    Unasked,
}

impl Failed {
    /// The nine, in the decision's order.
    pub const ALL: [Self; 9] = [
        Self::Refused,
        Self::Limited,
        Self::Spent,
        Self::Cut,
        Self::Empty,
        Self::Timeout,
        Self::Malformed,
        Self::Unanswered,
        Self::Unasked,
    ];

    /// The word a guard compares `{ "query": "ended" }` with.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Limited => "limited",
            Self::Spent => "spent",
            Self::Cut => "cut",
            Self::Empty => "empty",
            Self::Timeout => "timeout",
            Self::Malformed => "malformed",
            Self::Unanswered => "unanswered",
            Self::Unasked => "unasked",
        }
    }
}

impl fmt::Display for Failed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.word())
    }
}

/// **`STOL-ask-ends`.** How an ask ended (decision 0059, the table of
/// endings and point 13).
#[derive(Debug, Clone, PartialEq)]
pub enum Ending {
    /// The ask completed.
    Completed {
        /// The patch laid over the record: `into`, and `usage` when the
        /// ask names it.
        patch: Value,
        /// What the record's log keeps of the answer.
        log: Map<String, Value>,
    },
    /// The ask failed.
    Failed {
        /// How it failed.
        failed: Failed,
        /// The answer's status, when one came.
        status: Option<u16>,
        /// How many seconds the service said to wait, when it said.
        wait: Option<u64>,
        /// What the record's log keeps of the answer.
        log: Map<String, Value>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **`STOL-ask-ends`.** The nine words, in the order decision 0059,
    /// point 4 says them.
    #[test]
    fn stol_ask_ends_the_nine_words_in_the_decisions_order() {
        let words: Vec<&str> = Failed::ALL.iter().map(|failed| failed.word()).collect();
        assert_eq!(
            words,
            [
                "refused",
                "limited",
                "spent",
                "cut",
                "empty",
                "timeout",
                "malformed",
                "unanswered",
                "unasked"
            ]
        );
    }

    /// **`STOL-ask-body`.** The three services, by the words a threading
    /// writes.
    #[test]
    fn stol_ask_body_the_three_services_by_their_words() {
        let words: Vec<&str> = Service::ALL.iter().map(|service| service.word()).collect();
        assert_eq!(words, ["openrouter", "ollama", "llama.cpp"]);
    }

    /// A request's `Debug` says neither its address nor a header's value.
    #[test]
    fn a_request_never_says_its_address_or_its_key() {
        let request = Request {
            number: 1,
            url: "http://model.example/v1/chat/completions".to_string(),
            headers: vec![("authorization".to_string(), "Bearer the-key".to_string())],
            body: b"{}".to_vec(),
            limit: Duration::from_secs(120),
        };
        let said = format!("{request:?}");
        assert!(!said.contains("the-key"), "{said}");
        assert!(!said.contains("model.example"), "{said}");
        assert!(said.contains("authorization"), "{said}");
    }
}
