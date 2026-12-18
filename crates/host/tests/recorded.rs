//! **`STOL-ask-recorded`.** The recorded replies (plan item 40.4; decision
//! 0059, points 16 and 17; the note `design/what-ask-follows.md`).
//!
//! Each file under `tests/recorded/<service>/` is one real reply, written
//! by `scripts/record-reply`. These tests read the files as plain JSON:
//! they check each file's shape, that it holds nothing point 17 keeps out,
//! and that its body meets the pinned schemas (`tests/spec/`), a 2xx
//! `CreateChatCompletionResponse` and any other status `ErrorResponse`.
//! Where a body does not, the file's `extends` names what accounts for
//! each failure. The ending each file names (`ends`) is checked by the
//! host's own reading in `tests/ask_ending.rs` (plan item 40.10).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// The folder of the recorded replies.
const RECORDED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/recorded");

/// The copy of the pinned schemas.
const SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/spec/chat-completions.schemas.json"
);

/// The note that pins the specification and lists the extensions.
const NOTE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../design/what-ask-follows.md"
);

/// The commit of the specification the note pins (R1).
const PIN: &str = "6cb34f093610f5c3885658754b398ff7a58eb730";

/// The services a threading may name, and the specification alone, as the
/// folders under `tests/recorded/` (decision 0059, point 9).
const SERVICES: [&str; 4] = ["openai", "openrouter", "ollama", "llama.cpp"];

/// The headers a recorded reply may keep (decision 0059, point 17).
const HEADERS: [&str; 5] = [
    "content-type",
    "retry-after",
    "retry-after-ms",
    "x-request-id",
    "date",
];

/// `completed`, and the nine words an ask may fail with (decision 0059,
/// point 4).
const ENDS: [&str; 10] = [
    "completed",
    "refused",
    "limited",
    "spent",
    "cut",
    "empty",
    "timeout",
    "malformed",
    "unanswered",
    "unasked",
];

/// What a recorded reply may name in `extends`.
struct Extension {
    /// The name a file writes.
    name: &'static str,
    /// The service it belongs to: the folder of the files that name it.
    service: &'static str,
    /// The note's row for it, as the note writes it; `None` when the note
    /// has no row yet, and `why` says what the reply showed.
    row: Option<&'static str>,
    /// What a reply showed that the note's table does not say.
    why: &'static str,
    /// The schema failures it accounts for: the place in the body, with
    /// `*` for an index, and a piece of the failure's message.
    accounts: &'static [(&'static str, &'static str)],
}

/// Every name a recorded reply may write in `extends`.
const EXTENSIONS: &[Extension] = &[
    Extension {
        name: "ollama-reasoning",
        service: "ollama",
        row: Some(
            "| `message.reasoning`, the text of the model's reasoning | extension of OpenRouter and of Ollama |",
        ),
        why: "",
        accounts: &[],
    },
    Extension {
        name: "ollama-no-logprobs",
        service: "ollama",
        row: None,
        why: "Ollama 0.35 leaves `logprobs` out of each choice, which the schema requires",
        accounts: &[("/choices/*", "\"logprobs\"")],
    },
    Extension {
        name: "ollama-ignores-max-completion-tokens",
        service: "ollama",
        row: None,
        why: "Ollama 0.35 answers past `max_completion_tokens` and stops at `max_tokens`; \
              the note says it takes both and prefers `max_completion_tokens`",
        accounts: &[],
    },
];

/// A recorded reply: where it is, and what it holds.
struct Recorded {
    path: PathBuf,
    service: String,
    reply: Map<String, Value>,
}

/// Every recorded reply, in the order of its path.
fn recorded() -> Result<Vec<Recorded>, String> {
    let mut found = Vec::new();
    for service in SERVICES {
        let folder = Path::new(RECORDED).join(service);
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
            let reply = match serde_json::from_str(&text) {
                Ok(Value::Object(reply)) => reply,
                Ok(_) => return Err(format!("{}: not a JSON object", path.display())),
                Err(error) => return Err(format!("{}: {error}", path.display())),
            };
            found.push(Recorded {
                path,
                service: service.to_string(),
                reply,
            });
        }
    }
    Ok(found)
}

