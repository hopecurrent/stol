//! **`STOL-ask`.** The request an ask sends, made from a model and a
//! record, with no IO (plan item 40.6). Each rule names where it comes
//! from: decision 0058 or 0059 by point, or the note's references by id
//! (`design/what-ask-follows.md`, `R1` to `R9`).

use serde_json::{Map, Value, json};
use stol_engine::{Ask, Question};

use super::Request;
use crate::threading::SettledModel;

/// **`STOL-ask`.** The request `ask` sends to `model` for `record`, the
/// record as the [`Asked`](stol_engine::Asked) holds it, numbered
/// `number`:
///
/// - one `POST` to the model's address, to which nothing is added
///   (decision 0058, points 13 and 14; R1, `createChatCompletion`);
/// - the headers `Content-Type: application/json` and, only when the model
///   has a key, `Authorization: Bearer <key>`, and no other (decision 0058,
///   point 15; decision 0059, point 19; R1, the request body's media type
///   and the `ApiKeyAuth` bearer scheme);
/// - the body `model`, `messages` read from the record, and `"stream":
///   false` (decision 0058, point 13; R1, `CreateChatCompletionRequest`),
///   with the model's `body` laid over it as a JSON Merge Patch (decision
///   0059, point 9; RFC 7396). stol adds no token cap of its own: a cap is
///   the threading's to write in `body` (decision 0059, point 12).
///
/// # Errors
///
/// Why the record does not hold the fields the ask names, in the type
/// they need: the ask ends `unasked`, and nothing is sent (decision 0058,
/// the table's last row, points 5 and 6).
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "plan item 40.14 hands out the request")
)]
pub(crate) fn request(
    number: u64,
    model: &SettledModel,
    ask: &Ask,
    record: &Value,
) -> Result<Request, String> {
    let messages = messages(&ask.question, record)?;
    let made = json!({
        "model": model.model,
        "messages": messages,
        "stream": false,
    });
    let body = merged(made, &model.body);
    let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    if let Some(key) = &model.key {
        headers.push(("Authorization".to_string(), format!("Bearer {key}")));
    }
    Ok(Request {
        number,
        url: model.url.clone(),
        headers,
        // A `Value` always writes: its keys are strings.
        body: serde_json::to_vec(&body).unwrap_or_default(),
        limit: model.limit,
    })
}

/// The messages `question` reads from `record` (decision 0058, point 5):
///
/// - `prompt`: the system message, the string the field `system` names,
///   when it is written, then the user's message, the string the field
///   `prompt` names (R1, `ChatCompletionRequestSystemMessage` and
///   `ChatCompletionRequestUserMessage`);
/// - `messages`: the list the field names, sent as it is, when it is not
///   empty (R1, `messages` has `minItems: 1`) and each item is an object
///   whose `role` is a string and whose `content` is a string or a list of
///   parts (R1, `ChatCompletionRequestMessage`).
fn messages(question: &Question, record: &Value) -> Result<Value, String> {
    match question {
        Question::Prompt { prompt, system } => {
            let mut messages = Vec::new();
            if let Some(system) = system {
                messages.push(json!({ "role": "system", "content": text(record, system)? }));
            }
            messages.push(json!({ "role": "user", "content": text(record, prompt)? }));
            Ok(Value::Array(messages))
        }
        Question::Messages(field) => {
            let list = match record.get(field) {
                Some(Value::Array(list)) if !list.is_empty() => list,
                Some(Value::Array(_)) => {
                    return Err(format!("the field {field:?} holds no message"));
                }
                Some(_) => return Err(format!("the field {field:?} is not a list of messages")),
                None => return Err(format!("the record has no field {field:?}")),
            };
            match list.iter().position(|message| !is_message(message)) {
                Some(at) => Err(format!(
                    "the message {at} of the field {field:?} is not an object with \"role\", a string, and \"content\", a string or a list"
                )),
                None => Ok(Value::Array(list.clone())),
            }
        }
    }
}

/// The string the field `field` of `record` holds.
fn text<'a>(record: &'a Value, field: &str) -> Result<&'a str, String> {
    match record.get(field) {
        Some(Value::String(text)) => Ok(text),
        Some(_) => Err(format!("the field {field:?} does not hold a string")),
        None => Err(format!("the record has no field {field:?}")),
    }
}

/// Whether `message` is one R1 takes in a request's `messages`: an object
/// whose `role` is a string and whose `content` is a string or a list of
/// parts.
fn is_message(message: &Value) -> bool {
    matches!(message.get("role"), Some(Value::String(_)))
        && matches!(
            message.get("content"),
            Some(Value::String(_) | Value::Array(_))
        )
}

/// `target` with `patch` laid over it as a JSON Merge Patch, as RFC 7396,
/// section 2, writes it: a member given is set, one given as `null` is
/// removed, and an object given is laid over the object there, member by
/// member.
fn merged(target: Value, patch: &Map<String, Value>) -> Value {
    let mut members = match target {
        Value::Object(members) => members,
        // RFC 7396: what is not an object is replaced by one.
        _ => Map::new(),
    };
    for (name, given) in patch {
        match given {
            Value::Null => {
                members.remove(name);
            }
            Value::Object(inner) => {
                let before = members.remove(name).unwrap_or(Value::Null);
                members.insert(name.clone(), merged(before, inner));
            }
            given => {
                members.insert(name.clone(), given.clone());
            }
        }
    }
    Value::Object(members)
}

#[cfg(test)]
mod tests;
