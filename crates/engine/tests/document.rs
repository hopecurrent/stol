//! A weave is data (decision 0003, plan item 14.7).
//!
//! **`STOL-construct`.** A weave written as a JSON document is the
//! weave the builder writes: it round-trips, it yields the same table,
//! and what is wrong with it is the `ConstructionError` a Rust one gets.

use std::error::Error;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use stol_core::{Exited, Expr, Op, Times, WayOut, way_out};
use stol_engine::construct::{ConstructionError, Stol, StolParts};
use stol_engine::define::{Weave, days, minutes, read_duration, write_duration};
use stol_engine::{
    Arrival, Ask, Command, Ended, Engine, Line, MemoryStore, Question, Rests, Stepped, Verb,
};

type TestResult = Result<(), Box<dyn Error>>;

/// A record with one field a condition reads. The state it is in is
/// handed in beside it (decision 0025, point 8).
#[derive(Debug, Clone, Serialize)]
struct Ticket {
    green: bool,
}

/// A weave that uses every word the builder has.
#[rustfmt::skip]
fn code() -> Weave {
    Weave::new()
        .start("queued")
        .state("queued")
            .go("leased")
        .state("leased")
            .after(minutes(1)).go("lost")
            .otherwise("running")
        .state("running")
            .after(Duration::from_millis(1_500)).go("lost")
        .state("returned")
            .when(Expr::field("green")).go("candidate")
            .after(Duration::from_millis(5)).go("lost")
        .state("candidate")
        .into()
}

/// The parts of `weave` for a [`Ticket`], or its faults.
fn parts(weave: Weave) -> Result<StolParts<Ticket>, Vec<ConstructionError>> {
    weave.parts("code")
}

/// What a table says of each row, guards aside.
fn rows(parts: &StolParts<Ticket>) -> Vec<(&str, &str, &str)> {
    parts
        .table
        .iter()
        .map(|row| (row.from.as_str(), row.event.as_str(), row.to.as_str()))
        .collect()
}

/// **`STOL-construct`.** A weave written to JSON and read back is the
/// same weave, and the two build equal tables: the same rows, and the
/// same way out for a record whatever its state, its fields and the time.
#[test]
fn stol_construct_weave_round_trips_through_json() -> TestResult {
    let built = code();

    let read = Weave::from_json(&built.to_json())?;

    assert_eq!(read, built);
    assert_eq!(read.to_json(), built.to_json());
    let (built, read) = (
        parts(built).map_err(|errors| format!("{errors:?}"))?,
        parts(read).map_err(|errors| format!("{errors:?}"))?,
    );
    assert_eq!(rows(&read), rows(&built));
    assert_eq!(read.start, "queued");
    assert_eq!((&read.start, &read.states), (&built.start, &built.states));
    assert_eq!(read.timeouts, built.timeouts);
    for state in ["queued", "leased", "running", "returned", "candidate"] {
        for green in [true, false] {
            for waited in [0, 4, 5, 1_499, 1_500, 60_000] {
                let ticket = Ticket { green };
                let at = Times::at(10_000 + waited).entered(10_000);
                let taken: WayOut = way_out(&read.table, state, &ticket, &(), at);
                assert_eq!(
                    taken,
                    way_out(&built.table, state, &ticket, &(), at),
                    "{state} {green} {waited}"
                );
            }
        }
    }
    Ok(())
}

/// **`STOL-construct`.** The document is written by state, in the builder's
/// words: each state under `state` is one object, its ways out in order
/// under `move`, and an unconditioned way out after another holds its state
/// under `otherwise` (decisions 0020 and 0021). This is the whole of it.
#[test]
fn stol_construct_weave_is_written_by_state() -> TestResult {
    let written: Value = serde_json::from_str(&code().to_json())?;

    assert_eq!(
        written,
        json!({
            "weavecode": 0.1,
            "start": "queued",
            "state": {
                "queued": { "move": [{ "go": "leased" }] },
                "leased": {
                    "move": [
                        { "after": "1m", "go": "lost" },
                        { "otherwise": "running" }
                    ]
                },
                "running": {
                    "move": [{ "after": "1500ms", "go": "lost" }]
                },
                "returned": {
                    "move": [
                        { "when": { "field": "green" }, "go": "candidate" },
                        { "after": "5ms", "go": "lost" }
                    ]
                },
                "candidate": {}
            }
        })
    );
    Ok(())
}

/// **`STOL-construct`.** The states of a document stay in the order written.
#[test]
fn stol_construct_weave_document_keeps_the_order_of_the_states() {
    let text = code().to_json();
    let at = |state: &str| text.find(&format!("\"{state}\": {{"));
    assert!(at("queued") < at("leased") && at("leased") < at("running"));
    assert!(at("running") < at("returned") && at("returned") < at("candidate"));
}

/// **`STOL-construct`.** A weave read from JSON with a way out that can
/// never be taken gets the error a Rust one gets, and so does one whose
/// start is not a state it has, and one that names no start: every fault,
/// in the same order (**`STOL-start`**).
///
/// **`STOL-entry`.** A document names its start and no upstream: the keys
/// that named one, `enters_at`, `enters` and `entries`, are keys the
/// document does not know.
#[test]
fn stol_construct_weave_read_from_json_gets_the_same_errors() -> TestResult {
    #[rustfmt::skip]
    let built = Weave::new()
        .state("queued")
            .go("leased")
            .when(Expr::field("green")).go("lost")
        .start("nowhere");
    let read = Weave::from_json(
        r#"{
            "weavecode": 0.1,
            "start": "nowhere",
            "state": {
                "queued": {
                    "move": [
                        { "go": "leased" },
                        { "when": { "field": "green" }, "go": "lost" }
                    ]
                }
            }
        }"#,
    )?;

    assert_eq!(read, built.clone());
    let errors = parts(read).err().unwrap_or_default();
    assert_eq!(
        errors,
        [
            ConstructionError::DeadWayOut {
                row: 1,
                state: "queued".to_string(),
                to: "lost".to_string(),
            },
            ConstructionError::UnknownStart {
                state: "nowhere".to_string(),
            },
        ]
    );
    assert_eq!(parts(built).err().unwrap_or_default(), errors);
    assert_eq!(
        errors[1].to_string(),
        "the start \"nowhere\" is not a state the stol has"
    );

    let nowhere_to_enter =
        r#"{ "weavecode": 0.1, "state": { "queued": { "move": [{ "go": "leased" }] } } }"#;
    let bare = Weave::from_json(nowhere_to_enter)?;
    assert_eq!(bare, Weave::new().state("queued").go("leased").into());
    let errors = parts(bare).err().unwrap_or_default();
    assert_eq!(errors, [ConstructionError::NoStart]);
    assert_eq!(errors[0].to_string(), "the weave names no start");

    for gone in [
        r#"{ "entries": ["queued", "returned"] }"#,
        r#"{ "enters_at": "queued" }"#,
        r#"{ "enters": [{ "from": "runner", "at": "queued" }] }"#,
    ] {
        let error = Weave::from_json(gone).err().map(|error| error.to_string());
        assert!(
            error
                .as_deref()
                .is_some_and(|error| error.contains("unknown field `ent")),
            "{error:?}"
        );
    }
    Ok(())
}

/// **`STOL-entry`** / **`STOL-manifest`.** A weave says nothing of
/// what it consumes: a record of any type is placed where it is sent. A
/// document that writes `consumes` is not read, and the error lists the
/// keys a weave has.
#[test]
fn stol_entry_a_weave_that_says_what_it_consumes_is_not_read() {
    let consuming = r#"{ "weavecode": 0.1, "start": "queued", "state": { "queued": {} }, "consumes": ["work-item"] }"#;
    let error = Weave::from_json(consuming)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        error.starts_with(
            "unknown field `consumes`, expected one of `weavecode`, `why`, `reaches`, `start`, `says`, `event`, `state`, `$schema`"
        ),
        "{error}"
    );
}

/// **`STOL-no-produce`** / **`STOL-words`.** A weave says nothing of
/// producing: a document that writes `produces`, with what a produced
/// record carries, is not read, and the error lists the keys a weave
/// has, none of which is `produces`.
#[test]
fn stol_no_produce_a_weave_that_says_what_it_produces_is_not_read() {
    let producing = r#"{
        "weavecode": 0.1,
        "start": "queued",
        "state": { "queued": {} },
        "produces": [{ "record": "lease", "on_entering": "queued", "carries": { "fields": ["id"] } }]
    }"#;
    let error = Weave::from_json(producing)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        error.starts_with(
            "unknown field `produces`, expected one of `weavecode`, `why`, `reaches`, `start`, `says`, `event`, `state`, `$schema`"
        ),
        "{error}"
    );
}

