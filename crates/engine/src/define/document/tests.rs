//! **`STOL-retry`.** A state's `retry` as the JSON document writes it: read
//! into a [`Weave`](crate::define::Weave)'s retries, and written back beside
//! the state's call. What a step does with a retry has its own tests.

use crate::construct::Retry;
use crate::define::{Weave, minutes};

/// **`STOL-retry`.** A state's `"retry": "1h"` is read, naming the state and
/// how long a record waits, in milliseconds: an hour is 3_600_000.
#[test]
fn stol_retry_the_document_reads_a_states_retry() -> Result<(), String> {
    let weave = Weave::from_json(
        r#"{
          "weavecode": 0.1,
          "start": "checking",
          "state": {
            "checking": {
              "take": "./check",
              "retry": "1h",
              "move": [{ "completed": "landed" }, { "failed": "broken" }]
            },
            "landed": {},
            "broken": {}
          }
        }"#,
    )
    .map_err(|error| error.to_string())?;

    assert_eq!(
        weave.retries,
        [Retry {
            state: "checking".to_string(),
            after_ms: 3_600_000,
        }]
    );
    Ok(())
}

/// **`STOL-retry`.** A retry written by the builder survives a weave's
/// round trip through its JSON document: `to_json` then `from_json`.
#[test]
fn stol_retry_a_retry_survives_a_round_trip() -> Result<(), String> {
    let weave: Weave = Weave::new()
        .start("checking")
        .state("checking")
        .take("./check")
        .retry(minutes(60))
        .completed("landed")
        .failed("broken")
        .state("landed")
        .state("broken")
        .into();

    let json = weave.to_json();
    let back = Weave::from_json(&json).map_err(|error| error.to_string())?;

    assert_eq!(back.retries, weave.retries);
    Ok(())
}

/// **`STOL-retry`.** A `retry` that is not a length of time is refused while
/// it is read, as every other is.
#[test]
fn stol_retry_a_retry_that_is_not_a_time_is_refused() -> Result<(), String> {
    let error = match Weave::from_json(
        r#"{
          "weavecode": 0.1,
          "start": "checking",
          "state": {
            "checking": {
              "take": "./check",
              "retry": "1hour",
              "move": [{ "completed": "landed" }, { "failed": "broken" }]
            },
            "landed": {},
            "broken": {}
          }
        }"#,
    ) {
        Ok(_) => return Err("a `retry` that is not a length of time is refused".to_string()),
        Err(error) => error,
    };

    if !error.to_string().contains("length of time") {
        return Err(format!("the fault says what a length of time is: {error}"));
    }
    Ok(())
}

/// **`STOL-retry`.** Each state's `retry` is read, in the order the states
/// are written: two states, each given one, are both carried.
#[test]
fn stol_retry_every_state_with_a_retry_is_read() -> Result<(), String> {
    let weave = Weave::from_json(
        r#"{
          "weavecode": 0.1,
          "start": "checking",
          "state": {
            "checking": {
              "take": "./check",
              "retry": "1h",
              "move": [{ "completed": "landed" }, { "failed": "broken" }]
            },
            "landed": {
              "take": "./sweep",
              "retry": "5m",
              "move": [{ "completed": "checking" }, { "failed": "broken" }]
            },
            "broken": {}
          }
        }"#,
    )
    .map_err(|error| error.to_string())?;

    assert_eq!(
        weave.retries,
        [
            Retry {
                state: "checking".to_string(),
                after_ms: 3_600_000,
            },
            Retry {
                state: "landed".to_string(),
                after_ms: 300_000,
            },
        ]
    );
    Ok(())
}
