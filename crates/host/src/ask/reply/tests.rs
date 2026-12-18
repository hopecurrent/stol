//! The tests of the reading of a 2xx body (plan item 40.7).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;

/// Reads a body written in a test, with no headers.
fn read_json(body: &Value) -> Reply {
    read(&[], body.to_string().as_bytes())
}

/// A reply in the specification's shape (R1), its first choice's
/// message and `finish_reason` as given.
fn reply(message: &Value, finish: &Value) -> Value {
    json!({
        "id": "chatcmpl-1",
        "object": "chat.completion",
        "created": 1,
        "model": "the-model",
        "choices": [{ "index": 0, "message": message, "finish_reason": finish }],
        "usage": { "prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5 }
    })
}

/// **`STOL-ask-ends`.** A reply with text and `stop` completed, with its
/// text and its `usage`; the log keeps the model, the `id`, the
/// `finish_reason` and the header `x-request-id`. Not a recording: a
/// body in R1's shape.
#[test]
fn stol_ask_ends_text_completed_and_the_log_keeps_who_answered() {
    let body = reply(
        &json!({ "role": "assistant", "content": "Red" }),
        &json!("stop"),
    );
    let headers = [("X-Request-Id".to_string(), "req_1".to_string())];
    let got = read(&headers, body.to_string().as_bytes());
    assert_eq!(
        got.read,
        Read::Completed {
            text: "Red".to_string(),
            usage: Some(json!({ "prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5 })),
        }
    );
    assert_eq!(
        Value::Object(got.log),
        json!({
            "x-request-id": "req_1",
            "model": "the-model",
            "id": "chatcmpl-1",
            "finish_reason": "stop"
        })
    );
}

/// **`STOL-ask-ends`.** A `finish_reason` null, or one not known,
/// with text, completed, and the log keeps the value (R5). Not a
/// recording.
#[test]
fn stol_ask_ends_an_unknown_finish_reason_with_text_completed() {
    for finish in [json!(null), json!("eos"), json!(7)] {
        let got = read_json(&reply(&json!({ "content": "Red" }), &finish));
        assert!(matches!(got.read, Read::Completed { .. }), "{finish}");
        assert_eq!(
            got.log.get("finish_reason"),
            (!finish.is_null()).then_some(&finish)
        );
    }
}

/// **`STOL-ask-ends`.** A reply with no `usage` completed with none.
/// Not a recording.
#[test]
fn stol_ask_ends_no_usage_is_none() {
    let mut body = reply(&json!({ "content": "Red" }), &json!("stop"));
    if let Some(body) = body.as_object_mut() {
        body.remove("usage");
    }
    assert_eq!(
        read_json(&body).read,
        Read::Completed {
            text: "Red".to_string(),
            usage: None
        }
    );
}

/// **`STOL-ask-ends`.** A refusal (R1), even with `stop` (R5), is
/// `refused`, and the log keeps its text; `content_filter` is `refused`
/// too. A refusal of white space only is not one. Not recordings.
#[test]
fn stol_ask_ends_a_refusal_is_refused_and_kept() {
    let got = read_json(&reply(
        &json!({ "content": null, "refusal": "I can't help with that." }),
        &json!("stop"),
    ));
    assert_eq!(got.read, Read::Failed(Failed::Refused));
    assert_eq!(
        got.log.get("refusal"),
        Some(&json!("I can't help with that."))
    );
    let got = read_json(&reply(
        &json!({ "content": "Red" }),
        &json!("content_filter"),
    ));
    assert_eq!(got.read, Read::Failed(Failed::Refused));
    let got = read_json(&reply(
        &json!({ "content": "Red", "refusal": "  " }),
        &json!("stop"),
    ));
    assert!(matches!(got.read, Read::Completed { .. }));
}

/// **`STOL-ask-ends`.** `length` is `cut`, whatever `content` holds
/// (decision 0059, point 5). Not recordings; the recordings test below
/// reads Ollama's.
#[test]
fn stol_ask_ends_length_is_cut_whatever_the_content() {
    for content in [json!("one, two,"), json!(""), json!(null)] {
        let got = read_json(&reply(&json!({ "content": content }), &json!("length")));
        assert_eq!(got.read, Read::Failed(Failed::Cut), "{content}");
    }
}

/// **`STOL-ask-ends`.** A call of a tool is `malformed`: `ask` sends no
/// tools (R1). Not recordings.
#[test]
fn stol_ask_ends_a_tool_call_is_malformed() {
    for finish in ["tool_calls", "function_call"] {
        let got = read_json(&reply(&json!({ "content": null }), &json!(finish)));
        assert_eq!(got.read, Read::Failed(Failed::Malformed), "{finish}");
    }
}

/// **`STOL-ask-ends`.** `content` null, not written, empty, or white
/// space only, is `empty` (R7 errors). Not recordings.
#[test]
fn stol_ask_ends_no_text_is_empty() {
    for message in [
        json!({ "content": null }),
        json!({ "role": "assistant" }),
        json!({ "content": "" }),
        json!({ "content": " \n\t" }),
    ] {
        let got = read_json(&reply(&message, &json!("stop")));
        assert_eq!(got.read, Read::Failed(Failed::Empty), "{message}");
    }
}

/// **`STOL-ask-ends`.** Reasoning is never the answer (decision 0059,
/// point 6): `reasoning` (R7, R8), `reasoning_content` (R9) and
/// `reasoning_details` (R7) beside no text are `empty`, and none is in
/// the log. Not recordings.
#[test]
fn stol_ask_ends_reasoning_is_never_read() {
    let got = read_json(&reply(
        &json!({
            "content": "",
            "reasoning": "thinking",
            "reasoning_content": "thinking",
            "reasoning_details": [{ "type": "reasoning.text", "text": "thinking" }]
        }),
        &json!("stop"),
    ));
    assert_eq!(got.read, Read::Failed(Failed::Empty));
    assert!(!Value::Object(got.log).to_string().contains("thinking"));
}

/// **`STOL-ask-ends`.** Not JSON, JSON that is not an object, `choices`
/// absent, empty or not a list of objects, no `message`, and `content`
/// neither a string nor null are `malformed` (R1); the log keeps the end
/// of a body that is not JSON (R4). Not recordings.
#[test]
fn stol_ask_ends_what_is_not_a_reply_is_malformed() {
    let got = read(&[], b"<html>Bad gateway</html>");
    assert_eq!(got.read, Read::Failed(Failed::Malformed));
    assert_eq!(
        got.log.get("body"),
        Some(&json!("<html>Bad gateway</html>"))
    );
    let long = format!("{}end", "x".repeat(STDERR_TAIL * 2));
    let got = read(&[], long.as_bytes());
    let kept = got.log.get("body").and_then(Value::as_str).unwrap_or("");
    assert!(
        kept.ends_with("end") && kept.len() == STDERR_TAIL,
        "{}",
        kept.len()
    );
    for body in [
        json!([1]),
        json!({ "id": "x" }),
        json!({ "choices": [] }),
        json!({ "choices": [1] }),
        json!({ "choices": [{ "finish_reason": "stop" }] }),
        reply(&json!({ "content": ["Red"] }), &json!("stop")),
        reply(&json!({ "content": 1 }), &json!("stop")),
    ] {
        assert_eq!(
            read_json(&body).read,
            Read::Failed(Failed::Malformed),
            "{body}"
        );
    }
}

/// **`STOL-ask-ends`.** An `error` object in a 200, at the top or in
/// `choices[0]`, ends as the status its `code` names, a number (R7) or
/// a string of digits (decision 0059, point 3); with no status from 400
/// to 599 to read, `unanswered`. The log keeps `code` as written,
/// `type`, `message` and `metadata`. Not recordings: bodies in R7's
/// shape, until plan item 40.24 records OpenRouter's.
#[test]
fn stol_ask_ends_an_error_in_a_200_ends_as_its_status() {
    let top = json!({
        "id": "gen-1",
        "error": {
            "code": 429,
            "message": "Rate limited",
            "metadata": { "provider_name": "P" }
        }
    });
    let got = read_json(&top);
    assert_eq!(got.read, Read::Status(429));
    assert_eq!(
        got.log.get("error"),
        Some(
            &json!({ "code": 429, "message": "Rate limited", "metadata": { "provider_name": "P" } })
        )
    );
    assert_eq!(got.log.get("id"), Some(&json!("gen-1")));
    let in_choice = json!({
        "choices": [{
            "message": { "content": "" },
            "finish_reason": "error",
            "error": { "code": "502", "message": "Provider down" }
        }]
    });
    assert_eq!(read_json(&in_choice).read, Read::Status(502));
    for code in [
        json!(null),
        json!("server_error"),
        json!(200),
        json!(600),
        json!(-1),
        json!(4.5),
    ] {
        let body = json!({ "error": { "code": code, "message": "m" } });
        assert_eq!(
            read_json(&body).read,
            Read::Failed(Failed::Unanswered),
            "{code}"
        );
    }
}

/// **`STOL-ask-ends`.** `finish_reason: "error"` with no error object
/// is `unanswered` (R7 errors), whatever `content` holds. Not a
/// recording.
#[test]
fn stol_ask_ends_finish_reason_error_is_unanswered() {
    let got = read_json(&reply(&json!({ "content": "Re" }), &json!("error")));
    assert_eq!(got.read, Read::Failed(Failed::Unanswered));
}

/// The recorded replies' folder.
fn recorded() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/recorded")
}

/// **`STOL-ask-recorded`.** Every recorded reply of 200 to 299 reads
/// as its `ends` says, and its log keeps no reasoning.
#[test]
fn stol_ask_recorded_every_2xx_reads_as_it_ends() -> Result<(), String> {
    let mut read_any = false;
    for service in fs::read_dir(recorded()).map_err(|error| error.to_string())? {
        let service = service.map_err(|error| error.to_string())?.path();
        if !service.is_dir() {
            continue;
        }
        for file in fs::read_dir(&service).map_err(|error| error.to_string())? {
            let path = file.map_err(|error| error.to_string())?.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let at = path.display().to_string();
            let text = fs::read_to_string(&path).map_err(|error| format!("{at}: {error}"))?;
            let recorded: Value =
                serde_json::from_str(&text).map_err(|error| format!("{at}: {error}"))?;
            let status = recorded["status"].as_u64().unwrap_or(0);
            if !(200..300).contains(&status) {
                continue;
            }
            let body = match (&recorded["body"], &recorded["body_text"]) {
                (Value::String(_) | Value::Null, Value::String(text)) => text.clone().into_bytes(),
                (body, _) => body.to_string().into_bytes(),
            };
            let headers: Vec<(String, String)> = recorded["headers"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, value)| (name.clone(), value.as_str().unwrap_or("").to_string()))
                .collect();
            let got = read(&headers, &body);
            let word = match &got.read {
                Read::Completed { .. } => "completed",
                Read::Failed(failed) => failed.word(),
                Read::Status(status) => {
                    return Err(format!("{at}: status {status}, read by 40.10"));
                }
            };
            assert_eq!(Some(word), recorded["ends"].as_str(), "{at}");
            let reasoning = recorded["body"]["choices"][0]["message"]["reasoning"].as_str();
            if let Some(reasoning) = reasoning {
                assert!(
                    !Value::Object(got.log.clone())
                        .to_string()
                        .contains(reasoning),
                    "{at}: reasoning in the log"
                );
                if let Read::Completed { text, .. } = &got.read {
                    assert!(!text.contains(reasoning), "{at}: reasoning in the text");
                }
            }
            read_any = true;
        }
    }
    assert!(read_any, "no recorded 2xx");
    Ok(())
}