/// A weave says which weavecode it is written in, `"weavecode": 0.1` at the
/// top (decision 0025, point 12), and one without it is refused, with
/// words that say what to write: an empty weave too. A weave is
/// written back with `"weavecode": 0.1` first.
#[test]
fn a_weave_without_weavecode_is_refused() -> TestResult {
    for bare in [
        r#"{ "start": "queued", "state": { "queued": { "move": [{ "go": "done" }] } } }"#,
        "{}",
    ] {
        let error = Weave::from_json(bare)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(
            error.starts_with(
                "a weave says the weavecode version it is written in, at the top: write \"weavecode\": 0.1"
            ),
            "{bare}: {error:?}"
        );
    }
    let said = r#"{
        "weavecode": 0.1,
        "start": "queued",
        "state": { "queued": { "move": [{ "go": "done" }] } }
    }"#;
    let read = Weave::from_json(said)?;
    assert!(
        read.to_json()
            .starts_with("{\n  \"weavecode\": 0.1,\n  \"start\": \"queued\""),
        "{}",
        read.to_json()
    );
    Ok(())
}

/// A weave that says any weavecode version but `0.1` (decision 0039,
/// point 17) is a read error that names the version written and the one
/// this stol reads, in words that say to write `"weavecode": 0.1`: `1`
/// (decision 0025, point 12, wrote it so), `0`, `1.0`, the string `"0.1"`,
/// `null` and any other value are all refused.
#[test]
fn a_weave_that_says_another_weavecode_is_not_read() {
    for (version, shown) in [
        ("1", "1"),
        ("0", "0"),
        ("1.0", "1.0"),
        ("0.2", "0.2"),
        ("\"0.1\"", "\"0.1\""),
        ("2", "2"),
        ("\"1\"", "\"1\""),
        ("null", "null"),
        ("1.5", "1.5"),
        ("[1]", "[1]"),
    ] {
        let weave = format!(
            r#"{{ "weavecode": {version}, "start": "queued", "state": {{ "queued": {{}} }} }}"#
        );
        let error = Weave::from_json(&weave)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(
            error.starts_with(&format!(
                "`weavecode` {shown} is not read: this stol reads weavecode version 0.1, written as \"weavecode\": 0.1"
            )),
            "{version}: {error}"
        );
    }
}

/// **`STOL-start`** / **`STOL-construct`.** A weave names its start
/// at the top, `"start": "<state>"`, and no other state a record may come
/// in at (decision 0020, points 2 and 8): it builds, and the stol knows its
/// start and its states. A second start cannot be written: the key said
/// twice is a read error.
#[test]
fn stol_start_a_weave_with_a_start_and_no_side_channel_builds() -> TestResult {
    let read = Weave::from_json(
        r#"{
            "weavecode": 0.1,
            "start": "received",
            "state": {
                "received": { "move": [{ "when": { "field": "green" }, "go": "ruled" }] },
                "ruling": { "move": [{ "go": "ruled" }] }
            }
        }"#,
    )?;
    assert_eq!(
        read,
        Weave::new()
            .start("received")
            .state("received")
            .when(Expr::field("green"))
            .go("ruled")
            .state("ruling")
            .go("ruled")
            .into()
    );
    let mut parts = parts(read).map_err(|errors| format!("{errors:?}"))?;
    parts.manifest.endpoint = "http://court.test".to_string();

    let stol = Stol::new(parts).map_err(|errors| format!("{errors:?}"))?;

    assert_eq!(stol.start(), "received");
    assert_eq!(stol.states(), ["received", "ruling", "ruled"]);

    let twice = r#"{ "weavecode": 0.1, "start": "received", "start": "ruling", "state": { "received": {} } }"#;
    let error = Weave::from_json(twice).err().map(|error| error.to_string());
    assert!(
        error
            .as_deref()
            .is_some_and(|error| error.starts_with("duplicate field `start`")),
        "{error:?}"
    );
    Ok(())
}

/// **`STOL-construct`.** What `Stol::new` checks, it checks of a weave
/// read from JSON as of any other: a stol with no address of its own is
/// refused, and the same one with an address is built.
#[test]
fn stol_construct_weave_read_from_json_is_validated_by_stol_new() -> TestResult {
    let read = Weave::from_json(
        r#"{
            "weavecode": 0.1,
            "start": "sorting",
            "state": {
                "sorting": {
                    "move": [{ "go": "shelved" }]
                }
            }
        }"#,
    )?;
    let located = |mut parts: StolParts<Ticket>| {
        parts.manifest.endpoint = "http://post.test".to_string();
        parts
    };

    let nowhere = parts(read.clone()).map_err(|errors| format!("{errors:?}"))?;
    assert_eq!(
        Stol::new(nowhere).err().unwrap_or_default(),
        [ConstructionError::InvalidEndpoint {
            endpoint: String::new(),
        }]
    );

    let located = located(parts(read).map_err(|errors| format!("{errors:?}"))?);
    assert!(Stol::new(located).is_ok());
    Ok(())
}

