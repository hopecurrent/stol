//! **`STOL-ask`.** A state may ask a model in place of a command (decision
//! 0058). These tests hold the contract of item 40.1: the weave of the
//! decision is written with the builder, makes a stol that lists its one
//! ask and no command, and is written as JSON as the decision writes it.
//! And they hold item 40.3: a record that enters the state asks, and how the
//! ask ended, as the host says it in an `Ended`, moves it (`STOL-ask-ends`).

use std::error::Error;

use serde_json::{Value, json};
use stol_core::{Exited, Expr, Op};
use stol_engine::construct::{Stol, StolParts};
use stol_engine::define::{Weave, minutes};
use stol_engine::step::Ending;
use stol_engine::{Arrival, Ask, Ended, Engine, MemoryStore, Question, Reason, Stepped};

type TestResult = Result<(), Box<dyn Error>>;

/// `{ "eq": [{ "query": "ended" }, word] }`: the ask ended as `word` says.
fn ended(word: &str) -> Expr {
    Expr::compare(Op::Eq, Expr::query("ended"), Expr::literal(word))
}

/// The weave of decision 0058, written with the builder, but its `why`s
/// and `rests`, which the builder does not write.
#[rustfmt::skip]
fn drafts() -> Weave {
    Weave::new()
        .reaches(["writer"])
        .start("drafting")
        .state("drafting")
            .ask("writer", Question::prompt_after("brief", "idea"), "draft")
            .usage("spent")
            .completed("drafted")
            .failed("waiting").when(ended("limited"))
            .failed("sent-back").when(ended("refused"))
            .failed("broken")
        .state("waiting")
            .after(minutes(1)).go("drafting")
        .state("drafted")
        .state("sent-back")
        .state("broken")
        .into()
}

/// The ask decision 0058 writes on `drafting`.
fn the_ask() -> Ask {
    Ask {
        state: "drafting".to_string(),
        model: "writer".to_string(),
        question: Question::Prompt {
            prompt: "idea".to_string(),
            system: Some("brief".to_string()),
        },
        into: "draft".to_string(),
        usage: Some("spent".to_string()),
    }
}

/// **`STOL-ask`** / **`STOL-construct`.** The weave of decision 0058 makes
/// a stol, which lists its one ask, on `drafting`, and no command: the ways
/// out after the ask are not ways out after a call a state does not have.
#[test]
fn stol_ask_the_weave_of_decision_0058_builds_with_one_ask_and_no_command() -> TestResult {
    let mut parts: StolParts<Value> = drafts()
        .parts("drafts")
        .map_err(|errors| format!("{errors:?}"))?;
    parts.manifest.endpoint = "http://drafts.test".to_string();
    let stol = Stol::new(parts).map_err(|errors| format!("{errors:?}"))?;
    assert_eq!(stol.asks(), [the_ask()]);
    assert_eq!(stol.ask("drafting"), Some(&the_ask()));
    assert!(stol.commands().is_empty());
    assert_eq!(stol.ask("waiting"), None);
    Ok(())
}

/// **`STOL-ask`.** `Weave::to_json` writes the ask as decision 0058 writes
/// it, in its order: `model`, `system`, `prompt`, `into`, `usage`.
#[test]
fn stol_ask_the_weave_writes_the_ask_as_decision_0058_does() -> TestResult {
    let weave = drafts();
    assert_eq!(weave.ask("drafting"), Some(&the_ask()));
    let written = weave.to_json();
    let document: Value = serde_json::from_str(&written)?;
    let ask = &document["state"]["drafting"]["ask"];
    assert_eq!(
        ask,
        &json!({ "model": "writer", "system": "brief", "prompt": "idea", "into": "draft", "usage": "spent" })
    );
    let keys: Vec<&str> = ask
        .as_object()
        .map(|ask| ask.keys().map(String::as_str).collect())
        .unwrap_or_default();
    // serde_json's map keeps keys sorted unless told otherwise: the order
    // is read from the text itself.
    let at = |key: &str| written.find(&format!("\"{key}\":"));
    let order: Vec<Option<usize>> = ["model", "system", "prompt", "into", "usage"]
        .iter()
        .map(|key| at(key))
        .collect();
    assert_eq!(keys.len(), 5);
    assert!(order.iter().all(Option::is_some), "{written}");
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{written}");
    assert_eq!(
        document["state"]["drafting"]["move"][1],
        json!({ "failed": "waiting", "when": { "eq": [{ "query": "ended" }, "limited"] } })
    );
    Ok(())
}

