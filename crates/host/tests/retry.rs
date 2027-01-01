//! **`STOL-retry`** (decision 0023, point 8): a state's command that runs
//! out of time is waited on and run once more, and a record reaches its
//! completed way out only after the retried command completes.
//!
//! This is the host's end of the retry, driven as the laptop's and the
//! Worker's adapters drive it: a record posted, the command the host says
//! to start, an ending reported as a timeout (`Cause::Timeout`), the wake
//! the host asks for after the state's `retry`, the command started again
//! at that wake, an ending reported as successful, and the record moved to
//! its completed state. The events the host says to its adapters are read
//! as the contract reads them (`crates/host/tests/support/contract.rs`),
//! except that here the host alone is handed each one directly.
//!
//! The host is the host over a store in memory ([`MemoryStore`]) and no
//! place at all: the test is its only place, and hands it the time.

use std::error::Error;

use serde_json::{Value, json};
use stol_engine::MemoryStore;
use stol_engine::define::{Weave, read_duration};
use stol_host::event::LOG_KEEP;
use stol_host::host::{End, Host, Ran, Told, placed, reasons};
use stol_host::request::Request;
use stol_host::serve::{WeaveId, command_out_of_time};
use stol_host::threading::Adapter;

type TestResult = Result<(), Box<dyn Error>>;

/// The stol's name, which each event's `source` says.
const NAME: &str = "retry";

/// Where the stol is reached: what its manifest's `endpoint` says, and
/// where the test's one adapter is told its events go.
const ENDPOINT: &str = "https://retry.example";

/// The time every step of a test happens at, in Unix milliseconds: the
/// host is told it, and no clock runs.
const NOW: u64 = 1_800_000_000_000;

/// `NOW` plus this is when the host asks to be woken after a timeout: the
/// `working` state's `retry`, in milliseconds.
const RETRY: u64 = 50;

/// The weave: one state that runs a command and retries it once, after
/// [`RETRY`], when it runs out of time; `done` when it completed, `broken`
/// when it failed twice or otherwise. `run` names no leaf: the host alone
/// says what to start, and this test reports how it ended.
const WEAVE: &str = r#"{
  "weavecode": 0.1,
  "start": "working",
  "state": {
    "working": {
      "run": "true",
      "retry": "50ms",
      "move": [
        { "completed": "done" },
        { "failed": "broken" }
      ]
    },
    "done": {},
    "broken": {}
  }
}"#;

/// The host over a store in memory, its one adapter hearing the trace.
fn open() -> Result<Host<Value, MemoryStore<Value>>, Box<dyn Error>> {
    let parts = Weave::from_json(WEAVE)?
        .parts::<Value, ()>(NAME)
        .map_err(reasons)?;
    let stol = placed(parts, ENDPOINT)?;
    let adapter: Adapter = serde_json::from_value(json!({
        "url": format!("{ENDPOINT}/events"),
        "hears": ["trace"]
    }))?;
    let told = Told {
        weave: WeaveId::of(NAME, WEAVE.as_bytes()),
        written: Some(WEAVE.to_string()),
        token: None,
        adapters: vec![adapter],
        log_keep: LOG_KEEP,
    };
    Ok(Host::new(stol, MemoryStore::new(), told)?)
}

/// `POST /records` of `{"id": id}`, with `id` as its `Idempotency-Key`.
fn post(id: &str) -> Request {
    let mut request = Request::post("/records", json!({ "id": id }).to_string());
    request.idempotency_key = Some(format!("\"{id}\""));
    request
}

/// **`STOL-timeout`** / **`STOL-exit`.** How a command that ran past its
/// limit ended, as a place says it: not waited for, and timed out.
fn timed_out() -> Ran {
    Ran {
        end: End::Unwaited(command_out_of_time(
            read_duration("50ms").unwrap_or_default(),
        )),
        stdout: Vec::new(),
        stderr: Vec::new(),
        timed_out: true,
    }
}

/// How a command that completed ended, as a place says it: exit 0.
fn succeeded() -> Ran {
    Ran {
        end: End::Status(0),
        stdout: Vec::new(),
        stderr: Vec::new(),
        timed_out: false,
    }
}

/// The number of each command the host says to start now.
fn commands(host: &mut Host<Value, MemoryStore<Value>>) -> Vec<u64> {
    host.commands()
        .into_iter()
        .map(|started| started.number)
        .collect()
}

/// Take each event the host has said since this was last asked, as the
/// CloudEvent it wrote, into `said`.
///
/// # Errors
///
/// When an event the host wrote is not JSON, which it never is.
fn drain(
    host: &mut Host<Value, MemoryStore<Value>>,
    said: &mut Vec<Value>,
) -> Result<(), Box<dyn Error>> {
    for delivery in host.deliveries() {
        said.push(serde_json::from_str(&delivery.body)?);
    }
    Ok(())
}

