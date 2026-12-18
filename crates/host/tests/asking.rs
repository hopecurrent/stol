//! **`STOL-ask`.** The host hands out each request an ask makes, and hears
//! what came back (plan item 40.14; decision 0058, points 12 to 15;
//! decision 0059, points 13 and 19): the request is made from the model the
//! threading binds and the record, the answer is read into an ending by
//! decision 0059's table and moves the record, and the events and the log
//! say the ask as they say a command. A record that lacks what its ask reads
//! is asked nothing and ends `unasked`; a host started again ends an ask a
//! record was waiting on as `unanswered` (`STOL-restart`, decision 0053).
//! The answers here are written in the test; none is a recording.

use std::collections::BTreeMap;
use std::error::Error;
use std::time::Duration;

use serde_json::{Map, Value, json};
use stol_engine::define::Weave;
use stol_engine::{Held, MemoryStore};
use stol_host::Served;
use stol_host::ask::{Answer, Service};
use stol_host::event::LOG_KEEP;
use stol_host::host::{Host, Told, placed, reasons};
use stol_host::request::Request;
use stol_host::serve::WeaveId;
use stol_host::threading::SettledModel;

type TestResult = Result<(), Box<dyn Error>>;

type Hosted = Host<Value, MemoryStore<Value>>;

/// The time the tests start at, in Unix milliseconds.
const T0: u64 = 1_800_000_000_000;

/// The key the model is bound with: never said in an event or a log.
const KEY: &str = "sk-never-said";

/// The model's address: never said in an event or a log.
const URL: &str = "http://127.0.0.1:9/v1/chat/completions";

/// The weave of decision 0058, with a way out for `unasked`.
const DRAFTS: &str = r#"{
  "weavecode": 0.1,
  "reaches": { "models": ["writer"] },
  "start": "drafting",
  "state": {
    "drafting": {
      "ask": { "model": "writer", "system": "brief", "prompt": "idea", "into": "draft", "usage": "spent" },
      "move": [
        { "completed": "drafted" },
        { "failed": "waiting", "when": { "eq": [{ "query": "ended" }, "limited"] } },
        { "failed": "unasked", "when": { "eq": [{ "query": "ended" }, "unasked"] } },
        { "failed": "broken" }
      ]
    },
    "waiting": { "move": [{ "after": "1m", "go": "drafting" }] },
    "drafted": {},
    "unasked": {},
    "broken": {}
  }
}"#;

/// The model `writer`, bound as a threading binds one, with a key.
fn writer() -> SettledModel {
    let mut body = Map::new();
    body.insert("max_tokens".to_string(), json!(100));
    SettledModel {
        url: URL.to_string(),
        model: "gpt-oss:20b".to_string(),
        key: Some(KEY.to_string()),
        limit: Duration::from_secs(120),
        service: Some(Service::Ollama),
        body,
    }
}

/// The host over [`DRAFTS`] and `store`, with one adapter that hears every
/// event, asking `writer`.
fn host_over(store: MemoryStore<Value>) -> Result<Hosted, Box<dyn Error>> {
    let parts = Weave::from_json(DRAFTS)?
        .parts::<Value, ()>("drafts")
        .map_err(reasons)?;
    let stol = placed(parts, "https://drafts.example")?;
    let adapter =
        serde_json::from_value(json!({ "url": "https://events.test", "hears": ["trace"] }))?;
    let told = Told {
        weave: WeaveId::of("drafts", DRAFTS.as_bytes()),
        written: None,
        token: None,
        adapters: vec![adapter],
        log_keep: LOG_KEEP,
    };
    let models = BTreeMap::from([("writer".to_string(), writer())]);
    Ok(Host::new(stol, store, told)?.with_models(models))
}

/// `record` posted at [`T0`].
fn post(host: &mut Hosted, record: &Value) -> TestResult {
    let (response, _) = host.fetch(&Request::post("/records", record.to_string()), T0);
    assert_eq!(response.status, 201, "{}", response.body);
    Ok(())
}

/// The idea and its brief, as decision 0058 posts them.
fn idea() -> Value {
    json!({ "id": "i1", "idea": "a lamp that dims itself", "brief": "Draft it in three lines." })
}

/// The one record held.
fn the_held(host: &Hosted) -> Result<Held<Value>, Box<dyn Error>> {
    let held = host.store().every_held()?;
    held.into_iter()
        .next()
        .ok_or_else(|| "no record held".into())
}

/// An answer of `status` with `body`, and `headers`.
fn came(status: u16, headers: &[(&str, &str)], body: &Value) -> Answer {
    Answer::Came {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
        body: body.to_string().into_bytes(),
    }
}

