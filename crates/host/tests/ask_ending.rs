//! **`STOL-ask-ends`.** Every recorded reply, run through to its ending
//! (plan item 40.10; decision 0059, points 16 and 18). Each file under
//! `tests/recorded/<service>/` states the ending it must give, under `ends`;
//! the host's own reading, `Ending::of`, must give that ending, the service
//! taken from the file's folder (`openai` is the specification alone).
//! `tests/recorded.rs` checks the files' shape.

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};
use stol_engine::{Ask, Question};
use stol_host::ask::{Answer, Ending, Service};

/// The folder of the recorded replies.
const RECORDED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/recorded");

/// Each folder under `tests/recorded/`, and the service a threading names
/// for it (decision 0059, point 9).
const SERVICES: [(&str, Option<Service>); 4] = [
    ("openai", None),
    ("openrouter", Some(Service::OpenRouter)),
    ("ollama", Some(Service::Ollama)),
    ("llama.cpp", Some(Service::LlamaCpp)),
];

/// An ask that takes the text and the usage, as decision 0058's does.
fn the_ask() -> Ask {
    Ask {
        state: "drafting".to_string(),
        model: "writer".to_string(),
        question: Question::prompt("idea"),
        into: "draft".to_string(),
        usage: Some("spent".to_string()),
    }
}

/// The answer a recorded reply holds: its status, its headers, and its
/// body as bytes, `body` written as JSON or `body_text` as it came.
fn answer(reply: &Map<String, Value>) -> Result<Answer, String> {
    let status = reply
        .get("status")
        .and_then(Value::as_u64)
        .and_then(|status| u16::try_from(status).ok())
        .ok_or("no status")?;
    let headers = reply
        .get("headers")
        .and_then(Value::as_object)
        .map(|headers| {
            headers
                .iter()
                .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let body = match (reply.get("body"), reply.get("body_text")) {
        (Some(body), None) => body.to_string().into_bytes(),
        (None, Some(Value::String(text))) => text.clone().into_bytes(),
        _ => return Err("not one of `body` and `body_text`".to_string()),
    };
    Ok(Answer::Came {
        status,
        headers,
        body,
    })
}

/// The word an ending says: `completed`, or the word it failed with.
fn word(ending: &Ending) -> &'static str {
    match ending {
        Ending::Completed { .. } => "completed",
        Ending::Failed { failed, .. } => failed.word(),
    }
}

/// **`STOL-ask-ends`.** Each recorded reply ends as its `ends` says; one
/// that completed sets `into` to its text, and one that failed has its
/// status. At least one file is read.
#[test]
fn stol_ask_ends_every_recorded_reply_ends_as_it_states() -> Result<(), String> {
    let mut read = 0;
    let mut disagree = Vec::new();
    for (folder, service) in SERVICES {
        let folder = Path::new(RECORDED).join(folder);
        let mut paths = fs::read_dir(&folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("{}: {error}", folder.display()))?;
        paths.sort();
        for path in paths {
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let text = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let Ok(Value::Object(reply)) = serde_json::from_str(&text) else {
                return Err(format!("{}: not a JSON object", path.display()));
            };
            let answer = answer(&reply).map_err(|error| format!("{}: {error}", path.display()))?;
            let ends = reply.get("ends").and_then(Value::as_str);
            let ending = Ending::of(&the_ask(), service, &answer, 0);
            if ends != Some(word(&ending)) {
                disagree.push(format!(
                    "{}: states {ends:?}, ends {ending:?}",
                    path.display()
                ));
            }
            match (&ending, &answer) {
                (Ending::Completed { patch, .. }, _) => {
                    let text = reply
                        .get("body")
                        .and_then(|body| body.pointer("/choices/0/message/content"));
                    assert_eq!(patch.get("draft"), text, "{}", path.display());
                }
                (Ending::Failed { status, .. }, Answer::Came { status: came, .. }) => {
                    assert_eq!(*status, Some(*came), "{}", path.display());
                }
                (Ending::Failed { .. }, Answer::NoneCame { .. }) => {}
            }
            read += 1;
        }
    }
    assert!(read > 0, "no recorded reply under {RECORDED}");
    assert!(disagree.is_empty(), "{disagree:#?}");
    Ok(())
}
