//! **`STOL-retry`.** Retry read through the engine, as a host meets it: a
//! state that runs a command, or makes an ask, says `retry`, and when its
//! call ends `limited` or `timeout` the record stays where it is, waits the
//! written time, and the call is run once more (decision 0023, point 8). A
//! second such ending, and every other, goes the `failed` way out.
//!
//! Each weave here is written with the builder, made into a stol, and
//! stepped by hand: the store is in memory and the clock is the test's, so
//! nothing sleeps, polls or listens.

use std::error::Error;
use std::time::Duration;

use serde_json::{Value, json};
use stol_core::Exited;
use stol_engine::construct::{Stol, StolParts};
use stol_engine::define::Weave;
use stol_engine::step::Ending;
use stol_engine::{Arrival, Cause, Ended, Engine, MemoryStore, Question, Stepped};

type TestResult = Result<(), Box<dyn Error>>;

/// The engine these tests step: a weave of these tests, its records in
/// memory.
type TestEngine = Engine<Value, MemoryStore<Value>>;

/// The engine over `weave`, named `stol`, its records in memory and its
/// endpoint filled in.
fn engine_over(weave: Weave, stol: &str) -> Result<TestEngine, String> {
    let mut parts: StolParts<Value> = weave.parts(stol).map_err(|e| format!("{e:?}"))?;
    parts.manifest.endpoint = format!("http://{stol}.test");
    Ok(Engine::new(
        Stol::new(parts).map_err(|e| format!("{e:?}"))?,
        MemoryStore::new(),
    ))
}

/// **`STOL-retry`.** A weave whose `working` state *takes* one command and
/// tries it again, once, 100ms after it ends `limited` or `timeout`; a
/// second such ending, and every other, goes to `broken`.
#[rustfmt::skip]
fn taking() -> Weave {
    Weave::new()
        .start("working")
        .state("working")
            .take("./draft")
            .retry(Duration::from_millis(100))
            .completed("done")
            .failed("broken")
        .state("done")
        .state("broken")
        .into()
}

/// **`STOL-retry`.** A weave whose `working` state makes one ask and tries
/// it again, once, 100ms after the ask ends `limited` or `timeout`.
#[rustfmt::skip]
fn asking() -> Weave {
    Weave::new()
        .reaches(["writer"])
        .start("working")
        .state("working")
            .ask("writer", Question::prompt("idea"), "draft")
            .retry(Duration::from_millis(100))
            .completed("done")
            .failed("broken")
        .state("done")
        .state("broken")
        .into()
}

/// **`STOL-retry`.** A weave whose `working` state runs one command and
/// writes no retry: a timeout is a failure as any other, at once.
#[rustfmt::skip]
fn never_retrying() -> Weave {
    Weave::new()
        .start("working")
        .state("working")
            .run("true")
            .completed("done")
            .failed("broken")
        .state("done")
        .state("broken")
        .into()
}

/// A record placed at the start of the stol over `weave`, and the first
/// command or ask as the step said it.
fn placed(weave: Weave, stol: &str) -> Result<(TestEngine, Stepped), Box<dyn Error>> {
    let mut engine = engine_over(weave, stol)?;
    let stepped = engine.step(&[Arrival::handed(json!({ "idea": "a lamp" }))], &[], 1_000)?;
    Ok((engine, stepped))
}

/// What the host says of call `number`: it ran out of time.
fn timed_out(number: u64) -> Ended {
    Ended {
        number,
        exited: Exited::Failed,
        printed: Vec::new(),
        ending: Ending::default(),
        cause: Cause::Timeout,
    }
}

/// What the host says of call `number`: it failed for another reason, having
/// printed nothing.
fn failed(number: u64) -> Ended {
    Ended {
        number,
        exited: Exited::Failed,
        printed: Vec::new(),
        ending: Ending::default(),
        cause: Cause::Exited,
    }
}

/// What the host says of ask `number`: the model answered `limited`.
fn limited(number: u64) -> Ended {
    Ended {
        number,
        exited: Exited::Failed,
        printed: br#"{ "ended": "limited", "status": 429 }"#.to_vec(),
        ending: Ending::default(),
        cause: Cause::Exited,
    }
}