/// A reply of 200 with `text`, as R1 writes one.
fn reply(text: &str) -> Answer {
    let body = json!({
        "id": "chatcmpl-1",
        "model": "gpt-oss:20b",
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": text }, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 9, "completion_tokens": 3, "total_tokens": 12 }
    });
    came(200, &[("content-type", "application/json")], &body)
}

/// Each event said since this was last asked, as JSON.
fn events(host: &mut Hosted) -> Result<Vec<Value>, Box<dyn Error>> {
    host.deliveries()
        .iter()
        .map(|delivery| Ok(serde_json::from_str(&delivery.body)?))
        .collect()
}

/// **`STOL-ask`.** A record that enters a state that asks makes one
/// request: a `POST` to the model's address with `Content-Type` and the
/// key, the body `model`, `messages` from the record and `"stream": false`
/// with `body` laid over it; the ask is said `started` as `ask writer`. Its
/// answer moves the record with its patch, and is said `ended` with the
/// status where an exit is and what is kept of the answer where a stderr
/// is, as the record's log says them.
#[test]
fn stol_ask_a_request_is_handed_out_and_its_answer_moves_the_record() -> TestResult {
    let mut host = host_over(MemoryStore::new())?;
    post(&mut host, &idea())?;
    let (requests, wake) = host.requests(T0);
    assert_eq!(wake, None);
    let [request] = requests.as_slice() else {
        return Err(format!("{requests:?}").into());
    };
    assert_eq!(request.url, URL);
    assert_eq!(request.limit, Duration::from_secs(120));
    assert_eq!(
        request.headers,
        [
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Authorization".to_string(), format!("Bearer {KEY}")),
        ]
    );
    let sent: Value = serde_json::from_slice(&request.body)?;
    assert_eq!(
        sent,
        json!({
            "model": "gpt-oss:20b",
            "messages": [
                { "role": "system", "content": "Draft it in three lines." },
                { "role": "user", "content": "a lamp that dims itself" }
            ],
            "stream": false,
            "max_tokens": 100
        })
    );
    let said = events(&mut host)?;
    assert_eq!(said[1]["type"], "stol.command.started");
    assert_eq!(
        said[1]["data"],
        json!({ "from": "drafting", "command": "ask writer" })
    );

    let (kept, _) = host.answered(request.number, &reply("A lamp."), T0 + 2_000);
    assert_eq!(kept, Ok(()));
    let held = the_held(&host)?;
    assert_eq!(held.state, "drafted");
    assert_eq!(held.record()["draft"], "A lamp.");
    assert_eq!(held.record()["spent"]["total_tokens"], 12);
    let kept = json!({ "model": "gpt-oss:20b", "id": "chatcmpl-1", "finish_reason": "stop" });
    let entry = held.log.last().ok_or("no entry")?;
    assert_eq!(entry.exit, Some(200));
    let logged: Value = serde_json::from_str(entry.stderr.as_deref().unwrap_or_default())?;
    assert_eq!(logged, kept);
    let said = events(&mut host)?;
    let ended = said
        .iter()
        .find(|event| event["type"] == "stol.command.ended")
        .ok_or("no ended")?;
    assert_eq!(ended["data"]["command"], "ask writer");
    assert_eq!(ended["data"]["exit"], 200);
    assert_eq!(ended["data"]["duration_ms"], 2_000);
    let stderr: Value = serde_json::from_str(ended["data"]["stderr"].as_str().unwrap_or_default())?;
    assert_eq!(stderr, kept);
    assert_eq!(
        host.log(),
        [format!("stol: ask {}: {kept}", request.number)]
    );
    Ok(())
}

/// **`STOL-ask-ends`.** An answer that failed hands its word, `status` and
/// `wait` to the ways out for one try, and keeps none of them in the
/// record: a 429 with `Retry-After` is `limited`, and the record waits.
#[test]
fn stol_ask_ends_a_429_moves_the_record_to_wait() -> TestResult {
    let mut host = host_over(MemoryStore::new())?;
    post(&mut host, &idea())?;
    let (requests, _) = host.requests(T0);
    let number = requests.first().ok_or("no request")?.number;
    let error =
        json!({ "error": { "message": "slow down", "type": "rate_limit_error", "code": null } });
    let answer = came(429, &[("retry-after", "20")], &error);
    let (kept, _) = host.answered(number, &answer, T0 + 10);
    assert_eq!(kept, Ok(()));
    let held = the_held(&host)?;
    assert_eq!(held.state, "waiting");
    assert_eq!(held.record(), &idea());
    let said = events(&mut host)?;
    let ended = said
        .iter()
        .find(|event| event["type"] == "stol.command.ended")
        .ok_or("no ended")?;
    assert_eq!(ended["data"]["exit"], 429);
    assert_eq!(ended["data"]["message"], "ended limited");
    Ok(())
}