/// **`STOL-construct`.** A document that is not one is refused when it is
/// read, with words that say what is wrong: a key it does not know, a way
/// out with two conditions, `otherwise` written false, `go` beside
/// `otherwise`, a way out that goes nowhere, a length of time that is not
/// one, a condition that is not an expression, a state that is not one.
#[test]
fn stol_construct_weave_document_errors_say_what_is_wrong() {
    let way =
        |way: &str| format!(r#"{{ "weavecode": 0.1, "state": {{ "a": {{ "move": [{way}] }} }} }}"#);
    let cases = [
        (r#"{ "tabel": [] }"#.to_string(), "tabel"),
        (way(r#"{ "go": "b", "name": "n" }"#), "name"),
        (
            way(r#"{ "after": "1m", "when": { "field": "f" }, "go": "b" }"#),
            "state \"a\": the way out to \"b\" has more than one condition",
        ),
        (
            way(r#"{ "otherwise": "b", "after": "1m" }"#),
            "more than one condition",
        ),
        (
            way(r#"{ "otherwise": false, "go": "b" }"#),
            "`otherwise` is false; it holds the state it goes to: write { \"otherwise\": \"b\" }",
        ),
        (
            way(r#"{ "otherwise": "b", "go": "c" }"#),
            "`go` \"c\" beside `otherwise` \"b\"",
        ),
        (
            way(r#"{ "otherwise": 3 }"#),
            "the state the way out goes to",
        ),
        (way(r#"{ "after": "soon", "go": "b" }"#), "a length of time"),
        (way(r#"{ "after": 60, "go": "b" }"#), "expected a string"),
        (way(r#"{ "when": "green", "go": "b" }"#), "an expression is"),
        (
            way(r#"{ "when": { "field": "f" } }"#),
            "state \"a\": a way out has no `go`",
        ),
        (way(r#"{ "go": "b", "effects": ["tell"] }"#), "effects"),
        (r#"{ "state": [] }"#.to_string(), "each state"),
        (
            r#"{ "weavecode": 0.1, "state": { "a": { "moves": [] } } }"#.to_string(),
            "unknown field `moves`, expected one of `why`, `rests`, `run`, `take`, `query`, `ask`, `retry`, `move`",
        ),
        (
            r#"{ "weavecode": 0.1, "state": { "a": "b" } }"#.to_string(),
            "a state: one object, its call under `run`, `take`, `query` or `ask`, its ways out a list under `move`",
        ),
        ("{ not json".to_string(), "key must be a string"),
    ];

    for (document, says) in cases {
        let error = Weave::from_json(&document)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(error.contains(says), "{document}: {error:?}");
    }
}

/// **`STOL-construct`.** A way out with no condition is the same written
/// with `otherwise` or without, wherever it stands; and a state opened twice
/// is written once, with the ways out of both.
#[test]
fn stol_construct_weave_document_has_one_spelling() -> TestResult {
    let plain = Weave::from_json(
        r#"{ "weavecode": 0.1, "state": { "a": { "move": [{ "after": "1s", "go": "b" }, { "go": "c" }] } } }"#,
    )?;
    let otherwise = Weave::from_json(
        r#"{ "weavecode": 0.1, "state": { "a": { "move": [{ "after": "1s", "go": "b" }, { "otherwise": "c" }] } } }"#,
    )?;
    assert_eq!(plain, otherwise);
    let first = Weave::from_json(
        r#"{ "weavecode": 0.1, "state": { "a": { "move": [{ "otherwise": "c" }] } } }"#,
    )?;
    assert_eq!(first, Weave::new().state("a").go("c").into());

    #[rustfmt::skip]
    let twice: Weave = Weave::new()
        .state("a")
            .when(Expr::field("green")).go("b")
        .state("b")
            .go("a")
        .state("a")
            .go("c")
        .into();
    let written: Value = serde_json::from_str(&twice.to_json())?;
    assert_eq!(
        written["state"],
        json!({
            "a": {
                "move": [
                    { "when": { "field": "green" }, "go": "b" },
                    { "otherwise": "c" }
                ]
            },
            "b": { "move": [{ "go": "a" }] }
        })
    );
    Ok(())
}

/// **`STOL-construct`.** A length of time is a whole number and a unit, and
/// is written in the longest unit that gives a whole number.
#[test]
fn stol_construct_lengths_of_time_are_read_and_written() {
    for (text, duration) in [
        ("500ms", Duration::from_millis(500)),
        ("90s", Duration::from_secs(90)),
        ("10m", minutes(10)),
        ("36h", Duration::from_secs(36 * 3_600)),
        ("7d", days(7)),
        ("0s", Duration::ZERO),
    ] {
        assert_eq!(read_duration(text), Ok(duration), "{text}");
        assert_eq!(write_duration(duration), text);
    }
    assert_eq!(read_duration("60s"), Ok(minutes(1)));
    assert_eq!(write_duration(Duration::from_secs(60)), "1m");
    assert_eq!(write_duration(Duration::from_micros(1_500)), "1ms");

    for wrong in ["", "10", "m", "1.5h", "10 m", "ten minutes", "-1s", "1w"] {
        let error = read_duration(wrong).err().unwrap_or_default();
        assert!(error.contains("a length of time"), "{wrong:?}: {error}");
    }
}

/// **`STOL-construct`.** The form written before decisions 0020 and 0021 is
/// refused when it is read, and the error says what is written in its
/// place: a state written as a list is one object, its ways out under
/// `move`; `"otherwise": true` beside `go` is `otherwise` holding the state;
/// `go` beside `otherwise` is not written; and `run` on a way out is not
/// written, for a way out runs nothing and a state has a command (decision
/// 0018).
#[test]
fn stol_construct_weave_old_form_is_refused_in_words() {
    let cases = [
        (
            r#"{ "weavecode": 0.1, "state": { "a": [{ "go": "b" }] } }"#,
            "state \"a\": a state is one object, not a list: write its ways out under `move`",
        ),
        (
            r#"{ "weavecode": 0.1, "state": { "a": { "move": [{ "after": "1s", "go": "b" }, { "otherwise": true, "go": "c" }] } } }"#,
            "state \"a\": `otherwise` is true; it holds the state it goes to: write { \"otherwise\": \"c\" } in place of `otherwise` and `go`",
        ),
        (
            r#"{ "weavecode": 0.1, "state": { "a": { "move": [{ "otherwise": "c", "go": "c" }] } } }"#,
            "state \"a\": `go` \"c\" beside `otherwise` \"c\"; `otherwise` holds the state it goes to: write { \"otherwise\": \"c\" }",
        ),
        (
            r#"{ "weavecode": 0.1, "state": { "a": { "move": [{ "go": "b", "run": [{ "effect": "tell", "results": [] }] }] } } }"#,
            "state \"a\": `run` on a way out is not read: a way out runs nothing, and a state has a command, as in { \"run\": \"./check\", \"move\": [...] }",
        ),
    ];

    for (document, says) in cases {
        let error = Weave::from_json(document)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(error.contains(says), "{document}: {error:?}");
    }
}

/// A weave whose start, `checking`, has the command `line` under the
/// verb `verb`, and after it a guarded completed way out and an unguarded one
/// to `landing`, a failed one to `queued` and a timeout to `queued`.
fn commanded(verb: &str, line: &Value) -> String {
    json!({
        "weavecode": 0.1,
        "start": "checking",
        "state": {
            "checking": {
                verb: line,
                "move": [
                    { "completed": "landing", "when": { "eq": ["green", true] } },
                    { "completed": "landing" },
                    { "failed": "queued" },
                    { "after": "30m", "go": "queued" }
                ]
            },
            "landing": {},
            "queued": {}
        }
    })
    .to_string()
}

/// What a table says of each row: where it leaves and goes, the ending it
/// is after, and whether it has a guard.
fn exits(parts: &StolParts<Ticket>) -> Vec<(&str, &str, Option<Exited>, bool)> {
    parts
        .table
        .iter()
        .map(|row| {
            let to = row.to.as_str();
            (row.from.as_str(), to, row.exited, row.guard.is_some())
        })
        .collect()
}

/// **`STOL-verb`.** Each of `run`, `take` and `query` is a key of the
/// state: a weave read from JSON, written and read again, is the same
/// weave; the command is written first, before its ways out; and the
/// parts have the command the JSON says.
#[test]
fn stol_verb_each_command_round_trips_through_json() -> TestResult {
    for (word, verb) in [
        ("run", Verb::Run),
        ("take", Verb::Take),
        ("query", Verb::Query),
    ] {
        let read = Weave::from_json(&commanded(word, &json!("./check")))?;
        let written = read.to_json();
        assert_eq!(Weave::from_json(&written)?, read, "{written}");

        let key = format!("\"{word}\": \"./check\"");
        let at = written.find(&key).unwrap_or(usize::MAX);
        assert!(at < written.find("\"move\"").unwrap_or(0), "{written}");

        let parts = parts(read).map_err(|errors| format!("{errors:?}"))?;
        let command = Command {
            state: "checking".to_string(),
            verb,
            line: "./check".into(),
        };
        assert_eq!(parts.commands, [command]);
        assert_eq!(
            exits(&parts),
            [
                ("checking", "landing", Some(Exited::Completed), true),
                ("checking", "landing", Some(Exited::Completed), false),
                ("checking", "queued", Some(Exited::Failed), false),
                ("checking", "queued", None, true),
            ]
        );
    }
    Ok(())
}

/// **`STOL-exit`.** `completed` and `failed` hold the state the way out goes
/// to, and are written back so; `when` beside `completed` is the row's guard,
/// and opens it only when it holds (R1).
#[test]
fn stol_exit_completed_and_failed_are_read_and_written_as_written() -> TestResult {
    let read = Weave::from_json(&commanded("run", &json!("./check")))?;
    let written: Value = serde_json::from_str(&read.to_json())?;
    assert_eq!(
        written["state"]["checking"],
        json!({
            "run": "./check",
            "move": [
                { "completed": "landing", "when": { "eq": ["green", true] } },
                { "completed": "landing" },
                { "failed": "queued" },
                { "after": "30m", "go": "queued" }
            ]
        })
    );

    let parts = parts(read).map_err(|errors| format!("{errors:?}"))?;
    let guard = parts.table.first().and_then(|row| row.guard.as_ref());
    let opens = |green: bool| {
        let ticket = Ticket { green };
        guard.map(|guard| guard(&ticket, None, &(), Times::at(0)).is_none())
    };
    assert_eq!(opens(true), Some(true));
    assert_eq!(opens(false), Some(false));
    Ok(())
}

/// **`STOL-exit`** / **`STOL-construct`.** Which way out after a command is
/// never reached is not a fault of the weave: its parts are built, and
/// `Stol::new` says it.
#[test]
fn stol_exit_dead_way_out_after_a_command_is_for_stol_new() -> TestResult {
    let read = Weave::from_json(
        r#"{ "weavecode": 0.1, "start": "a", "state": { "a": { "run": "./check", "move": [{ "completed": "b" }, { "completed": "c" }] } } }"#,
    )?;
    let mut parts = parts(read).map_err(|errors| format!("{errors:?}"))?;
    parts.manifest.endpoint = "http://code.test".to_string();
    let faults = Stol::new(parts).err().unwrap_or_default();
    assert_eq!(
        faults,
        [ConstructionError::DeadAfterCommand {
            row: 1,
            state: "a".to_string(),
            exited: Exited::Completed,
            to: "c".to_string(),
        }]
    );
    Ok(())
}

/// **`STOL-verb`.** A command written as a list, the program and each
/// argument, is read as a list and written as one.
#[test]
fn stol_verb_command_written_as_a_list_reads_and_writes_as_a_list() -> TestResult {
    let read = Weave::from_json(&commanded("run", &json!(["./check", "--strict"])))?;
    let written: Value = serde_json::from_str(&read.to_json())?;
    assert_eq!(
        written["state"]["checking"]["run"],
        json!(["./check", "--strict"])
    );
    assert_eq!(Weave::from_json(&read.to_json())?, read);

    let parts = parts(read).map_err(|errors| format!("{errors:?}"))?;
    let line = parts.commands.first().map(|command| command.line.clone());
    let list = Line::List(vec!["./check".to_string(), "--strict".to_string()]);
    assert_eq!(line, Some(list));
    Ok(())
}

/// **`STOL-verb`** / **`STOL-exit`.** A state with two commands, or a
/// command that is not a string or a list of strings, is refused when it is
/// read, with words that name the state and say what was expected; and so
/// is `"completed": true`, `go` beside `completed` or `failed`, and a way out
/// after a command with a second condition other than `when`
/// (decision 0021).
#[test]
fn stol_verb_command_that_is_not_one_is_a_read_error() {
    let two = r#"{ "weavecode": 0.1, "state": { "checking": { "run": "./a", "take": "./b" } } }"#
        .to_string();
    let way = |way: &str| {
        format!(
            r#"{{ "weavecode": 0.1, "state": {{ "checking": {{ "run": "./a", "move": [{way}] }} }} }}"#
        )
    };
    let cases = [
        (
            way(r#"{ "completed": true, "go": "landing" }"#),
            "state \"checking\": `completed` is true; it holds the state it goes to: write { \"completed\": \"landing\" } in place of `completed` and `go`",
        ),
        (
            way(r#"{ "failed": "queued", "go": "queued" }"#),
            "state \"checking\": `go` \"queued\" beside `failed` \"queued\"; `failed` holds the state it goes to: write { \"failed\": \"queued\" }",
        ),
        (
            way(r#"{ "completed": "landing", "after": "1m" }"#),
            "state \"checking\": the way out to \"landing\" has more than one condition",
        ),
        (
            way(r#"{ "failed": "queued", "unless": { "field": "f" } }"#),
            "unknown field `unless`",
        ),
        (
            way(r#"{ "completed": "landing", "failed": "queued" }"#),
            "the way out to \"landing\" has more than one condition",
        ),
        (
            way(r#"{ "otherwise": "landing", "completed": "landing" }"#),
            "the way out to \"landing\" has more than one condition",
        ),
        (
            two,
            "state \"checking\": `run` and `take`: a state has at most one command, under one of `run`, `take` and `query`",
        ),
        (
            commanded("query", &json!(3)),
            "state \"checking\": `query`: invalid type: integer `3`, expected a command: a string, the line to run, or a list of strings, the program and each argument",
        ),
        (
            commanded("run", &json!({ "line": "./check" })),
            "expected a command: a string, the line to run, or a list of strings",
        ),
        (
            commanded("run", &json!(["./check", 3])),
            "state \"checking\": `run`: a command's list holds strings, the program and each argument, not 3",
        ),
        (
            commanded("take", &json!([])),
            "state \"checking\": `take`: a command's list is empty: it holds the program, then each argument",
        ),
    ];

    for (document, says) in cases {
        let error = Weave::from_json(&document)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(error.contains(says), "{document}: {error:?}");
    }
}

/// **`STOL-exit`.** A way out after a command that ended with status 0 is
/// written `completed`; `passed`, the word before decision 0023, is a read
/// error that says so and names the state it goes to, with or without
/// `when` beside it.
#[test]
fn stol_exit_passed_is_a_read_error_that_says_completed() {
    for way in [
        r#"{ "passed": "landing" }"#,
        r#"{ "passed": "landing", "when": { "field": "green" } }"#,
    ] {
        let document = format!(
            r#"{{ "weavecode": 0.1, "start": "checking", "state": {{ "checking": {{ "run": "./a", "move": [{way}, {{ "failed": "queued" }}] }} }} }}"#
        );
        let error = Weave::from_json(&document)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(
            error.starts_with(
                "state \"checking\": `passed` is not read: a way out after a command that ended with status 0 is written `completed`, as in { \"completed\": \"landing\" }"
            ),
            "{document}: {error:?}"
        );
    }
    let flag = r#"{ "weavecode": 0.1, "start": "checking", "state": { "checking": { "run": "./a", "move": [{ "passed": true, "go": "landing" }] } } }"#;
    let error = Weave::from_json(flag)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        error.contains("written `completed`, as in { \"completed\": \"landing\" }"),
        "{error:?}"
    );
}

/// `built`, read back from `json`, is the same weave, and `built`
/// writes what `json` says.
fn mirrors(built: &Weave, json: &str) -> TestResult {
    assert_eq!(&Weave::from_json(json)?, built, "{json}");
    assert_eq!(
        serde_json::from_str::<Value>(&built.to_json())?,
        serde_json::from_str::<Value>(json)?
    );
    Ok(())
}

/// **`STOL-verb`.** `.run(line)`, `.take(line)` and `.query(line)` on an
/// open state are the keys `run`, `take` and `query` of the state: the
/// weave the calls write is the one its JSON reads as, and writes
/// that JSON. A line is a string or a list, as in the document.
#[test]
fn stol_verb_the_rust_calls_for_a_command_mirror_the_json() -> TestResult {
    let document = |command: &str| {
        format!(
            "{{\n  \"weavecode\": 0.1,\n  \"start\": \"checking\",\n  \"state\": {{ \"checking\": {{ {command} }} }}\n}}"
        )
    };
    for word in ["run", "take", "query"] {
        let state = Weave::new().start("checking").state("checking");
        let built = match word {
            "run" => state.run("./check"),
            "take" => state.take("./check"),
            _ => state.query("./check"),
        };
        mirrors(
            &built.into(),
            &document(&format!("\"{word}\": \"./check\"")),
        )?;
    }

    let built = Weave::new()
        .start("checking")
        .state("checking")
        .run(["./check", "-s"]);
    let json = document(r#""run": ["./check", "-s"]"#);
    mirrors(&built.into(), &json)
}

/// **`STOL-exit`.** `.completed(state)` and `.failed(state)` are the ways out
/// after the command, each holding its state, and `.when(…)` after one is
/// the `when` beside it (R1): the weave the calls write is the one
/// its JSON reads as, and writes that JSON.
#[test]
#[rustfmt::skip]
fn stol_exit_the_rust_calls_for_completed_and_failed_mirror_the_json() -> TestResult {
    let built = Weave::new()
        .start("checking")
        .state("checking")
            .run("./check")
            .completed("landing").when(Expr::compare(Op::Eq, Expr::field("green"), Expr::literal(true)))
            .completed("landing")
            .failed("queued")
            .after(minutes(30)).go("queued")
        .state("landing")
        .state("queued");
    let json = r#"{
  "weavecode": 0.1,
  "start": "checking",
  "state": {
    "checking": {
      "run": "./check",
      "move": [
        { "completed": "landing", "when": { "eq": ["green", true] } },
        { "completed": "landing" },
        { "failed": "queued" },
        { "after": "30m", "go": "queued" }
      ]
    },
    "landing": {},
    "queued": {}
  }
}"#;
    mirrors(&built.into(), json)?;

    let built = Weave::new()
        .start("checking")
        .state("checking")
            .take("./check")
            .failed("queued").when(Expr::field("green"))
            .failed("parked")
            .completed("landing");
    let json = r#"{
  "weavecode": 0.1,
  "start": "checking",
  "state": {
    "checking": {
      "take": "./check",
      "move": [
        { "failed": "queued", "when": { "field": "green" } },
        { "failed": "parked" },
        { "completed": "landing" }
      ]
    }
  }
}"#;
    mirrors(&built.into(), json)?;

    let built = Weave::new()
        .start("a")
        .state("a")
            .run("./a")
            .completed("b")
        .state("b");
    let json = r#"{
  "weavecode": 0.1,
  "start": "a",
  "state": { "a": { "run": "./a", "move": [{ "completed": "b" }] }, "b": {} }
}"#;
    mirrors(&built.into(), json)
}

/// **`STOL-start`** / **`STOL-construct`.** `.start(state)` is `start` at
/// the top of the document, on the weave or after a state; said
/// twice, the last one stands, as a weave has one start: the
/// weave the calls write is the one its JSON reads as, and writes
/// that JSON.
#[test]
fn stol_start_the_rust_call_for_start_mirrors_the_json() -> TestResult {
    let json = "{\n  \"weavecode\": 0.1,\n  \"start\": \"checking\",\n  \"state\": { \"checking\": { \"move\": [{ \"go\": \"done\" }] } }\n}";
    let built = Weave::new().start("checking").state("checking").go("done");
    mirrors(&built.into(), json)?;

    let built = Weave::new()
        .start("done")
        .state("checking")
        .go("done")
        .start("checking");
    mirrors(&built, json)
}

/// **`STOL-construct`.** `.otherwise(state)` holds the state, as
/// `otherwise` does in the document (decision 0021): the weave the
/// calls write is the one its JSON reads as, and writes that JSON.
#[test]
#[rustfmt::skip]
fn stol_construct_the_rust_call_for_otherwise_mirrors_the_json() -> TestResult {
    let built = Weave::new()
        .start("ruling")
        .state("ruling")
            .when(Expr::field("green")).go("building")
            .otherwise("parked");
    let json = r#"{
  "weavecode": 0.1,
  "start": "ruling",
  "state": {
    "ruling": {
      "move": [
        { "when": { "field": "green" }, "go": "building" },
        { "otherwise": "parked" }
      ]
    }
  }
}"#;
    mirrors(&built.into(), json)
}

/// **`STOL-guard`.** A condition reads no other record (decision 0019):
/// `arrived` and `input` are not keys of a condition. A weave that
/// writes either in a condition is not read, and the error lists the keys a
/// condition has.
#[test]
fn stol_guard_a_condition_with_arrived_or_input_is_a_read_error() {
    for condition in [r#"{ "arrived": "letter" }"#, r#"{ "input": "green" }"#] {
        let json = format!(
            r#"{{ "weavecode": 0.1, "start": "waiting", "state": {{ "waiting": {{ "move": [{{ "when": {condition}, "go": "read" }}] }} }} }}"#
        );
        let error = Weave::from_json(&json)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(
            error.contains(
                "an expression has exactly one of field, query, eq, ne, lt, le, gt, ge, all, \
                 any, not"
            ),
            "{condition}: {error:?}"
        );
    }
}

/// **`STOL-construct`**, decision 0034, point 4: a weave says its states
/// as the stol built from it has them, each once: the start first, then
/// each written under `state` in the order written, then each only a way
/// out goes to.
#[test]
fn stol_construct_a_weave_says_its_states_in_the_order_parts_gives() -> TestResult {
    let weave = Weave::from_json(
        r#"{
  "weavecode": 0.1,
  "start": "b",
  "state": {
    "a": { "move": [{ "go": "c" }] },
    "b": { "move": [{ "when": { "field": "green" }, "go": "d" }, { "otherwise": "a" }] }
  }
}"#,
    )?;

    assert_eq!(weave.states(), ["b", "a", "c", "d"]);
    let parts = parts(weave.clone()).map_err(|errors| format!("{errors:?}"))?;
    assert_eq!(parts.states, weave.states());
    Ok(())
}

/// A way out as a weave says it: where it goes, how the command ended,
/// its `after`, its `when`.
type Read = (String, Option<Exited>, Option<Duration>, Option<Expr>);

/// **`STOL-guard`**, **`STOL-exit`**, **`STOL-timeout`**, decision 0034,
/// point 4: a weave says each way out of a state in the order written,
/// with where it goes and what opens it: its `when`, how the command
/// ended, its `after`. `otherwise` and a way out with no condition read
/// alike, with none of the three.
#[test]
fn stol_exit_a_weave_says_each_way_out_as_written() -> TestResult {
    let weave = Weave::from_json(
        r#"{
  "weavecode": 0.1,
  "start": "a",
  "state": {
    "a": {
      "query": ["ci", "--wait"],
      "move": [
        { "completed": "b", "when": { "field": "green" } },
        { "completed": "c" },
        { "failed": "d", "when": { "field": "late" } },
        { "failed": "d" },
        { "after": "30m", "go": "d" }
      ]
    },
    "b": { "move": [{ "when": { "field": "green" }, "go": "c" }, { "otherwise": "a" }] },
    "c": { "move": [{ "go": "a" }] }
  }
}"#,
    )?;
    let read = |state: &str| -> Vec<Read> {
        weave
            .ways_out(state)
            .map(|way| {
                (
                    way.to().to_string(),
                    way.exited(),
                    way.after(),
                    way.when().cloned(),
                )
            })
            .collect()
    };
    let green = || Some(Expr::field("green"));

    assert_eq!(
        read("a"),
        [
            ("b".to_string(), Some(Exited::Completed), None, green()),
            ("c".to_string(), Some(Exited::Completed), None, None),
            (
                "d".to_string(),
                Some(Exited::Failed),
                None,
                Some(Expr::field("late"))
            ),
            ("d".to_string(), Some(Exited::Failed), None, None),
            ("d".to_string(), None, Some(minutes(30)), None),
        ]
    );
    assert_eq!(
        read("b"),
        [
            ("c".to_string(), None, None, green()),
            ("a".to_string(), None, None, None),
        ]
    );
    assert_eq!(read("c"), [("a".to_string(), None, None, None)]);
    assert_eq!(read("d"), []);
    Ok(())
}

/// **`STOL-verb`**, decision 0034, point 4: a weave says the command of a
/// state as written, and none for a state with none.
#[test]
fn stol_verb_a_weave_says_each_states_command() -> TestResult {
    let weave = Weave::from_json(
        r#"{
  "weavecode": 0.1,
  "start": "a",
  "state": {
    "a": { "take": "./work", "move": [{ "completed": "b" }] },
    "b": {}
  }
}"#,
    )?;

    assert_eq!(
        weave.command("a"),
        Some(&Command {
            state: "a".to_string(),
            verb: Verb::Take,
            line: Line::from("./work"),
        })
    );
    assert_eq!(weave.command("b"), None);
    Ok(())
}

/// The weave of the `STOL-why` tests: a `why` at its top and on every
/// state, with a `when`, an `otherwise`, an `after` and a command.
const WITH_WHY: &str = r#"{
  "weavecode": 0.1,
  "why": "A change is checked, and lands or is parked.",
  "start": "posted",
  "state": {
    "posted": {
      "why": "Where a change comes in.",
      "move": [{ "when": { "field": "green" }, "go": "checking" }, { "otherwise": "parked" }]
    },
    "parked": {
      "why": "Not green yet; it is looked at again in a minute.",
      "move": [{ "after": "1m", "go": "posted" }]
    },
    "checking": {
      "why": "The check runs.",
      "take": "check",
      "move": [{ "completed": "landed" }, { "failed": "parked" }]
    },
    "landed": { "why": "Checked, and on main." }
  }
}"#;

/// `json` with every `why` taken out: the one at the top and each state's.
fn without_why(json: &str) -> Result<String, serde_json::Error> {
    let mut weave: Value = serde_json::from_str(json)?;
    if let Some(top) = weave.as_object_mut() {
        top.remove("why");
    }
    let states = weave.get_mut("state").and_then(Value::as_object_mut);
    for body in states.into_iter().flat_map(|states| states.values_mut()) {
        if let Some(body) = body.as_object_mut() {
            body.remove("why");
        }
    }
    serde_json::to_string(&weave)
}

/// Why a weave that writes `why` as `text`, at the top or on a state, is
/// not read: what the reader says of each place.
fn why_refused(text: &Value) -> Result<[String; 2], String> {
    let places = [
        format!("{{ \"weavecode\": 0.1, \"start\": \"a\",\n  \"why\": {text} }}"),
        format!(
            "{{ \"weavecode\": 0.1, \"start\": \"a\", \"state\": {{ \"a\": {{\n  \"why\": {text} }} }} }}"
        ),
    ];
    let mut said = Vec::new();
    for json in places {
        match Weave::from_json(&json) {
            Ok(_) => return Err(format!("{json} was read")),
            Err(error) => said.push(error.to_string()),
        }
    }
    <[String; 2]>::try_from(said).map_err(|said| format!("{said:?}"))
}

/// **`STOL-why`.** A weave says what it is for at its top and what each
/// state is for on the state (decision 0048, points 5 and 9): both are
/// read and kept, a state that says none has none, and the weave is
/// written back with each where it was read.
#[test]
fn stol_why_a_weave_and_a_state_say_why_and_both_are_read_back() -> TestResult {
    let weave = Weave::from_json(WITH_WHY)?;

    assert_eq!(
        weave.why(),
        Some("A change is checked, and lands or is parked.")
    );
    assert_eq!(weave.why_of("posted"), Some("Where a change comes in."));
    assert_eq!(weave.why_of("checking"), Some("The check runs."));
    assert_eq!(weave.why_of("landed"), Some("Checked, and on main."));
    assert_eq!(weave.why_of("nowhere"), None);

    let written: Value = serde_json::from_str(&weave.to_json())?;
    assert_eq!(written, serde_json::from_str::<Value>(WITH_WHY)?);
    assert_eq!(Weave::from_json(&weave.to_json())?, weave);

    let plain = Weave::from_json(&without_why(WITH_WHY)?)?;
    assert_eq!(plain.why(), None);
    assert_eq!(plain.why_of("posted"), None);
    assert!(!plain.to_json().contains("why"));

    // The longest `why` there may be, in bytes, is read.
    let longest = "é".repeat(250);
    let json = format!(r#"{{ "weavecode": 0.1, "start": "a", "why": "{longest}" }}"#);
    assert_eq!(Weave::from_json(&json)?.why(), Some(longest.as_str()));
    Ok(())
}

/// **`STOL-why`.** An empty `why` is refused where it is written, at the
/// top and on a state, in words that say to leave the key out (decision
/// 0048, point 10).
#[test]
fn stol_why_an_empty_why_is_refused_in_words_that_say_to_leave_it_out() -> TestResult {
    for said in why_refused(&json!(""))? {
        assert!(said.contains("`why` is empty"), "{said}");
        assert!(said.contains("leave the key out"), "{said}");
        assert!(said.contains("at line 2 column"), "{said}");
    }
    Ok(())
}

/// **`STOL-why`.** A `why` over 500 bytes is refused where it is written,
/// in words that say its size and the most there may be: bytes, not
/// characters (decision 0048, point 10).
#[test]
fn stol_why_a_why_over_500_bytes_is_refused() -> TestResult {
    for text in ["x".repeat(501), format!("{}x", "é".repeat(250))] {
        for said in why_refused(&json!(text))? {
            assert!(
                said.contains("`why` is 501 bytes: a `why` is at most 500 bytes"),
                "{said}"
            );
            assert!(said.contains("at line 2"), "{said}");
        }
    }
    Ok(())
}

/// **`STOL-why`.** A `why` that holds a control character, a new line and
/// a tab included, is refused where it is written, in words that say which
/// (decision 0048, point 10).
#[test]
fn stol_why_a_why_with_a_control_character_is_refused() -> TestResult {
    for (text, control) in [
        ("one\ntwo", r"'\n'"),
        ("one\ttwo", r"'\t'"),
        ("bell\u{7}", r"'\u{7}'"),
        ("delete\u{7f}", r"'\u{7f}'"),
        ("next\u{85}line", r"'\u{85}'"),
    ] {
        for said in why_refused(&json!(text))? {
            assert!(
                said.contains(&format!("`why` holds the control character {control}")),
                "{said}"
            );
            assert!(said.contains("holds no control character"), "{said}");
            assert!(said.contains("at line 2"), "{said}");
        }
    }
    Ok(())
}

/// **`STOL-why`.** A `why` is a string, written once: any other value,
/// `null` too, and a second `why` on one state are refused.
#[test]
fn stol_why_a_why_is_one_string() -> TestResult {
    for text in [json!(null), json!(3), json!(["a"])] {
        for said in why_refused(&text)? {
            assert!(said.contains("expected a string"), "{said}");
        }
    }
    let twice =
        r#"{ "weavecode": 0.1, "start": "a", "state": { "a": { "why": "x", "why": "y" } } }"#;
    let said = Weave::from_json(twice)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(said.contains("duplicate field `why`"), "{said}");
    Ok(())
}

/// An engine over the stol the weave `json` writes, holding no record.
fn engine(json: &str) -> Result<Engine<Value, MemoryStore<Value>>, Box<dyn Error>> {
    let mut parts: StolParts<Value> = Weave::from_json(json)?
        .parts("changes")
        .map_err(|errors| format!("{errors:?}"))?;
    parts.manifest.endpoint = "http://changes.test".to_string();
    let stol = Stol::new(parts).map_err(|errors| format!("{errors:?}"))?;
    Ok(Engine::new(stol, MemoryStore::new()))
}

/// Every step of three records through the weave `json` writes: one
/// that is green, one that is not, and their command's ending and a timer.
fn stepped(json: &str) -> Result<Vec<Stepped>, Box<dyn Error>> {
    let mut engine = engine(json)?;
    let ended = |number, exited| Ended {
        number,
        exited,
        printed: Vec::new(),
        ending: stol_engine::step::Ending::default(),
        cause: stol_engine::Cause::default(),
    };
    Ok(vec![
        engine.step(
            &[
                Arrival::handed(json!({ "green": true })),
                Arrival::handed(json!({ "green": false })),
                Arrival::handed(json!({ "green": true })),
            ],
            &[],
            0,
        )?,
        engine.step(
            &[],
            &[ended(1, Exited::Completed), ended(2, Exited::Failed)],
            30_000,
        )?,
        engine.step(&[], &[], 60_000)?,
        engine.step(&[], &[], 120_000)?,
    ])
}

/// **`STOL-why`** / **`STOL-state-only`.** A `why` decides nothing
/// (decision 0048, point 7): records stepped through a weave with a `why`
/// on every state and through the same weave without one say the same
/// thing at every step, move for move, and the stols built are the same
/// table.
#[test]
fn stol_why_a_weave_with_why_steps_as_the_same_weave_without() -> TestResult {
    let with = stepped(WITH_WHY)?;
    let without = stepped(&without_why(WITH_WHY)?)?;

    assert_eq!(with, without);
    let moves: usize = with.iter().map(|step| step.moved.len()).sum();
    assert!(moves >= 6, "the records moved: {with:?}");
    assert!(
        !format!("{with:?}").contains("why"),
        "nothing a step says carries a `why`: {with:?}"
    );
    Ok(())
}

/// The weave of decision 0048, point 5: three states that say `rests`, one
/// of them with a way out, and one state with a call that says none.
const WITH_RESTS: &str = r#"{
  "weavecode": 0.1,
  "why": "An issue is checked, and comes back refused or goes on as work.",
  "start": "checking",
  "state": {
    "checking": {
      "why": "The free checks: words, fields, size.",
      "take": "mechanical",
      "move": [
        { "completed": "sent-back", "when": { "eq": ["result", "refused"] } },
        { "completed": "ready" },
        { "failed": "broken" }
      ]
    },
    "sent-back": {
      "why": "Refused, with the reasons; it goes on when the sender says more.",
      "rests": "returned",
      "move": [{ "go": "checking", "when": { "eq": ["said-more", true] } }]
    },
    "ready": { "why": "Fit to be worked.", "rests": "finished" },
    "broken": { "why": "A check could not run.", "rests": "failed" }
  }
}"#;

/// `json` with every state's `rests` taken out.
fn without_rests(json: &str) -> Result<String, serde_json::Error> {
    let mut weave: Value = serde_json::from_str(json)?;
    let states = weave.get_mut("state").and_then(Value::as_object_mut);
    for body in states.into_iter().flat_map(|states| states.values_mut()) {
        if let Some(body) = body.as_object_mut() {
            body.remove("rests");
        }
    }
    serde_json::to_string(&weave)
}

/// What the reader says of a weave whose one state writes `rests` as
/// `written`, which it does not read.
fn rests_refused(written: &Value) -> Result<String, String> {
    let json = format!(
        "{{ \"weavecode\": 0.1, \"start\": \"a\", \"state\": {{ \"a\": {{\n  \"rests\": {written} }} }} }}"
    );
    match Weave::from_json(&json) {
        Ok(_) => Err(format!("{json} was read")),
        Err(error) => Ok(error.to_string()),
    }
}

/// **`STOL-rests`.** A state says how a record held in it rests (decision
/// 0048, points 5 and 6): each of the four kinds is read and kept, a state
/// that says none has none, and the weave is written back with each where
/// it was read, after the state's `why`.
#[test]
fn stol_rests_a_state_says_how_a_record_rests_and_it_is_read_back() -> TestResult {
    let weave = Weave::from_json(WITH_RESTS)?;

    assert_eq!(weave.rests_of("sent-back"), Some(Rests::Returned));
    assert_eq!(weave.rests_of("ready"), Some(Rests::Finished));
    assert_eq!(weave.rests_of("broken"), Some(Rests::Failed));
    assert_eq!(weave.rests_of("checking"), None);
    assert_eq!(weave.rests_of("nowhere"), None);

    let written = weave.to_json();
    assert_eq!(
        serde_json::from_str::<Value>(&written)?,
        serde_json::from_str::<Value>(WITH_RESTS)?
    );
    assert_eq!(Weave::from_json(&written)?, weave);
    let (why, rests, ways) = (
        written.find("\"why\": \"Refused").ok_or("no why")?,
        written.find("\"rests\": \"returned\"").ok_or("no rests")?,
        written.find("\"go\": \"checking\"").ok_or("no way out")?,
    );
    assert!(why < rests && rests < ways, "{written}");

    let plain = Weave::from_json(&without_rests(WITH_RESTS)?)?;
    assert_eq!(plain.rests_of("ready"), None);
    assert!(!plain.to_json().contains("rests"));

    // Each of the four is read from its word and written back as it.
    let words = ["finished", "failed", "returned", "forwarded"];
    assert_eq!(Rests::ALL.map(Rests::word), words);
    for (kind, word) in Rests::ALL.into_iter().zip(words) {
        let json = format!(
            r#"{{ "weavecode": 0.1, "start": "a", "state": {{ "a": {{ "rests": "{word}" }} }} }}"#
        );
        let weave = Weave::from_json(&json)?;
        assert_eq!(weave.rests_of("a"), Some(kind));
        assert!(weave.to_json().contains(&format!("\"rests\": \"{word}\"")));
    }
    Ok(())
}

/// **`STOL-rests`.** Any word but the four is refused where it is written,
/// in words that list the four (decision 0048, point 6): `done`, a kind in
/// capitals, and the empty word.
#[test]
fn stol_rests_any_other_word_is_refused_in_words_that_list_the_four() -> TestResult {
    for word in ["done", "Finished", ""] {
        let said = rests_refused(&json!(word))?;
        assert!(said.contains(&format!("`rests` is `{word}`")), "{said}");
        for kind in ["`finished`", "`failed`", "`returned`", "`forwarded`"] {
            assert!(said.contains(kind), "{kind} is not in: {said}");
        }
        assert!(said.contains("at line 2 column"), "{said}");
    }
    Ok(())
}

/// **`STOL-rests`.** A `rests` is one word, written once: any other value,
/// `null` too, and a second `rests` on one state are refused.
#[test]
fn stol_rests_a_rests_is_one_word() -> TestResult {
    for written in [json!(null), json!(3), json!(["finished"])] {
        let said = rests_refused(&written)?;
        assert!(said.contains("expected a string"), "{said}");
    }
    let twice = r#"{ "weavecode": 0.1, "start": "a", "state": { "a": { "rests": "failed", "rests": "failed" } } }"#;
    let said = Weave::from_json(twice)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(said.contains("duplicate field `rests`"), "{said}");

    // `rests` is a state's key: the top of a weave has none.
    let top = r#"{ "weavecode": 0.1, "start": "a", "rests": "finished" }"#;
    let said = Weave::from_json(top)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(said.contains("unknown field `rests`"), "{said}");
    Ok(())
}

/// Every step of one record through the weave `json` writes: its check
/// refuses it, a patch says more, and its second check lets it on.
fn one_record_stepped(json: &str) -> Result<Vec<Stepped>, Box<dyn Error>> {
    let mut engine = engine(json)?;
    let ended = |number, printed: Value| Ended {
        number,
        exited: Exited::Completed,
        printed: printed.to_string().into_bytes(),
        ending: stol_engine::step::Ending::default(),
        cause: stol_engine::Cause::default(),
    };
    let mut steps = vec![
        engine.step(&[Arrival::handed(json!({ "title": "x" }))], &[], 0)?,
        engine.step(&[], &[ended(1, json!({ "result": "refused" }))], 1_000)?,
        // Held in `sent-back`: a step with nothing new moves nothing.
        engine.step(&[], &[], 2_000)?,
    ];
    let held = engine.store().get("1").cloned().ok_or("no record 1")?;
    let patch = json!({ "said-more": true });
    let patch = patch.as_object().ok_or("the patch is no object")?;
    steps.push(
        engine
            .patch(held, patch, 3_000)?
            .map_err(|unreadable| unreadable.to_string())?,
    );
    steps.push(engine.step(&[], &[ended(2, json!({ "result": "fit" }))], 4_000)?);
    steps.push(engine.step(&[], &[], 5_000)?);
    Ok(steps)
}

/// **`STOL-rests`** / **`STOL-state-only`.** A `rests` decides nothing
/// (decision 0048, point 7): one record stepped through the weave of
/// decision 0048 and through the same weave without `rests` says the same
/// thing at every step, move for move, through a state that rests
/// `returned` and into one that rests `finished`.
#[test]
fn stol_rests_a_weave_with_rests_steps_as_the_same_weave_without() -> TestResult {
    let with = one_record_stepped(WITH_RESTS)?;
    let without = one_record_stepped(&without_rests(WITH_RESTS)?)?;

    assert_eq!(with, without);
    let to: Vec<&str> = with
        .iter()
        .flat_map(|step| &step.moved)
        .map(|moved| moved.to.as_str())
        .collect();
    assert_eq!(to, ["sent-back", "checking", "ready"]);
    let started: usize = with.iter().map(|step| step.started.len()).sum();
    assert_eq!(started, 2, "the check ran twice: {with:?}");
    let said = format!("{with:?}");
    for word in ["rests", "returned", "finished"] {
        assert!(
            !said.contains(word),
            "nothing a step says carries `{word}`: {said}"
        );
    }
    Ok(())
}

/// The weave of decision 0058, as the decision writes it.
const DRAFTS: &str = r#"{
  "weavecode": 0.1,
  "why": "An idea is drafted by a model, and asked again when the service says to wait.",
  "reaches": { "models": ["writer"] },
  "start": "drafting",
  "state": {
    "drafting": {
      "why": "The model drafts the idea, with the brief as its instructions.",
      "ask": { "model": "writer", "system": "brief", "prompt": "idea", "into": "draft", "usage": "spent" },
      "move": [
        { "completed": "drafted" },
        { "failed": "waiting", "when": { "eq": [{ "query": "ended" }, "limited"] } },
        { "failed": "sent-back", "when": { "eq": [{ "query": "ended" }, "refused"] } },
        { "failed": "broken" }
      ]
    },
    "waiting":   { "why": "The service said to wait.", "move": [{ "after": "1m", "go": "drafting" }] },
    "drafted":   { "why": "The draft is in `draft`.", "rests": "finished" },
    "sent-back": { "why": "The service refused the question.", "rests": "returned" },
    "broken":    { "why": "No answer could be had.", "rests": "failed" }
  }
}"#;

/// **`STOL-ask`.** The weave of decision 0058 is read, and its ask is the
/// one the decision writes, key for key; the ways out after it are those
/// after a call, and it builds.
#[test]
fn stol_ask_the_weave_of_decision_0058_is_read_key_for_key() -> TestResult {
    let weave = Weave::from_json(DRAFTS)?;
    assert_eq!(
        weave.ask("drafting"),
        Some(&Ask {
            state: "drafting".to_string(),
            model: "writer".to_string(),
            question: Question::Prompt {
                prompt: "idea".to_string(),
                system: Some("brief".to_string()),
            },
            into: "draft".to_string(),
            usage: Some("spent".to_string()),
        })
    );
    assert_eq!(weave.ask("waiting"), None);
    assert_eq!(weave.command("drafting"), None);
    assert_eq!(weave.ways_out("drafting").count(), 4);
    let parts: StolParts<Value> = weave
        .parts("drafts")
        .map_err(|errors| format!("{errors:?}"))?;
    assert_eq!(parts.asks.len(), 1);
    assert!(parts.commands.is_empty());
    Ok(())
}

/// **`STOL-ask`.** An ask of `messages` is read as one, with no system
/// message and no `usage`.
#[test]
fn stol_ask_an_ask_of_messages_is_read() -> TestResult {
    let weave = Weave::from_json(
        r#"{ "weavecode": 0.1, "state": { "chatting": { "ask": { "model": "writer", "messages": "chat", "into": "reply" } } } }"#,
    )?;
    assert_eq!(
        weave.ask("chatting").map(|ask| (&ask.question, &ask.usage)),
        Some((&Question::messages("chat"), &None))
    );
    Ok(())
}

/// **`STOL-ask`** / **`STOL-construct`.** The weave of decision 0058, read
/// and written back with `Weave::to_json`, is the same weave, and its ask
/// is written as it was read.
#[test]
fn stol_ask_the_weave_of_decision_0058_round_trips_through_json() -> TestResult {
    let read = Weave::from_json(DRAFTS)?;
    let written = read.to_json();
    let again = Weave::from_json(&written)?;
    assert_eq!(again, read);
    assert_eq!(again.to_json(), written);
    let original: Value = serde_json::from_str(DRAFTS)?;
    let document: Value = serde_json::from_str(&written)?;
    assert_eq!(document, original);
    Ok(())
}

/// **`STOL-ask`.** Each fault of an ask (decision 0058, points 2, 3 and 6)
/// is refused as it is read, placed where it is written, in words that say
/// what to write: the place is where serde_json stopped, just after the
/// text each case names, the closing brace of the ask when the fault is
/// found at its end.
#[test]
fn stol_ask_each_fault_of_an_ask_is_refused_where_it_is_written() -> TestResult {
    let ask = r#""ask": { "model": "writer", "prompt": "idea", "into": "draft" }"#;
    let cases = [
        (
            format!(r#"{ask}, "run": "./a""#),
            r#""run""#,
            "`ask` and `run`: a state has one call, under one of `run`, `take`, `query` and `ask`",
        ),
        (
            format!(r#""take": "./a", {ask}"#),
            r#""ask""#,
            "`take` and `ask`: a state has one call",
        ),
        (
            format!(r#"{ask}, "query": "./a""#),
            r#""query""#,
            "`ask` and `query`: a state has one call",
        ),
        (
            r#""ask": "writer""#.to_string(),
            r#""writer""#,
            "invalid type: string \"writer\", expected an ask: one object, as in { \"model\": \"writer\", \"prompt\": \"idea\", \"into\": \"draft\" }",
        ),
        (
            r#""ask": { "model": "writer", "temperature": 1 }"#.to_string(),
            r#""temperature""#,
            "`ask` holds `temperature`, which an ask does not take: its keys are `model`, `prompt` or `messages`, `system`, `into` and `usage`",
        ),
        (
            r#""ask": { "prompt": "idea", "messages": "chat" }"#.to_string(),
            r#""messages""#,
            "`ask` holds both `prompt` and `messages`: an ask asks one of the two",
        ),
        (
            r#""ask": { "model": "writer", "into": "draft" }"#.to_string(),
            r#""draft" }"#,
            "`ask` has neither `prompt` nor `messages`: write one, as in \"prompt\": \"idea\"",
        ),
        (
            r#""ask": { "messages": "chat", "system": "brief" }"#.to_string(),
            r#""system""#,
            "`ask` holds `system` beside `messages`: `system` is written only beside `prompt`",
        ),
        (
            r#""ask": { "prompt": "idea", "into": "draft" }"#.to_string(),
            r#""draft" }"#,
            "`ask` has no `model`: write the name the threading binds the model to, as in \"model\": \"writer\"",
        ),
        (
            r#""ask": { "model": "writer", "prompt": "idea" }"#.to_string(),
            r#""idea" }"#,
            "`ask` has no `into`: write the field the reply's text is set to, as in \"into\": \"draft\"",
        ),
        (
            r#""ask": { "model": "", "prompt": "idea", "into": "draft" }"#.to_string(),
            r#""model": """#,
            "`ask`'s `model` is empty: write the name the threading binds the model to",
        ),
        (
            r#""ask": { "model": "writer", "prompt": "", "into": "draft" }"#.to_string(),
            r#""prompt": """#,
            "`ask`'s `prompt` is empty: write the field holding the user's message",
        ),
        (
            r#""ask": { "model": "writer", "messages": "", "into": "draft" }"#.to_string(),
            r#""messages": """#,
            "`ask`'s `messages` is empty: write the field holding the list of messages",
        ),
        (
            r#""ask": { "model": "writer", "system": "", "prompt": "idea" }"#.to_string(),
            r#""system": """#,
            "`ask`'s `system` is empty: write the field holding the system message",
        ),
        (
            r#""ask": { "model": "writer", "prompt": "idea", "into": "" }"#.to_string(),
            r#""into": "" }"#,
            "`ask`'s `into` is empty: write the field the reply's text is set to",
        ),
        (
            r#""ask": { "model": "writer", "prompt": "idea", "into": "draft", "usage": "" }"#
                .to_string(),
            r#""usage": "" }"#,
            "`ask`'s `usage` is empty: write the field the reply's `usage` is set to",
        ),
        (
            r#""ask": { "model": "writer", "prompt": 3 }"#.to_string(),
            "3",
            "`ask`'s `prompt`: invalid type: integer `3`, expected a string",
        ),
    ];

    for (state, stops_after, says) in cases {
        let document =
            format!(r#"{{ "weavecode": 0.1, "state": {{ "drafting": {{ {state} }} }} }}"#);
        let Err(error) = Weave::from_json(&document) else {
            return Err(format!("{document}: read").into());
        };
        let message = error.to_string();
        assert!(
            message.starts_with("state \"drafting\": ") && message.contains(says),
            "{document}: {message:?}"
        );
        let at = document.find(stops_after).map(|at| at + stops_after.len());
        assert_eq!(
            (error.line(), Some(error.column())),
            (1, at),
            "{document}: {message:?}"
        );
    }
    Ok(())
}

/// **`STOL-ask`** / **`STOL-rests`.** `rests` beside `ask` is
/// `rests-beside-call`, as beside any call (decision 0058, point 2).
#[test]
fn stol_ask_rests_beside_an_ask_is_rests_beside_call() -> TestResult {
    let weave = Weave::from_json(
        r#"{ "weavecode": 0.1, "reaches": { "models": ["writer"] }, "start": "drafting", "state": { "drafting": { "rests": "finished", "ask": { "model": "writer", "prompt": "idea", "into": "draft" }, "move": [{ "completed": "drafted" }] }, "drafted": {} } }"#,
    )?;
    let errors = parts(weave).err().unwrap_or_default();
    assert_eq!(
        errors,
        [ConstructionError::RestsBesideCall {
            state: "drafting".to_string(),
            rests: Rests::Finished,
        }]
    );
    Ok(())
}

/// **`STOL-reaches`.** The weave of decision 0058 reads `reaches` at its
/// top, and the models it lists; a weave that writes none reaches none.
#[test]
fn stol_reaches_the_weave_of_decision_0058_reaches_its_model() -> TestResult {
    let weave = Weave::from_json(DRAFTS)?;
    assert_eq!(weave.reached(), Some(&["writer".to_string()][..]));
    assert_eq!(Weave::from_json(r#"{ "weavecode": 0.1 }"#)?.reached(), None);
    let written: Value = serde_json::from_str(&Weave::new().reaches(["writer"]).to_json())?;
    assert_eq!(written["reaches"], json!({ "models": ["writer"] }));
    Ok(())
}

/// **`STOL-reaches`.** `reaches` takes one key, `models`: any other is
/// refused as it is read, placed at the key, in words that say what to
/// write; and `reaches` is an object.
#[test]
fn stol_reaches_a_key_other_than_models_is_refused_at_the_key() -> TestResult {
    let cases = [
        (
            r#""reaches": { "models": ["writer"], "addresses": [] }"#,
            r#""addresses""#,
            "`reaches` holds `addresses`, which it does not take: its one key is `models`, the names of the models the weave asks, as in \"models\": [\"writer\"]",
        ),
        (
            r#""reaches": ["writer"]"#,
            r#""reaches": "#,
            "invalid type: sequence, expected what the weave reaches: one object, as in { \"models\": [\"writer\"] }",
        ),
        (
            r#""reaches": { "models": "writer" }"#,
            r#""writer""#,
            "invalid type: string \"writer\", expected a sequence",
        ),
    ];
    for (reaches, stops_after, says) in cases {
        let document = format!(r#"{{ "weavecode": 0.1, {reaches} }}"#);
        let Err(error) = Weave::from_json(&document) else {
            return Err(format!("{document}: read").into());
        };
        let message = error.to_string();
        assert!(message.contains(says), "{document}: {message:?}");
        let at = document.find(stops_after).map(|at| at + stops_after.len());
        assert_eq!(
            (error.line(), Some(error.column())),
            (1, at),
            "{document}: {message:?}"
        );
    }
    Ok(())
}

/// **`STOL-reaches`.** An ask of a model `reaches.models` does not list is
/// `ask-not-reached`, a construction fault that names the state and the
/// model, whether the weave writes no `reaches` or one that lists others
/// (decision 0058, point 18).
#[test]
fn stol_reaches_an_ask_of_a_model_not_reached_is_ask_not_reached() -> TestResult {
    let state = r#""start": "drafting", "state": { "drafting": { "ask": { "model": "writer", "prompt": "idea", "into": "draft" }, "move": [{ "completed": "drafted" }] }, "drafted": {} }"#;
    for reaches in [
        "",
        r#""reaches": {}, "#,
        r#""reaches": { "models": ["editor"] }, "#,
    ] {
        let weave = Weave::from_json(&format!(r#"{{ "weavecode": 0.1, {reaches}{state} }}"#))?;
        let errors = parts(weave).err().unwrap_or_default();
        assert_eq!(
            errors,
            [ConstructionError::AskNotReached {
                state: "drafting".to_string(),
                model: "writer".to_string(),
            }],
            "{reaches}"
        );
        assert_eq!(
            errors.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [
                r#"state "drafting" asks the model "writer", which the weave does not reach: list it at the top, as in "reaches": { "models": ["writer"] }"#
            ]
        );
    }
    let reached = Weave::from_json(&format!(
        r#"{{ "weavecode": 0.1, "reaches": {{ "models": ["editor", "writer"] }}, {state} }}"#
    ))?;
    assert!(parts(reached).is_ok());
    Ok(())
}
