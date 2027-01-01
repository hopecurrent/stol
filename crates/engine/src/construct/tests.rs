//! **`STOL-retry`.** A state may retry its call once after a written wait
//! (decision 0023, point 8). These hold the plumbing of the parts: each
//! retry is carried, a stol built from them lists it and finds it by state,
//! and a retry on a state with no call is refused. What a step does with a
//! retry has its own tests.

use serde_json::Value;

use super::*;
use crate::define::Weave;

/// A weave whose `queued` goes to `checking`, a state these tests give a
/// call and a retry by hand; `landing` is somewhere to go.
#[rustfmt::skip]
fn weave() -> Weave {
    Weave::new()
        .start("queued")
        .state("queued")
            .go("checking")
        .state("checking")
        .state("landing")
        .into()
}

/// The parts [`weave`] makes, with an endpoint so they build.
fn parts() -> Result<StolParts<Value>, String> {
    let mut parts = weave()
        .parts("checks")
        .map_err(|errors| format!("{errors:?}"))?;
    parts.manifest.endpoint = "http://checks.test".to_string();
    Ok(parts)
}

/// The command `checking` is given in these tests.
fn command() -> Command {
    Command {
        state: "checking".to_string(),
        verb: Verb::Run,
        line: Line::from("./check"),
    }
}

/// The retry `checking` is given in these tests: run again an hour later.
fn retry() -> Retry {
    Retry {
        state: "checking".to_string(),
        after_ms: 3_600_000,
    }
}

/// **`STOL-retry`.** A retry names a state and writes how long to wait; it is
/// constructable and compares as its fields.
#[test]
fn stol_retry_a_retry_names_a_state_and_a_wait() {
    let one = retry();

    assert_eq!(one.state, "checking");
    assert_eq!(one.after_ms, 3_600_000);
    assert_eq!(one.clone(), retry());
}

/// **`STOL-retry`** / **`STOL-construct`.** Parts carry each retry, and a
/// stol built from them lists them and finds one by state: `checking` has the
/// retry it was given, and `queued` has none.
#[test]
fn stol_retry_a_stol_lists_its_retries_and_finds_one_by_state() -> Result<(), String> {
    let mut parts = parts()?;
    parts.commands.push(command());
    parts.retries.push(retry());

    let stol = Stol::new(parts).map_err(|errors| format!("{errors:?}"))?;

    assert_eq!(stol.retries(), [retry()]);
    assert_eq!(stol.retry("checking"), Some(&retry()));
    assert_eq!(stol.retry("queued"), None);
    Ok(())
}

/// **`STOL-retry`** / **`STOL-construct`.** A retry on a state with a command
/// builds: retry belongs on a state with a call.
#[test]
fn stol_retry_a_retry_on_a_state_with_a_command_builds() -> Result<(), String> {
    let mut parts = parts()?;
    parts.commands.push(command());
    parts.retries.push(retry());

    assert!(Stol::new(parts).is_ok());
    Ok(())
}

/// **`STOL-retry`** / **`STOL-construct`.** A retry on a state with no call,
/// neither a command nor an ask, is refused, and the refusal names the state.
#[test]
fn stol_retry_a_retry_on_a_state_with_no_call_is_refused() -> Result<(), String> {
    let mut parts = parts()?;
    parts.retries.push(retry());

    let Err(errors) = Stol::new(parts) else {
        return Err("a retry with no call was not refused".to_string());
    };

    assert_eq!(
        errors,
        [ConstructionError::RetryWithoutCall {
            state: "checking".to_string(),
        }]
    );
    assert_eq!(
        errors[0].to_string(),
        "state \"checking\" has a retry and no command or ask; retry belongs on a state with a call"
    );
    Ok(())
}
