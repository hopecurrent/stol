//! The tests of the word for a status (plan item 40.8).

use std::fs;
use std::path::Path;

use serde_json::json;

use super::*;

/// Words a body written in a test, with no headers.
fn read_json(status: u16, body: &Value, service: Option<Service>) -> Worded {
    read(status, &[], body.to_string().as_bytes(), service)
}

/// An error body in R1's shape, with `code` as given.
fn error(code: &Value) -> Value {
    json!({ "error": { "message": "m", "type": "t", "param": null, "code": code } })
}

/// **`STOL-ask-ends`.** A 429 whose `code` means billing is `spent`, as is
/// every 402 (R3, R4, R7); any other 429, a number among them, is
/// `limited` (R2, R3). Not recordings: bodies in R1's shape, until plan
/// item 40.24 records OpenAI's and OpenRouter's.
#[test]
fn stol_ask_ends_billing_is_spent_and_a_rate_limit_is_limited() {
    for code in [
        "insufficient_quota",
        "credit_balance_exhausted",
        "organization_usage_limit_exceeded",
        "monthly_spend_limit_exceeded",
        "project_spend_limit_exceeded",
    ] {
        let got = read_json(429, &error(&json!(code)), None);
        assert_eq!(got.failed, Failed::Spent, "{code}");
    }
    for code in [
        json!("rate_limit_exceeded"),
        json!(null),
        json!(429),
        json!("insufficient_quota_soon"),
    ] {
        let got = read_json(429, &error(&code), None);
        assert_eq!(got.failed, Failed::Limited, "{code}");
    }
    assert_eq!(read(429, &[], b"", None).failed, Failed::Limited);
    for body in [error(&json!(402)), json!({})] {
        let got = read_json(402, &body, Some(Service::OpenRouter));
        assert_eq!(got.failed, Failed::Spent, "{body}");
    }
}

/// **`STOL-ask-ends`.** A 503 is `refused` from a model whose `service` is
/// `openrouter` (R7), and `limited` from any other (R3). Not recordings.
#[test]
fn stol_ask_ends_503_by_the_models_service() {
    let body = error(&json!(503));
    assert_eq!(
        read_json(503, &body, Some(Service::OpenRouter)).failed,
        Failed::Refused
    );
    for service in [None, Some(Service::Ollama), Some(Service::LlamaCpp)] {
        assert_eq!(
            read_json(503, &body, service).failed,
            Failed::Limited,
            "{service:?}"
        );
    }
}

/// **`STOL-ask-ends`.** 408, 409, every status from 500 but 503, a
/// redirect and any other status below 400 are `unanswered` (R2, R5); any
/// other 4xx is `refused` (R2, R6). Not recordings.
#[test]
fn stol_ask_ends_the_rest_by_the_table() {
    for status in [
        408, 409, 500, 501, 502, 504, 529, 599, 600, 301, 302, 304, 100, 204,
    ] {
        assert_eq!(
            word(status, None, Some(Service::OpenRouter)),
            Failed::Unanswered,
            "{status}"
        );
    }
    for status in [400, 401, 403, 404, 413, 422, 451, 499] {
        assert_eq!(word(status, None, None), Failed::Refused, "{status}");
    }
}

/// **`STOL-ask-ends`.** The log keeps the error's `code` as written, a
/// string or a number, its `type`, `message` and OpenRouter's `metadata`,
/// and `x-request-id`; of a body that is not JSON, its end (R4). Not
/// recordings.
#[test]
fn stol_ask_ends_the_log_keeps_the_error() {
    let body = json!({
        "error": {
            "code": 402,
            "message": "Insufficient credits",
            "metadata": { "provider_name": "P" },
            "param": "x"
        },
        "user_id": "kept nowhere"
    });
    let headers = [("x-request-id".to_string(), "req_2".to_string())];
    let got = read(402, &headers, body.to_string().as_bytes(), None);
    assert_eq!(
        Value::Object(got.log),
        json!({
            "x-request-id": "req_2",
            "error": {
                "code": 402,
                "message": "Insufficient credits",
                "metadata": { "provider_name": "P" }
            }
        })
    );
    let got = read(502, &[], b"<html>502 Bad Gateway</html>\n", None);
    assert_eq!(got.failed, Failed::Unanswered);
    assert_eq!(
        Value::Object(got.log),
        json!({ "body": "<html>502 Bad Gateway</html>" })
    );
    let got = read(500, &[], b"[1]", None);
    assert!(got.log.is_empty());
}

/// The service a recorded reply's folder names; `openai` is the
/// specification alone.
fn service_of(folder: &str) -> Result<Option<Service>, String> {
    match folder {
        "openai" => Ok(None),
        folder => Service::ALL
            .into_iter()
            .find(|service| service.word() == folder)
            .map(Some)
            .ok_or(format!("no service {folder}")),
    }
}

/// **`STOL-ask-recorded`.** Every recorded reply whose status is not 200
/// to 299 words as its `ends` says, and its log keeps its error.
#[test]
fn stol_ask_recorded_every_error_words_as_it_ends() -> Result<(), String> {
    let recorded = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/recorded");
    let mut read_any = false;
    for folder in fs::read_dir(recorded).map_err(|error| error.to_string())? {
        let folder = folder.map_err(|error| error.to_string())?.path();
        if !folder.is_dir() {
            continue;
        }
        let name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        let service = service_of(name)?;
        for file in fs::read_dir(&folder).map_err(|error| error.to_string())? {
            let path = file.map_err(|error| error.to_string())?.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let at = path.display().to_string();
            let text = fs::read_to_string(&path).map_err(|error| format!("{at}: {error}"))?;
            let recorded: Value =
                serde_json::from_str(&text).map_err(|error| format!("{at}: {error}"))?;
            let status = recorded["status"].as_u64().unwrap_or(0);
            if (200..300).contains(&status) {
                continue;
            }
            let status = u16::try_from(status).map_err(|error| format!("{at}: {error}"))?;
            let body = match &recorded["body_text"] {
                Value::String(text) => text.clone().into_bytes(),
                _ => recorded["body"].to_string().into_bytes(),
            };
            let headers: Vec<(String, String)> = recorded["headers"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, value)| (name.clone(), value.as_str().unwrap_or("").to_string()))
                .collect();
            let got = read(status, &headers, &body, service);
            assert_eq!(Some(got.failed.word()), recorded["ends"].as_str(), "{at}");
            if let Some(message) = recorded["body"]["error"]["message"].as_str() {
                assert_eq!(
                    got.log.get("error").and_then(|error| error.get("message")),
                    Some(&json!(message)),
                    "{at}"
                );
            }
            read_any = true;
        }
    }
    assert!(read_any, "no recorded error");
    Ok(())
}
