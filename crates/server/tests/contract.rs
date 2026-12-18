//! The contract every place passes, run against the laptop's adapter
//! (decision 0035, point 5).
//!
//! **`STOL-host`.** The place here is the laptop as `stol` runs it: a stol
//! started on a free local port ([`stol::start_at`]), asked over real HTTP,
//! with real time and real processes. Each leaf of the contract's
//! threading is run with `sh -c`, as it is written, after a line that says
//! what it was handed; the program that is not there is run as a list, and
//! never starts. Each event is handed to one adapter, a command that
//! writes it to a file. The model the weave asks is served by the test on
//! a free local port, answering each request as the contract says
//! ([`contract::answers`]), and the laptop sends to it over real HTTP. The
//! store is in memory, one of whose writes fails
//! when a case says ([`contract::Flaky`]). The cases are
//! `crates/host/tests/support/contract.rs`, which the host alone and the
//! Worker run too.

#[path = "../../host/tests/support/contract.rs"]
mod contract;

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::{Value, json};
use stol_engine::define::{Weave, read_duration};
use stol_host::ask::{Model, ModelValue};
use stol_host::host::reasons;
use stol_host::threading::{Adapter, Token, UrlValue};
use stol_server::command::{Leaf, Leaves};
use stol_server::stol::{self, HostConfig, RunningStol};

use contract::{Answers, Asked, Breaker, Case, Flaky, Place, Sent};

type Failure = Box<dyn Error + Send + Sync>;
type TestResult = Result<(), Failure>;

/// How long a wait for what the laptop does off to one side may take.
const PATIENCE: Duration = Duration::from_secs(15);

/// How often a wait looks.
const PAUSE: Duration = Duration::from_millis(10);

/// How long the laptop is given to say an event no case expects, after the
/// last one it expects.
const QUIET: Duration = Duration::from_millis(200);

/// A folder in the temporary directory, of this process and one case,
/// removed when dropped: where the laptop writes the events and the
/// commands it ran.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> std::io::Result<Self> {
        let folder = format!("stol-contract-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(folder);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// The path of `name` in the folder, as `sh` reads it, quoted.
    fn quoted(&self, name: &str) -> String {
        format!("'{}'", self.0.join(name).display())
    }

    /// The lines of the file `name`; none when there is none.
    fn lines(&self, name: &str) -> Vec<String> {
        let read = std::fs::read_to_string(self.0.join(name)).unwrap_or_default();
        read.lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_string)
            .collect()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The model the contract's weave asks, served on a free local port: each
/// request answered as [`contract::answers`] says, one past the model's
/// limit by a wait well past it. Its address.
async fn a_model() -> Result<String, Failure> {
    let answer = |body: Bytes| async move {
        match contract::answers(&body) {
            Answers::Came {
                status,
                headers,
                body,
            } => {
                let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
                let mut response = (status, body).into_response();
                for (name, value) in headers {
                    if let (Ok(name), Ok(value)) = (name.parse(), value.parse()) {
                        let _ = response
                            .headers_mut()
                            .insert::<axum::http::HeaderName>(name, value);
                    }
                }
                response
            }
            Answers::Late => {
                tokio::time::sleep(contract::MODEL_LIMIT * 10).await;
                StatusCode::OK.into_response()
            }
        }
    };
    let app = axum::Router::new().route(contract::MODEL_PATH, axum::routing::post(answer));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    tokio::spawn(async move { axum::serve(listener, app).await });
    Ok(format!("http://{address}{}", contract::MODEL_PATH))
}

/// The laptop serving the contract's stol, and where it writes.
struct Laptop {
    stol: RunningStol,
    client: reqwest::Client,
    breaker: Breaker,
    scratch: Scratch,
}

impl Laptop {
    /// The laptop for `case`: the contract's leaves, each first writing
    /// what it was handed to `started`; one adapter, which writes each
    /// event to `events`.
    async fn open(case: &Case) -> Result<Self, Failure> {
        let scratch = Scratch::new(case.name)?;
        let mut leaves = Leaves::none();
        for leaf in contract::LEAVES {
            let traced = format!(
                "printf '%s\\t%s\\n' {} \"$(cat)\" >> {}; {}",
                leaf.name,
                scratch.quoted("started"),
                leaf.command
            );
            let limit = read_duration(leaf.limit)?;
            leaves = leaves.bound(leaf.name, Leaf::command(traced).limited(limit));
        }
        let events = scratch.quoted("events");
        let written: Adapter = serde_json::from_value(json!({
            "command": format!("cat >> {events}; echo >> {events}"),
            "hears": ["trace"]
        }))?;
        let model = Model {
            url: UrlValue::Text(a_model().await?),
            model: ModelValue::Text(contract::MODEL_NAME.to_string()),
            key: None,
            limit: contract::MODEL_LIMIT,
            service: None,
            body: serde_json::Map::new(),
        };
        let config = HostConfig {
            models: BTreeMap::from([(contract::MODEL.to_string(), model)]),
            leaves,
            folder: Some(scratch.0.clone()),
            token: case.token.and_then(Token::new),
            adapters: vec![written.settle(|_| None)?],
            weave: Some(contract::WEAVE.to_string()),
            ..HostConfig::default()
        };
        let parts = Weave::from_json(contract::WEAVE)?
            .parts::<Value, ()>(contract::NAME)
            .map_err(reasons)?;
        let breaker = Breaker::default();
        let store = Flaky::new(breaker.clone());
        let stol = stol::start_at(("127.0.0.1", 0), parts, store, config).await?;
        Ok(Self {
            stol,
            client: reqwest::Client::new(),
            breaker,
            scratch,
        })
    }

    /// Wait until the file `name` has lines that `enough` says are
    /// enough, and say them.
    async fn wait_for(
        &self,
        name: &str,
        enough: impl Fn(&[String]) -> bool,
    ) -> Result<Vec<String>, String> {
        let began = Instant::now();
        loop {
            let lines = self.scratch.lines(name);
            if enough(&lines) {
                return Ok(lines);
            }
            if began.elapsed() > PATIENCE {
                return Err(format!("the laptop wrote no more to {name} than {lines:?}"));
            }
            tokio::time::sleep(PAUSE).await;
        }
    }
}

impl Place for Laptop {
    async fn send(&mut self, asked: &Asked) -> Result<Sent, String> {
        let method = reqwest::Method::from_bytes(asked.method.as_bytes())
            .map_err(|error| error.to_string())?;
        let url = format!("{}{}", self.stol.base_url(), asked.target);
        let mut request = self.client.request(method, url);
        if let Some(content_type) = asked.content_type {
            request = request.header(reqwest::header::CONTENT_TYPE, content_type);
        }
        if let Some(key) = &asked.key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some(authorization) = &asked.authorization {
            request = request.header(reqwest::header::AUTHORIZATION, authorization);
        }
        let response = request
            .body(asked.body.clone())
            .send()
            .await
            .map_err(|error| error.to_string())?;
        let header = |name: reqwest::header::HeaderName| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
        };
        let content_type = header(reqwest::header::CONTENT_TYPE);
        let allow = header(reqwest::header::ALLOW);
        let challenge = header(reqwest::header::WWW_AUTHENTICATE);
        let status = response.status().as_u16();
        let body = response.bytes().await.map_err(|error| error.to_string())?;
        Ok(Sent {
            status,
            content_type,
            allow,
            challenge,
            body: body.to_vec(),
        })
    }

    async fn pass(&mut self, ms: u64) -> Result<(), String> {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        Ok(())
    }

    async fn end(&mut self, said: usize) -> Result<(), String> {
        let ended = |lines: &[String]| {
            let ended = lines
                .iter()
                .filter(|line| line.contains("\"stol.command.ended\""))
                .count();
            ended >= said
        };
        self.wait_for("events", ended).await.map(|_| ())
    }

    async fn store_fails(&mut self, after: usize) -> Result<(), String> {
        self.breaker.after(after);
        Ok(())
    }

    async fn events(&mut self, expected: usize) -> Result<Vec<String>, String> {
        self.wait_for("events", |lines| lines.len() >= expected)
            .await?;
        tokio::time::sleep(QUIET).await;
        Ok(self.scratch.lines("events"))
    }

    async fn started(&mut self) -> Result<Vec<(String, Value)>, String> {
        self.scratch
            .lines("started")
            .iter()
            .map(|line| {
                let (name, record) = line.split_once('\t').unwrap_or((line, ""));
                let record =
                    serde_json::from_str(record).map_err(|error| format!("{error}: {line}"))?;
                Ok((name.to_string(), record))
            })
            .collect()
    }
}

