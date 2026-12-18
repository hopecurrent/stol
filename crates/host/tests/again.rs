//! An ending the store could not keep, said again by the host itself
//! (decision 0035, "Where the two hosts differ"; finding 130).
//!
//! **`STOL-exit`.** A place hands each ending in once. One the store could
//! not keep the host remembers, asks to be woken a second on, and says
//! again at that wake, before its step, until it is kept. The contract
//! (`support/contract.rs`) holds every place to the whole of it; these are
//! the turns it does not take: a wake that comes early, a retry the store
//! fails again, a place that says the ending again first, and a wake whose
//! own step fails while an ending is owed.

#[path = "support/contract.rs"]
mod contract;

use std::error::Error;

use serde_json::{Value, json};
use stol_engine::define::Weave;
use stol_host::event::LOG_KEEP;
use stol_host::host::{End, Host, Ran, Told, placed, reasons};
use stol_host::request::Request;
use stol_host::serve::WeaveId;
use stol_host::threading::RETRY_MS;

use contract::{Breaker, Flaky, T0};

type TestResult = Result<(), Box<dyn Error>>;

type Hosted = Host<Value, Flaky>;

/// The host over the contract's weave and a store whose writes fail as
/// the breaker says.
fn host() -> Result<(Hosted, Breaker), Box<dyn Error>> {
    let breaker = Breaker::default();
    Ok((host_over(Flaky::new(breaker.clone()))?, breaker))
}

/// The host over the contract's weave and `store`, with one adapter that
/// hears how a command ended.
fn host_over(store: Flaky) -> Result<Hosted, Box<dyn Error>> {
    host_of(contract::WEAVE, store)
}

/// The host over `weave`, written as JSON, and `store`, with one adapter
/// that hears how a command ended.
fn host_of(weave: &str, store: Flaky) -> Result<Hosted, Box<dyn Error>> {
    let parts = Weave::from_json(weave)?
        .parts::<Value, ()>(contract::NAME)
        .map_err(reasons)?;
    let stol = placed(parts, contract::ENDPOINT)?;
    let adapter = serde_json::from_value(
        json!({ "url": "https://events.test", "hears": ["stol.command.ended"] }),
    )?;
    let told = Told {
        weave: WeaveId::of(contract::NAME, weave.as_bytes()),
        written: Some(weave.to_string()),
        token: None,
        adapters: vec![adapter],
        log_keep: LOG_KEEP,
    };
    Ok(Host::new(stol, store, told)?)
}

/// A record posted to `completes` at [`T0`], and the number of the command
/// it started.
fn started(host: &mut Hosted) -> Result<u64, Box<dyn Error>> {
    let body = json!({ "id": "c1" }).to_string();
    let mut request = Request::post("/records", body);
    request.query = Some("state=completes".to_string());
    let (response, _) = host.fetch(&request, T0);
    assert_eq!(response.status, 201, "{}", response.body);
    let commands = host.commands();
    let first = commands.first().ok_or("no command started")?;
    Ok(first.number)
}

/// Exit 0, nothing printed.
fn completed() -> Ran {
    Ran {
        end: End::Status(0),
        stdout: Vec::new(),
        stderr: Vec::new(),
        timed_out: false,
    }
}

/// The state of each record held.
fn states(host: &mut Hosted, now: u64) -> Result<Vec<String>, Box<dyn Error>> {
    let (response, _) = host.fetch(&Request::get("/records"), now);
    let held: Vec<Value> = serde_json::from_str(&response.body)?;
    Ok(held
        .iter()
        .filter_map(|held| held["state"].as_str().map(str::to_string))
        .collect())
}

