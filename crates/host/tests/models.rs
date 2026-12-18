//! **`STOL-ask`.** A threading's `models`: what each name binds, as both
//! hosts read it (decision 0058, points 14 to 16; decision 0059, point 9).

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::json;
use stol_host::ask::{Model, ModelValue, Service};
use stol_host::threading::{DEFAULT_LIMIT, FromEnv, Threading, UrlValue};

/// The models `json`, a threading's `models`, read.
fn models(json: &str) -> Result<BTreeMap<String, Model>, String> {
    Threading::from_json(&format!(r#"{{ "models": {json} }}"#))
        .map(|threading| threading.models)
        .map_err(|error| error.to_string())
}

/// Why `json`, a threading's `models`, is not read; empty when it is.
fn refused(json: &str) -> String {
    models(json).err().unwrap_or_default()
}

fn env(name: &str) -> FromEnv {
    FromEnv {
        env: name.to_string(),
    }
}

/// **`STOL-ask`.** Decision 0059's two examples read: `url` and `model` a
/// string or a variable, `key` a variable, `limit` a length of time,
/// `service` a word, and `body` kept as written.
#[test]
fn stol_ask_a_threadings_models_read_as_decision_0059_writes_them() -> Result<(), String> {
    let read = models(
        r#"{
          "writer": {
            "url": { "env": "MODEL_URL" }, "model": "openai/gpt-oss-20b",
            "key": { "env": "MODEL_KEY" }, "limit": "2m", "service": "openrouter",
            "body": { "max_tokens": 800, "reasoning": { "effort": "low" } }
          },
          "local": {
            "url": "http://127.0.0.1:11434/v1/chat/completions",
            "model": { "env": "LOCAL_MODEL" }, "service": "ollama"
          }
        }"#,
    )?;
    let writer = Model {
        url: UrlValue::Env(env("MODEL_URL")),
        model: ModelValue::Text("openai/gpt-oss-20b".to_string()),
        key: Some(env("MODEL_KEY")),
        limit: Duration::from_secs(120),
        service: Some(Service::OpenRouter),
        body: json!({ "max_tokens": 800, "reasoning": { "effort": "low" } })
            .as_object()
            .cloned()
            .unwrap_or_default(),
    };
    let local = Model {
        url: UrlValue::Text("http://127.0.0.1:11434/v1/chat/completions".to_string()),
        model: ModelValue::Env(env("LOCAL_MODEL")),
        key: None,
        limit: DEFAULT_LIMIT,
        service: Some(Service::Ollama),
        body: serde_json::Map::new(),
    };
    assert_eq!(read.get("writer"), Some(&writer));
    assert_eq!(read.get("local"), Some(&local));
    assert_eq!(read.len(), 2);
    Ok(())
}

/// **`STOL-ask`.** Decision 0058, point 16: a model's `limit` left out is
/// a command's, thirty minutes; `service` left out is none, the
/// specification alone (decision 0059, point 9); `body` left out is empty.
/// A threading with no `models` binds none.
#[test]
fn stol_ask_what_a_model_leaves_out() -> Result<(), String> {
    let read = models(r#"{ "m": { "url": "http://x/v1/chat/completions", "model": "m" } }"#)?;
    let model = read.get("m").ok_or("no model m")?;
    assert_eq!(model.limit, DEFAULT_LIMIT);
    assert_eq!(DEFAULT_LIMIT, Duration::from_secs(30 * 60));
    assert_eq!(model.service, None);
    assert_eq!(model.key, None);
    assert!(model.body.is_empty());
    assert!(
        Threading::from_json("{}")
            .map_err(|error| error.to_string())?
            .models
            .is_empty()
    );
    Ok(())
}

/// **`STOL-ask`.** Decision 0059, point 9: `service` is one of three words,
/// each read as its [`Service`]; any other word, or a value that is not a
/// string, is refused in words that list the three.
#[test]
fn stol_ask_a_models_service_is_one_of_three() -> Result<(), String> {
    for service in Service::ALL {
        let json = format!(
            r#"{{ "m": {{ "url": "u", "model": "m", "service": {:?} }} }}"#,
            service.word()
        );
        let read = models(&json)?;
        assert_eq!(read.get("m").and_then(|model| model.service), Some(service));
    }
    for wrong in [r#""openai""#, r#""Ollama""#, "3", "[]"] {
        let error = refused(&format!(
            r#"{{ "m": {{ "url": "u", "model": "m", "service": {wrong} }} }}"#
        ));
        assert!(
            error.contains(
                r#"model m: a model's "service" is one of "openrouter", "ollama", "llama.cpp""#
            ),
            "{wrong}: {error}"
        );
    }
    Ok(())
}

/// **`STOL-ask`.** Decision 0058, point 14, and decision 0025: a key is
/// never written in a threading, only the variable that holds it; `url`
/// and `model` are a string or a variable, and required; `body` is an
/// object (decision 0059, point 9); `limit` is a length of time. Each
/// fault names its model.
#[test]
fn stol_ask_a_models_faults_are_refused_in_words() {
    for (json, says) in [
        (
            r#"{ "m": { "url": "u", "model": "m", "key": "sk-123" } }"#,
            r#"model m: a model's "key" is only { "env": "NAME" }"#,
        ),
        (
            r#"{ "m": { "url": "u", "model": "m", "key": { "value": "x" } } }"#,
            r#"model m: a model's "key" is only { "env": "NAME" }"#,
        ),
        (
            r#"{ "m": { "model": "m" } }"#,
            r#"model m: a model names its "url""#,
        ),
        (
            r#"{ "m": { "url": "u" } }"#,
            r#"model m: a model names its "model""#,
        ),
        (
            r#"{ "m": { "url": 3, "model": "m" } }"#,
            r#"model m: a model's "url" is a string, or { "env": "NAME" }"#,
        ),
        (
            r#"{ "m": { "url": "u", "model": ["m"] } }"#,
            r#"model m: a model's "model" is a string, or { "env": "NAME" }"#,
        ),
        (
            r#"{ "m": { "url": "u", "model": "m", "body": [1] } }"#,
            r#"model m: a model's "body" is a JSON object"#,
        ),
        (
            r#"{ "m": { "url": "u", "model": "m", "limit": "soon" } }"#,
            "model m: ",
        ),
        (
            r#"{ "m": { "url": "u", "model": "m", "temperature": 0 } }"#,
            "model m: unknown field `temperature`, expected one of `url`, `model`, `key`, `limit`, `service`, `body`",
        ),
    ] {
        let error = refused(json);
        assert!(error.contains(says), "{json}: {error}");
    }
}

/// **`STOL-ask`.** As a threading's adapters, its models are said whole:
/// a threading that binds some stands over one that binds none or others.
#[test]
fn stol_ask_the_threading_that_binds_models_stands() -> Result<(), String> {
    let one = Threading::from_json(r#"{ "models": { "a": { "url": "u", "model": "a" } } }"#)
        .map_err(|error| error.to_string())?;
    let other = Threading::from_json(r#"{ "models": { "b": { "url": "u", "model": "b" } } }"#)
        .map_err(|error| error.to_string())?;
    let names = |threading: Threading| threading.models.into_keys().collect::<Vec<_>>();
    assert_eq!(names(one.clone().over(Threading::default())), ["a"]);
    assert_eq!(names(Threading::default().over(one.clone())), ["a"]);
    assert_eq!(names(one.over(other)), ["a"]);
    Ok(())
}

/// **`STOL-ask`.** Decision 0058, point 15: each variable a model names is
/// read at the start, and one not set, or set to nothing, stops it, with
/// the model and the variable named; a model with no `key` is asked with
/// none. A settled model's `Debug` says neither its address nor its key
/// (decision 0031).
#[test]
fn stol_ask_a_models_variable_not_set_stops_the_start() -> Result<(), String> {
    let threading = Threading::from_json(
        r#"{ "models": {
          "writer": { "url": { "env": "MODEL_URL" }, "model": { "env": "MODEL_NAME" },
                      "key": { "env": "MODEL_KEY" }, "limit": "2m", "body": { "max_tokens": 9 } },
          "local": { "url": "http://127.0.0.1:11434/v1/chat/completions", "model": "llama3.2" }
        } }"#,
    )
    .map_err(|error| error.to_string())?;
    let set = |unset: &'static str| {
        move |name: &str| match name {
            _ if name == unset => None,
            "MODEL_URL" => Some("https://model.example/v1/chat/completions".to_string()),
            "MODEL_NAME" => Some("gpt-oss".to_string()),
            "MODEL_KEY" => Some("the-key".to_string()),
            _ => Some(String::new()),
        }
    };

    let settled = threading.settled_models(set("NONE"))?;
    let writer = settled.get("writer").ok_or("no writer")?;
    assert_eq!(writer.url, "https://model.example/v1/chat/completions");
    assert_eq!(writer.model, "gpt-oss");
    assert_eq!(writer.key.as_deref(), Some("the-key"));
    assert_eq!(writer.limit, Duration::from_secs(120));
    assert_eq!(writer.body.get("max_tokens"), Some(&json!(9)));
    let local = settled.get("local").ok_or("no local")?;
    assert_eq!(local.key, None);
    assert_eq!(local.model, "llama3.2");
    let said = format!("{writer:?}");
    assert!(!said.contains("the-key"), "{said}");
    assert!(!said.contains("model.example"), "{said}");

    for (unset, what) in [
        ("MODEL_KEY", "the key"),
        ("MODEL_URL", "the address"),
        ("MODEL_NAME", "the model's name"),
    ] {
        let error = threading
            .settled_models(set(unset))
            .err()
            .unwrap_or_default();
        assert_eq!(
            error,
            format!(
                "model writer: the environment variable {unset} is not set, and {what} is read from it"
            )
        );
    }
    // Set to nothing is not set.
    let empty = |name: &str| {
        (name != "MODEL_KEY")
            .then(|| "x".to_string())
            .or(Some(String::new()))
    };
    let error = threading.settled_models(empty).err().unwrap_or_default();
    assert!(error.contains("MODEL_KEY is not set"), "{error}");
    Ok(())
}
