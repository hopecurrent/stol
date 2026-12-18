use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::{REFUSED, REQUEST, extensions};
use crate::ask::Service;

/// The copy of the pinned schemas the tests hold (R1).
const SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/spec/chat-completions.schemas.json"
);

/// The note that lists each service's extensions.
const NOTE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../design/what-ask-follows.md"
);

/// The properties `schema` names, its own and those of each schema it
/// takes in through `$ref` or `allOf`.
fn properties(schema: &Value, all: &Map<String, Value>, into: &mut BTreeSet<String>) {
    if let Some(Value::String(reference)) = schema.get("$ref") {
        let name = reference.rsplit('/').next().unwrap_or_default();
        if let Some(referred) = all.get(name) {
            properties(referred, all, into);
        }
    }
    if let Some(Value::Array(parts)) = schema.get("allOf") {
        for part in parts {
            properties(part, all, into);
        }
    }
    if let Some(Value::Object(own)) = schema.get("properties") {
        into.extend(own.keys().cloned());
    }
}

/// **`STOL-ask-body`.** [`REQUEST`] is every property of
/// `CreateChatCompletionRequest` in the pinned schema, and nothing else (R1).
#[test]
fn stol_ask_body_the_request_names_are_the_pinned_schemas() -> Result<(), String> {
    let text = std::fs::read_to_string(SCHEMAS).map_err(|error| error.to_string())?;
    let file: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let all = file
        .pointer("/components/schemas")
        .and_then(Value::as_object)
        .ok_or("no components.schemas")?;
    let request = all
        .get("CreateChatCompletionRequest")
        .ok_or("no CreateChatCompletionRequest")?;
    let mut pinned = BTreeSet::new();
    properties(request, all, &mut pinned);
    let listed: BTreeSet<String> = REQUEST.iter().map(ToString::to_string).collect();
    assert_eq!(listed, pinned);
    Ok(())
}

/// **`STOL-ask-body`.** The ten names a `body` may not write are each a
/// property of the request, and no service's extension is one (decision
/// 0059, point 11).
#[test]
fn stol_ask_body_the_refused_are_the_requests_and_extensions_are_not() {
    for name in REFUSED {
        assert!(REQUEST.contains(&name), "{name}");
    }
    for service in Service::ALL {
        for name in extensions(service) {
            assert!(!REQUEST.contains(name), "{service}: {name}");
        }
    }
}

/// **`STOL-ask-body`.** Each extension is a row of the note's table of what
/// a request may carry, a row that names its service.
#[test]
fn stol_ask_body_each_extension_is_a_row_of_the_note() -> Result<(), String> {
    let note = std::fs::read_to_string(NOTE).map_err(|error| error.to_string())?;
    let table = note
        .split("**What a request may carry**")
        .nth(1)
        .and_then(|rest| rest.split("**What a reply holds**").next())
        .ok_or("the note has no table of what a request may carry")?;
    for service in Service::ALL {
        let named = match service {
            Service::OpenRouter => "OpenRouter",
            Service::Ollama => "Ollama",
            Service::LlamaCpp => "llama.cpp",
        };
        for name in extensions(service) {
            let quoted = format!("`{name}`");
            assert!(
                table.lines().any(|row| row.starts_with('|')
                    && row.contains(&quoted)
                    && row.contains(named)),
                "{service}: no row of the note lists {quoted} for {named}"
            );
        }
    }
    Ok(())
}