/// **`STOL-exit`** / finding 130. An ending not kept asks for a wake a
/// second on, and is not said again before it; one the store fails again
/// at that wake is owed again, a second later; the next is kept, and the
/// record moves by it. Each time it was not kept is a line in the log.
#[test]
fn finding_130_an_ending_not_kept_is_said_again_until_it_is() -> TestResult {
    let (mut host, breaker) = host()?;
    let number = started(&mut host)?;

    breaker.after(0);
    let (kept, wake) = host.command_ended(number, &completed(), T0 + 10);
    assert!(kept.is_err());
    assert_eq!(wake, Some(T0 + 10 + RETRY_MS));

    // Woken early: nothing is said again, and the time it asked stands.
    assert_eq!(host.alarm(T0 + 500), Some(T0 + 10 + RETRY_MS));
    assert_eq!(states(&mut host, T0 + 500)?, ["completes"]);

    // Said again, and not kept again: owed a second on.
    breaker.after(0);
    let again = T0 + 10 + RETRY_MS;
    assert_eq!(host.alarm(again), Some(again + RETRY_MS));
    assert_eq!(states(&mut host, again)?, ["completes"]);

    // Kept: nothing is owed, and the stol is idle.
    assert_eq!(host.alarm(again + RETRY_MS), None);
    assert_eq!(states(&mut host, again + RETRY_MS)?, ["done"]);
    let not_kept = host
        .log()
        .iter()
        .filter(|line| line.contains("its ending was not kept, and is said again"))
        .count();
    assert_eq!(not_kept, 2);
    Ok(())
}

/// **`STOL-exit`** / finding 130. An ending the place says again itself,
/// and is kept, is owed no longer: the wake the host asked for says
/// nothing again, and nothing is logged for it.
#[test]
fn finding_130_an_ending_said_again_by_the_place_is_owed_no_longer() -> TestResult {
    let (mut host, breaker) = host()?;
    let number = started(&mut host)?;
    breaker.after(0);
    let (kept, _) = host.command_ended(number, &completed(), T0 + 10);
    assert!(kept.is_err());
    let (kept, _) = host.command_ended(number, &completed(), T0 + 20);
    assert_eq!(kept, Ok(()));
    let _ = host.log();

    assert_eq!(host.alarm(T0 + 10 + RETRY_MS), None);
    assert!(host.log().is_empty());
    assert_eq!(states(&mut host, T0 + 10 + RETRY_MS)?, ["done"]);
    Ok(())
}

/// **`STOL-timeout`** / finding 130. A wake whose own step the store could
/// not keep, with an ending owed for later, is woken again at the sooner
/// of the two.
#[test]
fn finding_130_a_wake_not_kept_with_an_ending_owed_wakes_at_the_sooner() -> TestResult {
    let (mut host, breaker) = host()?;
    let number = started(&mut host)?;
    breaker.after(0);
    let (_, wake) = host.command_ended(number, &completed(), T0 + 10);
    assert_eq!(wake, Some(T0 + 10 + RETRY_MS));

    // Woken early, and its step fails: the ending owed is sooner than a
    // second on.
    breaker.after(0);
    assert_eq!(host.alarm(T0 + 500), Some(T0 + 10 + RETRY_MS));
    Ok(())
}

/// **`STOL-restart`.** A host started over a store whose record's command
/// had not ended asks to be woken at once, starts no command, and at that
/// wake says the command ended, failed, and why: the record takes its
/// `failed` way out. When the store cannot keep it, it is said again a
/// second on, as any ending is.
#[test]
fn stol_restart_a_command_the_last_host_left_running_has_failed() -> TestResult {
    let (mut host, breaker) = host()?;
    let _ = started(&mut host)?;

    let mut host = host_over(host.store().clone())?;
    assert_eq!(host.sooner(T0 + 5_000), Some(0));
    breaker.after(0);
    assert_eq!(host.alarm(T0 + 5_000), Some(T0 + 5_000 + RETRY_MS));
    assert!(host.deliveries().is_empty());
    assert_eq!(states(&mut host, T0 + 5_000)?, ["completes"]);

    assert_eq!(host.alarm(T0 + 5_000 + RETRY_MS), None);
    assert_eq!(states(&mut host, T0 + 7_000)?, ["failed"]);
    assert!(host.commands().is_empty());
    let said = host.deliveries();
    assert_eq!(said.len(), 1);
    let ended: Value = serde_json::from_str(&said[0].body)?;
    assert_eq!(ended["subject"], "1");
    assert_eq!(
        ended["data"],
        json!({
            "from": "completes",
            "command": "completes",
            "duration_ms": 5_000 + RETRY_MS,
            "message": "the host stopped while it ran"
        })
    );
    Ok(())
}