/// **`STOL-ask`.** An ask of a list of messages is written with
/// `messages`, and with no `system`, and no `usage` when none is named.
#[test]
fn stol_ask_an_ask_of_messages_is_written_with_messages() -> TestResult {
    #[rustfmt::skip]
    let weave: Weave = Weave::new()
        .reaches(["writer"])
        .start("chatting")
        .state("chatting")
            .ask("writer", Question::messages("chat"), "reply")
            .completed("done")
        .state("done")
        .into();
    let document: Value = serde_json::from_str(&weave.to_json())?;
    assert_eq!(
        document["state"]["chatting"]["ask"],
        json!({ "model": "writer", "messages": "chat", "into": "reply" })
    );
    Ok(())
}

/// A stol of the weave of decision 0058, stepped, its records in memory.
type Drafts = Engine<Value, MemoryStore<Value>>;

/// An engine for the weave of decision 0058, its records in memory.
fn engine() -> Result<Drafts, String> {
    let mut parts: StolParts<Value> = drafts()
        .parts("drafts")
        .map_err(|errors| format!("{errors:?}"))?;
    parts.manifest.endpoint = "http://drafts.test".to_string();
    let stol = Stol::new(parts).map_err(|errors| format!("{errors:?}"))?;
    Ok(Engine::new(stol, MemoryStore::new()))
}

/// The idea the record of these tests is posted with.
fn idea() -> Value {
    json!({ "idea": "a lamp that dims itself", "brief": "Draft it in three lines." })
}

/// An engine with the record of [`idea`] posted at 10, held as `1` in
/// `drafting`, and what the step said.
fn posted() -> Result<(Drafts, Stepped), Box<dyn Error>> {
    let mut engine = engine()?;
    let stepped = engine.step(&[Arrival::handed(idea())], &[], 10)?;
    Ok((engine, stepped))
}

/// What the host says of ask `number`: it ended as `exited`, having
/// printed `printed`.
fn ending(number: u64, exited: Exited, printed: &str) -> Ended {
    Ended {
        number,
        exited,
        printed: printed.as_bytes().to_vec(),
        ending: Ending::default(),
        cause: stol_engine::Cause::default(),
    }
}

/// Where `1` is held, its state and its record; `None` when it is not.
fn where_is(engine: &Drafts) -> Option<(String, Value)> {
    let held = engine.store().get("1")?;
    Some((held.state.clone(), held.record().clone()))
}

/// **`STOL-ask`.** A record posted in `drafting`, a state that asks, is said
/// once in `asked`, with its record and the number the store handed out,
/// and in no `started`: an ask runs no program. The number is kept on the
/// record as a command's is.
#[test]
fn stol_ask_a_record_that_enters_a_state_that_asks_is_said_in_asked() -> TestResult {
    let (engine, stepped) = posted()?;
    assert!(stepped.started.is_empty());
    assert_eq!(stepped.asked.len(), 1);
    let asked = &stepped.asked[0];
    assert_eq!(
        (
            asked.id.as_str(),
            asked.state.as_str(),
            &asked.ask,
            &asked.record
        ),
        ("1", "drafting", &the_ask(), &idea())
    );
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(held.command, Some(asked.number));
    Ok(())
}

/// **`STOL-ask-ends`.** An ask that completed printed one JSON object: it is
/// laid over the record as a patch, and the record moves to `drafted`
/// holding the draft and what it spent, and every field it had.
#[test]
fn stol_ask_ends_completed_lays_the_patch_over_the_record() -> TestResult {
    let (mut engine, stepped) = posted()?;
    let number = stepped.asked[0].number;
    let printed = r#"{"draft":"A lamp that learns your evenings.","spent":{"total_tokens":41}}"#;
    let after = engine.step(&[], &[ending(number, Exited::Completed, printed)], 20)?;
    let mut drafted = idea();
    drafted["draft"] = json!("A lamp that learns your evenings.");
    drafted["spent"] = json!({ "total_tokens": 41 });
    assert_eq!(where_is(&engine), Some(("drafted".to_string(), drafted)));
    assert_eq!(after.moved.len(), 1);
    assert_eq!(after.moved[0].reason, Reason::Completed);
    assert!(after.asked.is_empty() && after.started.is_empty());
    Ok(())
}