/// The `type` of each event, in order.
fn types(said: &[Value]) -> Vec<String> {
    said.iter()
        .map(|event| event["type"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The state the one record is held in, as `GET /records` says it.
fn held_state(host: &mut Host<Value, MemoryStore<Value>>, now: u64) -> TestResult2 {
    let (response, _) = host.fetch(&Request::get("/records"), now);
    let held: Value = serde_json::from_str(&response.body)?;
    Ok(held[0]["state"].as_str().unwrap_or_default().to_string())
}

/// A result of a state read.
type TestResult2 = Result<String, Box<dyn Error>>;

/// **`STOL-retry`.** A record is posted; its state's command runs and ends
/// as a timeout; the host asks to be woken after the state's `retry` and
/// runs no call while the record waits; at that wake the command is started
/// again, once; it ends successfully; the record takes its completed way
/// out. Nothing moved the record for the timeout: the retry is the wait,
/// and the events say so.
#[test]
fn stol_retry_a_timeout_is_waited_on_and_the_command_run_again() -> TestResult {
    let mut host = open()?;
    let mut said = Vec::new();

    // 2. Post a record to the stol: it is held in `working`.
    let (response, _) = host.fetch(&post("c1"), NOW);
    assert_eq!(response.status, 201, "the post is held: {}", response.body);
    drain(&mut host, &mut said)?;

    // 3. The host says to start the state's command.
    let first = commands(&mut host);
    assert_eq!(first.len(), 1, "the state's command is started once");
    drain(&mut host, &mut said)?;

    // 4-5. The command ends as a timeout, and the host says to wake after
    // the retry's wait. No call runs while the record waits.
    let (kept, wake) = host.command_ended(first[0], &timed_out(), NOW);
    assert!(kept.is_ok(), "the ending is kept: {kept:?}");
    assert_eq!(
        wake,
        Some(NOW + RETRY),
        "the host asks to be woken after the retry duration"
    );
    assert!(
        host.commands().is_empty(),
        "no call runs while the record waits"
    );
    drain(&mut host, &mut said)?;

    // 6-7. The host is woken at that time, and says to start the command
    // again: the retry fired, as a new command.
    let next = host.alarm(NOW + RETRY);
    assert!(next.is_none(), "nothing is due once the retry runs");
    drain(&mut host, &mut said)?;
    let again = commands(&mut host);
    assert_eq!(again.len(), 1, "the retried command is started once");
    assert_ne!(again[0], first[0], "the retry is a new command");
    drain(&mut host, &mut said)?;

    // 8. The retried command ends successfully.
    let (kept, _) = host.command_ended(again[0], &succeeded(), NOW + RETRY);
    assert!(kept.is_ok(), "the ending is kept: {kept:?}");
    drain(&mut host, &mut said)?;

    // 9. The record took its completed way out: it is in `done`.
    assert_eq!(
        held_state(&mut host, NOW + RETRY)?,
        "done",
        "the record reached the completed state"
    );

    // 10. The events, in order: posted, started, ended as a timeout (no
    // move), started again, ended exit 0, moved to `done`.
    assert_eq!(
        types(&said),
        [
            "stol.record.posted",
            "stol.command.started",
            "stol.command.ended",
            "stol.command.started",
            "stol.command.ended",
            "stol.record.moved",
        ],
        "the events of a retried command"
    );
    assert_eq!(
        said[2]["data"]["reason"], "TimedOut",
        "the retry is a timeout"
    );
    assert_eq!(said[4]["data"]["exit"], 0, "the retry completed");
    assert_eq!(said[5]["data"]["from"], "working");
    assert_eq!(said[5]["data"]["to"], "done");
    assert_eq!(said[5]["data"]["reason"], "Completed");
    Ok(())
}

/// **`STOL-retry`.** A command that runs out of time twice is retried only
/// once: the record's second timeout takes its failed way out, as any
/// other failure does, and reaches `broken`.
#[test]
fn stol_retry_a_second_timeout_takes_the_failed_way_out() -> TestResult {
    let mut host = open()?;
    let mut said = Vec::new();

    let (response, _) = host.fetch(&post("c1"), NOW);
    assert_eq!(response.status, 201, "the post is held: {}", response.body);
    drain(&mut host, &mut said)?;
    let first = commands(&mut host);
    drain(&mut host, &mut said)?;

    let (kept, wake) = host.command_ended(first[0], &timed_out(), NOW);
    assert!(kept.is_ok(), "the ending is kept: {kept:?}");
    assert_eq!(wake, Some(NOW + RETRY), "the first timeout waits the retry");
    drain(&mut host, &mut said)?;

    assert!(
        host.alarm(NOW + RETRY).is_none(),
        "the retry runs, nothing due"
    );
    drain(&mut host, &mut said)?;
    let again = commands(&mut host);
    assert_eq!(again.len(), 1, "the retried command is started once");
    drain(&mut host, &mut said)?;

    // The retried command times out too: the retry is spent, and the record
    // takes its failed way out at once, with no further wake.
    let (kept, wake) = host.command_ended(again[0], &timed_out(), NOW + RETRY);
    assert!(kept.is_ok(), "the ending is kept: {kept:?}");
    assert!(wake.is_none(), "a spent retry asks for no wake");
    assert!(host.commands().is_empty(), "no third command is started");
    drain(&mut host, &mut said)?;

    assert_eq!(
        held_state(&mut host, NOW + RETRY)?,
        "broken",
        "the second timeout reached the failed state"
    );
    assert_eq!(
        types(&said),
        [
            "stol.record.posted",
            "stol.command.started",
            "stol.command.ended",
            "stol.command.started",
            "stol.command.ended",
            "stol.record.moved",
        ],
        "the events of a command that timed out twice"
    );
    assert_eq!(said[5]["data"]["from"], "working");
    assert_eq!(said[5]["data"]["to"], "broken");
    assert_eq!(said[5]["data"]["reason"], "TimedOut", "a timed-out failure");
    Ok(())
}