/// **`STOL-restart`.** A record whose command had ended, or that never had
/// one, is left as it is: a host started over it asks for no wake.
#[test]
fn stol_restart_a_record_with_no_command_running_is_left_as_it_is() -> TestResult {
    let (mut host, _) = host()?;
    let number = started(&mut host)?;
    let (kept, _) = host.command_ended(number, &completed(), T0 + 10);
    assert_eq!(kept, Ok(()));

    let mut host = host_over(host.store().clone())?;
    assert_eq!(host.sooner(T0 + 20), None);
    assert_eq!(states(&mut host, T0 + 20)?, ["done"]);
    Ok(())
}

/// A weave whose `completes` goes round again, to `again`, only when its
/// host stopped while it ran or it ran past its limit, and keeps each other
/// failure apart by its word (decision 0060).
const ROUND_AGAIN: &str = r#"{
  "weavecode": 0.1,
  "start": "inbox",
  "state": {
    "inbox": {},
    "completes": { "run": "completes", "move": [
      { "completed": "done" },
      { "failed": "again", "when": { "eq": [{ "query": "ended" }, "restarted"] } },
      { "failed": "again", "when": { "eq": [{ "query": "ended" }, "timeout"] } },
      { "failed": "unstarted", "when": { "eq": [{ "query": "ended" }, "unstarted"] } },
      { "failed": "exited", "when": { "eq": [{ "query": "ended" }, "exited"] } },
      { "failed": "failed" }
    ] },
    "again": {},
    "unstarted": {},
    "exited": {},
    "done": {},
    "failed": {}
  }
}"#;

/// **`STOL-restart`** / **`STOL-ended`.** A command the last host left
/// running is ended `restarted`: a weave that goes round again on that
/// word does, and its event says why as before.
#[test]
fn stol_ended_a_command_a_restart_cut_off_says_restarted() -> TestResult {
    let breaker = Breaker::default();
    let mut host = host_of(ROUND_AGAIN, Flaky::new(breaker))?;
    let _ = started(&mut host)?;

    let mut host = host_of(ROUND_AGAIN, host.store().clone())?;
    assert_eq!(host.alarm(T0 + 5_000), None);
    assert_eq!(states(&mut host, T0 + 5_000)?, ["again"]);
    assert!(
        host.log()
            .iter()
            .any(|line| line.ends_with("the host stopped while it ran")),
    );
    Ok(())
}

/// **`STOL-ended`.** The host reads the word from how a place says the
/// command ended: past its limit is `timeout`, not started is
/// `unstarted`, and a status that is not 0 or a signal is `exited`.
#[test]
fn stol_ended_the_host_reads_the_word_from_the_ending() -> TestResult {
    let unwaited = |why: &str, timed_out| Ran {
        end: End::Unwaited(why.to_string()),
        timed_out,
        ..completed()
    };
    let cases = [
        (unwaited("it ran out of time", true), "again"),
        (unwaited("no such file", false), "unstarted"),
        (
            Ran {
                end: End::Status(1),
                ..completed()
            },
            "exited",
        ),
        (
            Ran {
                end: End::Otherwise("signal: 9".to_string()),
                ..completed()
            },
            "exited",
        ),
    ];
    for (ran, to) in cases {
        let mut host = host_of(ROUND_AGAIN, Flaky::new(Breaker::default()))?;
        let number = started(&mut host)?;
        let (kept, _) = host.command_ended(number, &ran, T0 + 10);
        assert_eq!(kept, Ok(()));
        assert_eq!(states(&mut host, T0 + 10)?, [to], "{ran:?}");
    }
    Ok(())
}