/// Run the case `name` against the laptop's adapter.
async fn check(name: &str) -> TestResult {
    let case = contract::case(name)?;
    let mut place = Laptop::open(&case).await?;
    let ran = contract::run(&mut place, &case).await;
    place.stol.shutdown().await;
    ran?;
    Ok(())
}

/// One test for each case, named as the case is.
macro_rules! cases {
    ($($(#[$meta:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$meta])*
            #[tokio::test]
            async fn $name() -> TestResult {
                check(stringify!($name)).await
            }
        )*

        /// The cases run here, by name.
        const RUN: &[&str] = &[$(stringify!($name)),*];
    };
}

cases![
    stol_arrival_a_post_is_held,
    stol_side_channel_a_post_refused,
    stol_arrival_the_same_key_posted_twice,
    decision_0025_a_post_with_no_token,
    stol_http_each_refusal_route_gives,
    stol_http_submit_a_post_past_two_mebibytes,
    stol_exit_a_command_that_completes,
    stol_exit_a_command_that_fails,
    stol_exit_a_command_past_its_limit,
    stol_exit_a_command_that_never_starts,
    stol_gone_a_record_with_nowhere_to_go,
    stol_timeout_a_wait_that_ends,
    stol_timeout_a_wake_the_store_could_not_keep,
    decision_0035_an_ending_the_store_could_not_keep,
    decision_0035_a_never_started_ending_the_store_could_not_keep,
    decision_0035_a_refused_post_the_store_could_not_keep,
    stol_http_held_records_listed_and_filtered,
    stol_patch_a_patch_that_opens_a_way_out,
    stol_patch_a_patch_while_a_command_runs,
    stol_delete_a_record_deleted,
    stol_delete_a_delete_while_a_command_runs,
    stol_ask_ends_an_ask_that_completed,
    stol_ask_ends_an_ask_refused,
    stol_ask_ends_an_ask_limited,
    stol_ask_ends_an_ask_spent,
    stol_ask_ends_an_ask_cut,
    stol_ask_ends_an_ask_empty,
    stol_ask_ends_an_ask_malformed,
    stol_ask_ends_an_ask_unanswered,
    stol_ask_ends_an_ask_timeout,
    stol_ask_ends_an_ask_unasked,
];

/// **Decision 0035, point 5.** Every case of the contract is run on the
/// laptop, and nothing else is.
#[test]
fn decision_0035_every_case_of_the_contract_is_run_on_the_laptop() {
    let mut run = RUN.to_vec();
    let mut cases = contract::names();
    run.sort_unstable();
    cases.sort_unstable();
    assert_eq!(run, cases);
}
