//! **`STOL-ask`.** The laptop sends the request an ask makes and hands back
//! what came back (plan item 40.15; decision 0058, points 11, 12, 15 and
//! 22): a stol started on the laptop asks a model this test serves on its
//! own machine, with or without an image, and the record moves by the
//! answer. A key's variable that is not set stops the start. Nothing
//! reaches the network.

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::routing::post;
use serde_json::{Map, Value, json};
use stol_engine::define::Weave;
use stol_host::ask::{Model, ModelValue};
use stol_host::threading::{FromEnv, UrlValue};
use stol_server::stol::{self, HostConfig, RunningStol};

type TestResult = Result<(), Box<dyn Error>>;

/// A weave that asks `writer` for a draft of the record's idea.
const DRAFTS: &str = r#"{
  "weavecode": 0.1,
  "reaches": { "models": ["writer"] },
  "start": "drafting",
  "state": {
    "drafting": {
      "ask": { "model": "writer", "prompt": "idea", "into": "draft" },
      "move": [{ "completed": "drafted" }, { "failed": "broken" }]
    },
    "drafted": {},
    "broken": {}
  }
}"#;

/// Each body the model was sent.
type Heard = Arc<Mutex<Vec<Value>>>;

/// A model served on a free port of this machine, answering each request
/// with one reply: its address, and each body it was sent.
async fn a_model() -> Result<(String, Heard), Box<dyn Error>> {
    let heard: Heard = Arc::default();
    let kept = Arc::clone(&heard);
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |body: Bytes| {
            let kept = Arc::clone(&kept);
            async move {
                let sent = serde_json::from_slice(&body).unwrap_or(Value::Null);
                kept.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(sent);
                axum::Json(json!({
                    "id": "chatcmpl-1",
                    "model": "m",
                    "choices": [{
                        "index": 0,
                        "message": { "role": "assistant", "content": "A lamp." },
                        "finish_reason": "stop"
                    }]
                }))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    tokio::spawn(async move { axum::serve(listener, app).await });
    Ok((format!("http://{address}/v1/chat/completions"), heard))
}

/// The model `writer`, at `url`, with the key `key` names, when it names
/// one.
fn writer(url: &str, key: Option<&str>) -> BTreeMap<String, Model> {
    let model = Model {
        url: UrlValue::Text(url.to_string()),
        model: ModelValue::Text("m".to_string()),
        key: key.map(|env| FromEnv {
            env: env.to_string(),
        }),
        limit: Duration::from_secs(10),
        service: None,
        body: Map::new(),
    };
    BTreeMap::from([("writer".to_string(), model)])
}

/// [`DRAFTS`] started on a free port, as `config` says.
async fn started(config: HostConfig) -> Result<RunningStol, Box<dyn Error>> {
    let parts = Weave::from_json(DRAFTS)?
        .parts::<Value, ()>("drafts")
        .map_err(|errors| format!("{errors:?}"))?;
    let store = stol_engine::MemoryStore::new();
    Ok(stol::start_at("127.0.0.1:0", parts, store, config).await?)
}

/// Post the idea, and wait until its record leaves `drafting`: the record
/// as it then is.
async fn drafted(stol: &RunningStol) -> Result<Value, Box<dyn Error>> {
    let client = reqwest::Client::new();
    let records = format!("{}/records", stol.base_url());
    let posted = client
        .post(&records)
        .json(&json!({ "id": "i1", "idea": "a lamp that dims itself" }))
        .send()
        .await?;
    assert_eq!(posted.status(), 201);
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(20) {
        let held: Vec<Value> = client.get(&records).send().await?.json().await?;
        if let Some(record) = held.into_iter().find(|held| held["state"] != "drafting") {
            return Ok(record);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Err("the record stayed in drafting".into())
}

/// **`STOL-ask`.** The laptop sends one request to the model's address, and
/// the record moves by the answer, its reply's text in `into`.
#[tokio::test]
async fn stol_ask_the_laptop_sends_the_request_and_the_record_moves() -> TestResult {
    let (url, heard) = a_model().await?;
    let stol = started(HostConfig {
        models: writer(&url, None),
        ..HostConfig::default()
    })
    .await?;
    let record = drafted(&stol).await?;
    assert_eq!(record["state"], "drafted", "{record}");
    assert_eq!(record["record"]["draft"], "A lamp.", "{record}");
    let heard = heard.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(
        heard,
        [json!({
            "model": "m",
            "messages": [{ "role": "user", "content": "a lamp that dims itself" }],
            "stream": false
        })]
    );
    stol.shutdown().await;
    Ok(())
}

/// **`STOL-ask`.** An ask runs no program: with an image, the laptop still
/// sends its request itself, and no container is started.
#[tokio::test]
async fn stol_ask_with_an_image_the_laptop_still_sends_it() -> TestResult {
    let (url, heard) = a_model().await?;
    let stol = started(HostConfig {
        models: writer(&url, None),
        image: Some("stol-test-no-such-image".to_string()),
        ..HostConfig::default()
    })
    .await?;
    let record = drafted(&stol).await?;
    assert_eq!(record["state"], "drafted", "{record}");
    assert_eq!(
        heard.lock().unwrap_or_else(PoisonError::into_inner).len(),
        1
    );
    stol.shutdown().await;
    Ok(())
}

/// **`STOL-ask`.** A model whose key's variable is not set stops the start,
/// as a token's does (decision 0058, point 15), naming the model and not
/// its address.
#[tokio::test]
async fn stol_ask_a_key_not_set_stops_the_start() -> TestResult {
    let url = "http://127.0.0.1:9/v1/chat/completions";
    let refused = started(HostConfig {
        models: writer(url, Some("STOL_TEST_ASKS_SENT_NO_SUCH_KEY")),
        ..HostConfig::default()
    })
    .await;
    let Err(error) = refused else {
        return Err("the stol started".into());
    };
    let said = error.to_string();
    assert!(said.contains("model writer"), "{said}");
    assert!(said.contains("STOL_TEST_ASKS_SENT_NO_SUCH_KEY"), "{said}");
    assert!(!said.contains("127.0.0.1"), "{said}");
    Ok(())
}
