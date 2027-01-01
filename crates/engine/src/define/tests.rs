//! **`STOL-retry`.** A state's call may be given a retry by the builder:
//! `.retry(duration)` after the call, before the ways out. These hold what
//! the builder writes and what a weave's parts carry. What a step does with
//! a retry has its own tests.

use serde_json::Value;

use super::*;
use crate::construct::StolParts;

/// **`STOL-retry`.** `.retry(duration)` writes one retry for the state,
/// naming it and how long a record waits, in milliseconds: an hour is
/// 3_600_000.
#[test]
fn stol_retry_the_builder_writes_a_retry_for_the_state() -> Result<(), String> {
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

    let parts: StolParts<Value> = weave
        .parts("checks")
        .map_err(|errors| format!("{errors:?}"))?;

    assert_eq!(
        parts.retries,
        [Retry {
            state: "checking".to_string(),
            after_ms: 3_600_000,
        }]
    );
    Ok(())
}

/// **`STOL-retry`.** A state written no retry carries none: the parts a
/// weave without one makes list no retry.
#[test]
fn stol_retry_a_state_without_a_retry_carries_none() -> Result<(), String> {
    let weave: Weave = Weave::new()
        .start("checking")
        .state("checking")
        .take("./check")
        .completed("landed")
        .failed("broken")
        .state("landed")
        .state("broken")
        .into();

    let parts: StolParts<Value> = weave
        .parts("checks")
        .map_err(|errors| format!("{errors:?}"))?;

    assert!(parts.retries.is_empty());
    Ok(())
}

/// **`STOL-retry`.** Each `retry` written is carried, in the order written:
/// two states, each given a retry, are both in the parts.
#[test]
fn stol_retry_the_parts_carry_every_retry_written() -> Result<(), String> {
    let weave: Weave = Weave::new()
        .start("checking")
        .state("checking")
        .take("./check")
        .retry(minutes(1))
        .completed("landed")
        .failed("broken")
        .state("landed")
        .state("broken")
        .take("./sweep")
        .retry(minutes(5))
        .completed("checking")
        .failed("checking")
        .into();

    let parts: StolParts<Value> = weave
        .parts("checks")
        .map_err(|errors| format!("{errors:?}"))?;

    assert_eq!(
        parts.retries,
        [
            Retry {
                state: "checking".to_string(),
                after_ms: 60_000,
            },
            Retry {
                state: "broken".to_string(),
                after_ms: 300_000,
            },
        ]
    );
    Ok(())
}