/// **`STOL-retry`.** A command that ends `timeout` on a state with a retry
/// stays where it is: nothing moves, no call runs while it waits, the ending
/// is still shown, and the record is due after the written time with its one
/// retry marked spent. When the wait elapses the command is started again,
/// numbered afresh, handed the record as it stands.
#[test]
fn stol_retry_a_timeout_stays_and_the_command_runs_again() -> TestResult {
    let (mut engine, placed) = placed(taking(), "taking")?;
    let number = placed.started.first().ok_or("no command started")?.number;

    let waited = engine.step(&[], &[timed_out(number)], 1_010)?;

    // The ending is shown; nothing moved or started while it waits, and the
    // record is due again after the written 100ms.
    assert_eq!(waited.shown.len(), 1);
    assert_eq!(waited.shown[0].number, number);
    assert!(waited.moved.is_empty());
    assert!(waited.started.is_empty());
    assert!(waited.gone.is_empty());
    assert_eq!(waited.wake, Some(1_110));
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.state, "working");
    assert_eq!(held.command, None);
    assert!(held.retried);

    // The wait elapses: the command runs once more, numbered afresh.
    let again = engine.step(&[], &[], 1_110)?;
    let began = again.started.first().ok_or("no command started again")?;
    assert_ne!(began.number, number);
    assert_eq!(began.state, "working");
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.state, "working");
    assert_eq!(held.command, Some(began.number));
    assert!(held.retried);
    Ok(())
}

/// **`STOL-retry`.** A second `timeout` is as any other failure: past its one
/// retry, the record takes the `failed` way out and no command runs again.
#[test]
fn stol_retry_a_second_timeout_takes_the_failed_way_out() -> TestResult {
    let (mut engine, placed) = placed(taking(), "taking")?;
    let first = placed.started.first().ok_or("no command started")?.number;
    engine.step(&[], &[timed_out(first)], 1_010)?;

    let again = engine.step(&[], &[], 1_110)?;
    let second = again
        .started
        .first()
        .ok_or("no command started again")?
        .number;
    let last = engine.step(&[], &[timed_out(second)], 1_120)?;

    assert!(last.started.is_empty());
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.state, "broken");
    Ok(())
}

/// **`STOL-retry`.** An ask that failed `limited` waits as a command does,
/// and the ask is made again, numbered afresh, after the written time.
#[test]
fn stol_retry_a_limited_ask_waits_and_is_made_again() -> TestResult {
    let (mut engine, placed) = placed(asking(), "asking")?;
    let number = placed.asked.first().ok_or("nothing asked")?.number;

    let waited = engine.step(&[], &[limited(number)], 1_010)?;

    assert!(waited.moved.is_empty());
    assert!(waited.asked.is_empty());
    assert_eq!(waited.wake, Some(1_110));
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.state, "working");
    assert_eq!(held.command, None);
    assert!(held.retried);

    let again = engine.step(&[], &[], 1_110)?;
    let asked = again.asked.first().ok_or("nothing asked again")?;
    assert_ne!(asked.number, number);
    assert!(again.started.is_empty());
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.state, "working");
    assert_eq!(held.command, Some(asked.number));
    Ok(())
}

/// **`STOL-retry`.** A failure the retry does not name — `exited`, say — goes
/// the `failed` way out at once, even with a retry written, and the record is
/// not marked retried.
#[test]
fn stol_retry_a_failure_other_than_timeout_goes_the_failed_way_out_at_once() -> TestResult {
    let (mut engine, placed) = placed(taking(), "taking")?;
    let number = placed.started.first().ok_or("no command started")?.number;

    let stepped = engine.step(&[], &[failed(number)], 1_010)?;

    assert!(stepped.started.is_empty());
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.state, "broken");
    assert!(!held.retried);
    Ok(())
}

/// **`STOL-retry`.** A state written with no retry is unchanged: a timeout is
/// a failure as any other, at once, and the record is not marked retried.
#[test]
fn stol_retry_a_state_with_no_retry_fails_a_timeout_at_once() -> TestResult {
    let (mut engine, placed) = placed(never_retrying(), "never")?;
    let number = placed.started.first().ok_or("no command started")?.number;

    let stepped = engine.step(&[], &[timed_out(number)], 1_010)?;

    assert!(stepped.started.is_empty());
    assert!(stepped.wake.is_none());
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.state, "broken");
    assert!(!held.retried);
    Ok(())
}

/// **`STOL-retry`.** A call that completes on a state with a retry lands as
/// always: the record takes the `completed` way out at once, its one retry
/// unspent.
#[test]
fn stol_retry_a_completion_lands_as_always() -> TestResult {
    let (mut engine, placed) = placed(taking(), "taking")?;
    let number = placed.started.first().ok_or("no command started")?.number;

    let completed = Ended {
        number,
        exited: Exited::Completed,
        printed: br#"{ "draft": "a lamp" }"#.to_vec(),
        ending: Ending::default(),
        cause: Cause::default(),
    };
    let stepped = engine.step(&[], &[completed], 1_010)?;

    assert!(stepped.started.is_empty());
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.state, "done");
    assert!(!held.retried);
    Ok(())
}