/// **`STOL-ask-ends`.** No answer within the model's limit ends `timeout`,
/// and the move says `TimedOut`, as for a command past its limit.
#[test]
fn stol_ask_ends_no_answer_within_the_limit_is_timed_out() -> TestResult {
    let mut host = host_over(MemoryStore::new())?;
    post(&mut host, &idea())?;
    let (requests, _) = host.requests(T0);
    let number = requests.first().ok_or("no request")?.number;
    let none = Answer::NoneCame {
        why: "no answer".to_string(),
        limit_passed: true,
    };
    let (kept, _) = host.answered(number, &none, T0 + 120_000);
    assert_eq!(kept, Ok(()));
    let held = the_held(&host)?;
    assert_eq!(held.state, "broken");
    let entry = held.log.last().ok_or("no entry")?;
    assert_eq!(entry.reason, stol_engine::step::Reason::TimedOut);
    assert_eq!(host.log(), [format!("stol: ask {number}: timeout")]);
    Ok(())
}

/// **`STOL-ask-ends`.** A record that lacks what its ask reads is asked
/// nothing: no request is handed out, the host asks to be woken at once,
/// and at that wake the ask ends `unasked`, saying why in the log.
#[test]
fn stol_ask_ends_a_record_lacking_the_prompt_is_unasked() -> TestResult {
    let mut host = host_over(MemoryStore::new())?;
    post(&mut host, &json!({ "id": "i1", "brief": "Draft it." }))?;
    let (requests, wake) = host.requests(T0);
    assert!(requests.is_empty());
    assert_eq!(wake, Some(T0));
    assert_eq!(host.alarm(T0), None);
    let held = the_held(&host)?;
    assert_eq!(held.state, "unasked");
    let entry = held.log.last().ok_or("no entry")?;
    assert_eq!(entry.exit, None);
    let logged: Value = serde_json::from_str(entry.stderr.as_deref().unwrap_or_default())?;
    assert_eq!(
        logged,
        json!({ "message": "the record has no field \"idea\"" })
    );
    Ok(())
}

/// **`STOL-restart`.** A host started over a store whose record was
/// waiting on an ask asks to be woken at once, hands out no request, and at
/// that wake ends the ask `unanswered` (decision 0053; decision 0059, the
/// table's third row): the record takes its `failed` way out.
#[test]
fn stol_restart_an_ask_the_last_host_left_waiting_is_unanswered() -> TestResult {
    let mut host = host_over(MemoryStore::new())?;
    post(&mut host, &idea())?;
    let (requests, _) = host.requests(T0);
    assert_eq!(requests.len(), 1);

    let mut host = host_over(host.store().clone())?;
    assert_eq!(host.sooner(T0 + 5_000), Some(0));
    assert_eq!(host.alarm(T0 + 5_000), None);
    let (requests, _) = host.requests(T0 + 5_000);
    assert!(requests.is_empty());
    let held = the_held(&host)?;
    assert_eq!(held.state, "broken");
    let said = events(&mut host)?;
    let ended = said
        .iter()
        .find(|event| event["type"] == "stol.command.ended")
        .ok_or("no ended")?;
    assert_eq!(ended["data"]["message"], "ended unanswered");
    assert_eq!(ended["data"]["duration_ms"], 5_000);
    Ok(())
}

/// **Decision 0031.** Neither the key nor the address is said in an event
/// or a line of the log, whatever the ask ended with.
#[test]
fn an_ask_never_says_its_key_or_its_address() -> TestResult {
    let mut host = host_over(MemoryStore::new())?;
    post(&mut host, &idea())?;
    let (requests, _) = host.requests(T0);
    let number = requests.first().ok_or("no request")?.number;
    let _ = host.answered(number, &reply("A lamp."), T0 + 1);
    let mut said: Vec<String> = host.deliveries().into_iter().map(|d| d.body).collect();
    said.extend(host.log());
    let (record, _) = host.fetch(&Request::get("/records"), T0 + 2);
    said.push(record.body);
    for line in said {
        assert!(!line.contains(KEY), "{line}");
        assert!(!line.contains("127.0.0.1"), "{line}");
    }
    Ok(())
}
