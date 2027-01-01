//! **`STOL-retry`.** The record's `retried` field, kept beside it in
//! [`Held`]: whether the present stay has already retried its command once
//! (decision 0023, point 8). It is written to JSON only when set, and a
//! record that moves begins its new stay unretried. What a step does with a
//! retry has its own tests.

use serde_json::{Value, json};

use super::*;
use crate::construct::StolParts;
use crate::define::Weave;

/// A stol whose `a` goes to `b`: one state to a next, for a move.
#[rustfmt::skip]
fn weave() -> Weave {
    Weave::new()
        .start("a")
        .state("a")
            .go("b")
        .state("b")
        .into()
}

/// The parts of [`weave`].
fn parts() -> Result<StolParts<Value>, String> {
    weave().parts("w").map_err(|errors| format!("{errors:?}"))
}

/// **`STOL-retry`.** A stay that has retried carries `retried` in its JSON:
/// the field is written when it is set.
#[test]
fn stol_retry_a_retried_stay_is_written() -> Result<(), Box<dyn std::error::Error>> {
    let mut held = Held::new("p1", "a", json!({}), 100);
    held.retried = true;

    let value = serde_json::to_value(&held)?;

    assert_eq!(value["retried"], json!(true));
    Ok(())
}

/// **`STOL-retry`.** A stay that has not retried leaves `retried` out of its
/// JSON: `false` is the default, and is not written.
#[test]
fn stol_retry_a_stay_that_has_not_retried_is_left_out() -> Result<(), Box<dyn std::error::Error>> {
    let held = Held::new("p1", "a", json!({}), 100);

    assert!(!held.retried);
    let value = serde_json::to_value(&held)?;

    assert!(value.get("retried").is_none());
    Ok(())
}

/// **`STOL-retry`.** A record read back carries whether it had retried:
/// `retried` given is read, and one left out is unretried.
#[test]
fn stol_retry_a_stay_read_back_keeps_whether_it_retried() -> Result<(), Box<dyn std::error::Error>>
{
    let written = json!({
        "id": "p1",
        "state": "a",
        "since": 100,
        "log": [],
        "record": {},
        "retried": true,
    });
    let read: Held<Value> = serde_json::from_value(written)?;
    assert!(read.retried);

    let left_out = json!({
        "id": "p1",
        "state": "a",
        "since": 100,
        "log": [],
        "record": {},
    });
    let read: Held<Value> = serde_json::from_value(left_out)?;
    assert!(!read.retried);
    Ok(())
}

/// **`STOL-retry`.** A record that moves begins its new stay unretried: the
/// stay it left is done with, so `retried` is dropped.
#[test]
fn stol_retry_a_record_that_moves_is_unretried() -> Result<(), Box<dyn std::error::Error>> {
    let parts = parts()?;
    let mut held = Held::new("p1", "a", json!({}), 0);
    held.retried = true;

    let step = step_record(&parts.defined(), held, 0)?;

    assert_eq!(step.held.state, "b");
    assert!(!step.held.retried);
    Ok(())
}
