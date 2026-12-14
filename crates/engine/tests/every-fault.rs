//! A weave with faults of two kinds says both (item 25.2, finding 81).
//!
//! **`STOL-construct`.** A stol MUST report every inconsistency. A weave's
//! own faults (no start, a dead way out, a start it does not have) and the
//! faults of its table and its commands are said at once, its own first:
//! not the first kind alone.

use stol_core::Exited;
use stol_engine::Rests;
use stol_engine::construct::{ConstructionError, Stol};
use stol_engine::define::Weave;

/// Every fault `weave` is refused with: by [`Weave::parts`], or
/// by [`Stol::new`] when the parts are made. Empty when it is a stol.
fn faults(weave: impl Into<Weave>) -> Vec<ConstructionError> {
    match weave.into().parts::<(), ()>("test-stol") {
        Err(errors) => errors,
        Ok(mut parts) => {
            parts.manifest.endpoint = "http://127.0.0.1:3000".to_string();
            Stol::new(parts).err().unwrap_or_default()
        }
    }
}

fn no_command(row: usize, state: &str, to: &str) -> ConstructionError {
    ConstructionError::NoCommand {
        row,
        state: state.to_string(),
        to: to.to_string(),
    }
}

/// **`STOL-construct`.** The finding's weave, with no start and a `failed`
/// way out of a state with no command, gives both faults, its own first.
#[test]
fn stol_construct_a_weave_with_faults_of_two_kinds_says_both() -> Result<(), serde_json::Error> {
    let weave = Weave::from_json(
        r#"{ "weavecode": 0.1, "state": { "a": { "move": [{ "failed": "b" }] } } }"#,
    )?;

    assert_eq!(
        faults(weave),
        [ConstructionError::NoStart, no_command(0, "a", "b")]
    );
    Ok(())
}

/// **`STOL-construct`.** A start the stol does not have, with a way out
/// beside a command and a dead `completed` way out: all three are said, the
/// weave's own first, then the commands' in the order `Stol::new` says
/// them.
#[test]
fn stol_construct_an_unknown_start_does_not_hide_the_commands_faults() {
    let weave = Weave::new()
        .start("nowhere")
        .state("a")
        .run("./check")
        .completed("b")
        .completed("c")
        .state("d")
        .run("./check")
        .when(stol_core::Expr::field("green"))
        .go("e");

    assert_eq!(
        faults(weave),
        [
            ConstructionError::UnknownStart {
                state: "nowhere".to_string()
            },
            ConstructionError::DeadAfterCommand {
                row: 1,
                state: "a".to_string(),
                exited: Exited::Completed,
                to: "c".to_string(),
            },
            ConstructionError::BesideCommand {
                row: 2,
                state: "d".to_string(),
                to: "e".to_string(),
            },
        ]
    );
}

/// **`STOL-construct`.** A way out said as a dead way out is not said
/// again as a dead row: the same state, the same state it goes to, no
/// condition on either is one fault, said once.
#[test]
fn stol_construct_a_dead_way_out_is_said_once() {
    let weave = Weave::new().start("a").state("a").go("b").go("b");

    assert_eq!(
        faults(weave),
        [ConstructionError::DeadWayOut {
            row: 1,
            state: "a".to_string(),
            to: "b".to_string(),
        }]
    );
}

/// **`STOL-construct`.** A weave whose faults are all of one kind is
/// refused as before: its own alone, or its table's alone.
#[test]
fn stol_construct_faults_of_one_kind_are_said_as_before() {
    let own = Weave::new().state("a").go("b");
    assert_eq!(faults(own), [ConstructionError::NoStart]);

    let table = Weave::new().start("a").state("a").failed("b");
    assert_eq!(faults(table), [no_command(0, "a", "b")]);

    let sound = Weave::new().start("a").state("a").go("b");
    assert_eq!(faults(sound), []);
}

/// **`STOL-rests`**, decision 0048, point 8. A state that says `rests` and
/// has a call is refused, whichever call it is, and the fault names the
/// state and its kind of rest: a record in a state with a call is not at
/// rest.
#[test]
fn stol_rests_beside_a_call_is_refused_and_the_fault_names_the_state()
-> Result<(), serde_json::Error> {
    for call in [
        r#""take": "mechanical""#,
        r#""run": "./check""#,
        r#""query": "model""#,
    ] {
        let weave = Weave::from_json(&format!(
            r#"{{ "weavecode": 0.1, "start": "checking", "state": {{
                "checking": {{ "rests": "finished", {call}, "move": [{{ "completed": "ready" }}] }},
                "ready": {{ "rests": "finished" }}
            }} }}"#
        ))?;

        let said = faults(weave);
        assert_eq!(
            said,
            [ConstructionError::RestsBesideCall {
                state: "checking".to_string(),
                rests: Rests::Finished,
            }],
            "{call}"
        );
        assert_eq!(
            said[0].to_string(),
            "state \"checking\" says `rests` (`finished`) and has a call: a record in a state with a call is not at rest; write `rests` on the state the call's way out goes to"
        );
    }
    Ok(())
}

/// **`STOL-rests`**, decision 0048, point 8. The fault is said with the
/// weave's others, not in place of them, and once for each state that
/// says `rests` beside a call.
#[test]
fn stol_rests_beside_a_call_is_said_with_the_weaves_other_faults() -> Result<(), serde_json::Error>
{
    let weave = Weave::from_json(
        r#"{ "weavecode": 0.1, "start": "nowhere", "state": {
            "a": { "rests": "failed", "run": "./check", "move": [{ "completed": "b" }] },
            "b": { "rests": "returned", "take": "mechanical", "move": [{ "failed": "c" }] }
        } }"#,
    )?;

    assert_eq!(
        faults(weave),
        [
            ConstructionError::RestsBesideCall {
                state: "a".to_string(),
                rests: Rests::Failed,
            },
            ConstructionError::RestsBesideCall {
                state: "b".to_string(),
                rests: Rests::Returned,
            },
            ConstructionError::UnknownStart {
                state: "nowhere".to_string()
            },
        ]
    );
    Ok(())
}

/// **`STOL-rests`**, decision 0048, point 8. A state with `rests` and ways
/// out, and no call, is read: the decision's `sent-back`, where a returned
/// record goes on when a patch opens a way out.
#[test]
fn stol_rests_with_ways_out_and_no_call_is_read() -> Result<(), serde_json::Error> {
    let weave = Weave::from_json(
        r#"{ "weavecode": 0.1, "start": "checking", "state": {
            "checking": { "take": "mechanical", "move": [
                { "completed": "sent-back", "when": { "eq": ["result", "refused"] } },
                { "completed": "ready" },
                { "failed": "broken" }
            ] },
            "sent-back": { "rests": "returned",
                "move": [{ "go": "checking", "when": { "eq": ["said-more", true] } }] },
            "ready": { "rests": "finished" },
            "broken": { "rests": "failed" }
        } }"#,
    )?;

    assert_eq!(weave.rests_of("sent-back"), Some(Rests::Returned));
    assert_eq!(faults(weave), []);
    Ok(())
}