/// The note, as text.
fn note() -> Result<String, String> {
    fs::read_to_string(NOTE).map_err(|error| format!("{NOTE}: {error}"))
}

/// A validator for one of the pinned schemas, by its name.
fn validator(schemas: &Value, name: &str) -> Result<jsonschema::Validator, String> {
    let mut root = json!({ "$ref": format!("#/components/schemas/{name}") });
    if let (Some(root), Some(components)) = (root.as_object_mut(), schemas.get("components")) {
        root.insert("components".to_string(), components.clone());
    }
    jsonschema::draft202012::new(&root).map_err(|error| format!("{name}: {error}"))
}

/// A place in a body with each index written `*`.
fn pattern(place: &str) -> String {
    place
        .split('/')
        .map(|part| {
            if !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) {
                "*"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// **`STOL-ask-recorded`.** The copy of the schemas is from the commit the
/// note pins, holds the six schemas it names, and keeps its licence.
#[test]
fn stol_ask_recorded_the_schemas_are_the_pinned_ones() -> Result<(), String> {
    let text = fs::read_to_string(SCHEMAS).map_err(|error| format!("{SCHEMAS}: {error}"))?;
    let schemas: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    assert_eq!(schemas["x-source"]["commit"], PIN);
    assert!(note()?.contains(PIN), "the note pins another commit");
    for name in [
        "CreateChatCompletionRequest",
        "CreateChatCompletionResponse",
        "ChatCompletionResponseMessage",
        "CompletionUsage",
        "Error",
        "ErrorResponse",
    ] {
        validator(&schemas, name)?;
    }
    let licence = Path::new(SCHEMAS).with_file_name("LICENSE");
    let licence =
        fs::read_to_string(&licence).map_err(|error| format!("{}: {error}", licence.display()))?;
    assert!(licence.starts_with("The MIT License"), "{licence}");
    assert!(licence.contains("Copyright (c) OpenAI"), "{licence}");
    Ok(())
}

/// **`STOL-ask-recorded`.** Each file has the shape of decision 0059,
/// point 16, is named by its date, and keeps only the headers point 17
/// lets through.
#[test]
fn stol_ask_recorded_each_file_has_its_shape() -> Result<(), String> {
    let all = recorded()?;
    assert!(!all.is_empty(), "no recorded reply");
    for Recorded {
        path,
        service,
        reply,
    } in &all
    {
        let at = path.display();
        let keys: BTreeSet<&str> = reply.keys().map(String::as_str).collect();
        let allowed = [
            "service",
            "version",
            "date",
            "sent",
            "status",
            "headers",
            "body",
            "body_text",
            "ends",
            "extends",
        ];
        assert!(
            keys.iter().all(|key| allowed.contains(key)),
            "{at}: {keys:?}"
        );
        assert_eq!(reply.get("service"), Some(&json!(service)), "{at}");
        assert!(
            reply.get("version").is_none_or(Value::is_string),
            "{at}: version"
        );
        let date = reply.get("date").and_then(Value::as_str).unwrap_or("");
        assert!(
            date.len() == 10
                && date.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }),
            "{at}: date {date:?}"
        );
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        assert!(
            name.starts_with(&format!("{date}-")),
            "{at}: named by its date"
        );
        assert!(
            reply.get("sent").is_some_and(Value::is_object),
            "{at}: sent"
        );
        let status = reply.get("status").and_then(Value::as_u64).unwrap_or(0);
        assert!((100..600).contains(&status), "{at}: status {status}");
        let headers = reply
            .get("headers")
            .and_then(Value::as_object)
            .ok_or(format!("{at}: headers"))?;
        for (header, value) in headers {
            assert!(HEADERS.contains(&header.as_str()), "{at}: header {header}");
            assert!(value.is_string(), "{at}: header {header}");
        }
        assert!(
            reply.contains_key("body") != reply.get("body_text").is_some_and(Value::is_string),
            "{at}: one of body and body_text"
        );
        let ends = reply.get("ends").and_then(Value::as_str).unwrap_or("");
        assert!(ENDS.contains(&ends), "{at}: ends {ends:?}");
        let extends = reply
            .get("extends")
            .and_then(Value::as_array)
            .ok_or(format!("{at}: extends"))?;
        assert!(extends.iter().all(Value::is_string), "{at}: extends");
    }
    Ok(())
}

/// **`STOL-ask-recorded`.** Point 17: no file holds a key, a cookie, an
/// account's header, a user field, or an address but `localhost`.
#[test]
fn stol_ask_recorded_holds_nothing_secret() -> Result<(), String> {
    for Recorded { path, reply, .. } in recorded()? {
        let at = path.display();
        let text = Value::Object(reply.clone()).to_string().to_lowercase();
        for word in [
            "authorization",
            "bearer ",
            "cookie",
            "openai-organization",
            "openai-project",
        ] {
            assert!(!text.contains(word), "{at}: holds {word:?}");
        }
        for key in ["user", "safety_identifier"] {
            assert!(
                reply.get("sent").and_then(|sent| sent.get(key)).is_none(),
                "{at}: sent holds {key:?}"
            );
        }
        for (i, _) in text.match_indices("://") {
            let after = &text[i + 3..];
            assert!(
                after.starts_with("localhost") || after.starts_with("127.0.0.1"),
                "{at}: an address"
            );
        }
    }
    Ok(())
}

/// **`STOL-ask-recorded`.** Each body meets the pinned schemas, a 2xx
/// `CreateChatCompletionResponse` and any other status `ErrorResponse`; or
/// each failure is accounted for by an extension the file names. Each name
/// is one of [`EXTENSIONS`], of the file's own service.
#[test]
fn stol_ask_recorded_bodies_meet_the_schemas_or_name_why() -> Result<(), String> {
    let text = fs::read_to_string(SCHEMAS).map_err(|error| format!("{SCHEMAS}: {error}"))?;
    let schemas: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let reply = validator(&schemas, "CreateChatCompletionResponse")?;
    let error = validator(&schemas, "ErrorResponse")?;
    for Recorded {
        path,
        service,
        reply: recorded,
    } in recorded()?
    {
        let at = path.display();
        let mut named = Vec::new();
        for name in recorded
            .get("extends")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = name.as_str().unwrap_or("");
            let extension = EXTENSIONS
                .iter()
                .find(|extension| extension.name == name)
                .ok_or(format!("{at}: no extension {name:?}"))?;
            assert_eq!(
                extension.service, service,
                "{at}: {name} is not {service}'s"
            );
            named.push(extension);
        }
        let Some(body) = recorded.get("body") else {
            continue;
        };
        let status = recorded.get("status").and_then(Value::as_u64).unwrap_or(0);
        let schema = if (200..300).contains(&status) {
            &reply
        } else {
            &error
        };
        for failure in schema.iter_errors(body) {
            let place = pattern(&failure.instance_path().to_string());
            let says = failure.to_string();
            assert!(
                named.iter().any(|extension| extension
                    .accounts
                    .iter()
                    .any(|(at, piece)| *at == place && says.contains(piece))),
                "{at}: {place}: {says}: no extension named accounts for it"
            );
        }
    }
    Ok(())
}

/// **`STOL-ask-recorded`.** Each extension a file may name is a row of the
/// note's table, as the note writes it, or says what the reply showed that
/// the note has no row for.
#[test]
fn stol_ask_recorded_each_extension_is_a_row_of_the_note() -> Result<(), String> {
    let note = note()?;
    for extension in EXTENSIONS {
        assert!(SERVICES.contains(&extension.service), "{}", extension.name);
        match extension.row {
            Some(row) => assert!(note.contains(row), "{}: no row {row:?}", extension.name),
            None => assert!(!extension.why.is_empty(), "{}", extension.name),
        }
    }
    Ok(())
}

/// **`STOL-ask-recorded`.** Every service has its folder, and one with no
/// recorded reply yet says so in a README.
#[test]
fn stol_ask_recorded_each_service_has_its_folder() -> Result<(), String> {
    let all = recorded()?;
    for service in SERVICES {
        if all.iter().any(|recorded| recorded.service == service) {
            continue;
        }
        let readme = Path::new(RECORDED).join(service).join("README.md");
        let text = fs::read_to_string(&readme)
            .map_err(|error| format!("{}: {error}", readme.display()))?;
        assert!(text.contains("not yet recorded"), "{}", readme.display());
    }
    Ok(())
}
