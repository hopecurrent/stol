//! **`STOL-ask-stand-in`.** A case stands in for a model (decision 0058,
//! point 24; decision 0059, point 18): how one ask ends, as its answer in
//! the case says, with `reply` and `usage`, with `ended`, `status` and
//! `wait`, or with a recorded reply read through the host's own reading
//! (`Ending::of`, plan item 40.10).

use std::path::Path;

use serde_json::{Map, Value};
use stol_engine::Ask;
use stol_host::ask::{Answer as Came, Ending, Failed, Service};

use super::case::Answer;

/// How `ask` ends as `answer` says, at `now`, in Unix milliseconds; a
/// recorded reply is read from `folder`, the case's. Or why it cannot be
/// told: a recorded reply that cannot be read. The answer is one for an
/// ask, as the case was read ([`Answer::ask_keys`]).
pub(super) fn ending(
    ask: &Ask,
    answer: &Answer,
    folder: &Path,
    now: u64,
) -> Result<Ending, String> {
    if let Some(text) = &answer.reply {
        return Ok(Ending::completed(ask, text, answer.usage.clone()));
    }
    if let Some(word) = &answer.ended {
        let failed = Failed::ALL
            .into_iter()
            .find(|failed| failed.word() == word)
            .ok_or_else(|| format!("`ended` is `{word}`, not one of the nine words"))?;
        return Ok(Ending::Failed {
            failed,
            status: answer.status,
            wait: answer.wait,
            log: Map::new(),
        });
    }
    let named = answer.recorded.as_deref().unwrap_or_default();
    let path = folder.join(named);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("the recorded reply {named}: {error}"))?;
    let (service, came) =
        recorded(&text).map_err(|error| format!("the recorded reply {named}: {error}"))?;
    Ok(Ending::of(ask, service, &came, now))
}

/// The service a recorded reply names, and the answer it holds, from its
/// file's `text` (decision 0059, point 16): `service`, one of the three a
/// threading names or `openai`, the specification alone; `status`;
/// `headers`, each a string; and the body, `body` as JSON or `body_text`
/// as it came.
pub(super) fn recorded(text: &str) -> Result<(Option<Service>, Came), String> {
    let reply: Map<String, Value> =
        serde_json::from_str(text).map_err(|error| format!("not a JSON object: {error}"))?;
    let service = match reply.get("service").and_then(Value::as_str) {
        Some("openai") => None,
        Some(word) => Some(
            Service::ALL
                .into_iter()
                .find(|service| service.word() == word)
                .ok_or_else(|| format!("`service` is `{word}`, not a service stol knows"))?,
        ),
        None => return Err("it has no `service`".to_string()),
    };
    let status = reply
        .get("status")
        .and_then(Value::as_u64)
        .and_then(|status| u16::try_from(status).ok())
        .ok_or("it has no `status`")?;
    let mut headers = Vec::new();
    for (name, value) in reply
        .get("headers")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let value = value
            .as_str()
            .ok_or_else(|| format!("its header `{name}` is not a string"))?;
        headers.push((name.clone(), value.to_string()));
    }
    let body = match (reply.get("body"), reply.get("body_text")) {
        (Some(body), None) => body.to_string().into_bytes(),
        (None, Some(Value::String(text))) => text.clone().into_bytes(),
        _ => return Err("it holds not one of `body` and `body_text`".to_string()),
    };
    Ok((
        service,
        Came::Came {
            status,
            headers,
            body,
        },
    ))
}