/// **`STOL-ask-ends`.** An ask that failed leaves the record as it was, and
/// what the host printed is shown to the ways out for this one try, read as
/// `{ "query": "ended" }`: `limited` moves it to `waiting`, `refused` to
/// `sent-back`, and nothing printed to `broken`. None of it is in the
/// record after.
#[test]
fn stol_ask_ends_failed_is_shown_to_the_ways_out_for_one_try() -> TestResult {
    for (printed, to) in [
        (r#"{"ended":"limited","status":429}"#, "waiting"),
        (r#"{"ended":"refused"}"#, "sent-back"),
        ("", "broken"),
    ] {
        let (mut engine, stepped) = posted()?;
        let number = stepped.asked[0].number;
        let after = engine.step(&[], &[ending(number, Exited::Failed, printed)], 20)?;
        assert_eq!(
            where_is(&engine),
            Some((to.to_string(), idea())),
            "{printed:?}"
        );
        assert_eq!(after.moved[0].reason, Reason::Failed, "{printed:?}");
    }
    Ok(())
}

/// **`STOL-ask-ends`.** An ask the host says completed, that printed no JSON
/// object, did not do what an ask says: it counts as failed, and the record
/// moves to `broken`, as it was.
#[test]
fn stol_ask_ends_completed_with_no_json_object_counts_as_failed() -> TestResult {
    for printed in ["", "A lamp.", r#"["a lamp"]"#] {
        let (mut engine, stepped) = posted()?;
        let number = stepped.asked[0].number;
        let after = engine.step(&[], &[ending(number, Exited::Completed, printed)], 20)?;
        assert_eq!(
            where_is(&engine),
            Some(("broken".to_string(), idea())),
            "{printed:?}"
        );
        assert_eq!(after.moved[0].reason, Reason::Failed, "{printed:?}");
    }
    Ok(())
}

/// **`STOL-ask-ends`** / **`STOL-exit`.** An ask the host says ran out of
/// time is `TimedOut` in the move and the log, as a command is.
#[test]
fn stol_ask_ends_timed_out_is_said_as_for_a_command() -> TestResult {
    let (mut engine, stepped) = posted()?;
    let mut timed_out = ending(stepped.asked[0].number, Exited::Failed, "");
    timed_out.ending.timed_out = true;
    let after = engine.step(&[], &[timed_out], 20)?;
    assert_eq!(after.moved[0].reason, Reason::TimedOut);
    let held = engine.store().get("1").ok_or("not held")?;
    assert_eq!(
        held.log.last().map(|entry| entry.reason),
        Some(Reason::TimedOut)
    );
    Ok(())
}

/// **`STOL-ask-ends`** / **`STOL-exit`.** An ending counts only for the stay
/// that made the ask: a record that waited and asked again holds a new
/// number, and an ending with the old one moves nothing.
#[test]
fn stol_ask_ends_an_ending_with_an_old_number_moves_nothing() -> TestResult {
    let (mut engine, stepped) = posted()?;
    let first = stepped.asked[0].number;
    let limited = r#"{"ended":"limited","status":429}"#;
    engine.step(&[], &[ending(first, Exited::Failed, limited)], 20)?;
    let again = engine.step(&[], &[], 20 + 60_000)?;
    assert_eq!(again.asked.len(), 1);
    assert_ne!(again.asked[0].number, first);
    let late = engine.step(
        &[],
        &[ending(first, Exited::Completed, r#"{"draft":"late"}"#)],
        20 + 60_001,
    )?;
    assert!(late.moved.is_empty() && late.shown.is_empty());
    assert_eq!(where_is(&engine), Some(("drafting".to_string(), idea())));
    Ok(())
}
