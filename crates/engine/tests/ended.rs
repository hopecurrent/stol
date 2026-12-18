//! **`STOL-ended`.** A command that failed shows its ways out, for one try,
//! one word for why, under `ended`, read as `{ "query": "ended" }` as an
//! ask's word is (decision 0060). A weave names, in a guard on its `failed`
//! way out, each failure it goes round again on.

use std::error::Error;

use serde_json::{Value, json};
use stol_core::{Exited, Expr, Op};
use stol_engine::construct::{Stol, StolParts};
use stol_engine::define::Weave;
use stol_engine::step::Ending;
use stol_engine::{Arrival, Cause, Ended, Engine, MemoryStore, Question};

type TestResult = Result<(), Box<dyn Error>>;

type Paying = Engine<Value, MemoryStore<Value>>;

/// `{ "eq": [{ "query": "ended" }, word] }`.
fn ended(word: &str) -> Expr {
    Expr::compare(Op::Eq, Expr::query("ended"), Expr::literal(word))
}

/// A weave whose `paying` state runs its call with `verb`, and goes round
/// again on `restarted` and `timeout` only, to `again`; any other failure
/// goes to `broken`, and the failure's word is kept by the state it takes.
#[rustfmt::skip]
fn weave(verb: &str) -> Weave {
    let state = Weave::new().start("paying").state("paying");
    let state = match verb {
        "take" => state.take("pay"),
        "query" => state.query("pay"),
        _ => state.run("pay"),
    };
    state
            .completed("paid")
            .failed("again").when(ended("restarted"))
            .failed("again").when(ended("timeout"))
            .failed("unstarted").when(ended("unstarted"))
            .failed("malformed").when(ended("malformed"))
            .failed("broken").when(ended("exited"))
            .failed("silent")
        .state("again")
        .state("unstarted")
        .state("malformed")
        .state("broken")
        .state("silent")
        .state("paid")
        .into()
}

/// An engine over [`weave`] with one record posted at 10, held in `paying`
/// with its command started as number 1.
fn paying(verb: &str) -> Result<Paying, Box<dyn Error>> {
    let mut parts: StolParts<Value> = weave(verb)
        .parts("paying")
        .map_err(|errors| format!("{errors:?}"))?;
    parts.manifest.endpoint = "http://paying.test".to_string();
    let stol = Stol::new(parts).map_err(|errors| format!("{errors:?}"))?;
    let mut engine = Engine::new(stol, MemoryStore::new());
    let stepped = engine.step(&[Arrival::handed(json!({ "id": "a" }))], &[], 10)?;
    assert_eq!(stepped.started.len(), 1);
    Ok(engine)
}

/// The host's word that command 1 ended as `exited`, for `cause`, having
/// printed `printed`.
fn ending(exited: Exited, cause: Cause, printed: &str) -> Ended {
    Ended {
        number: 1,
        exited,
        printed: printed.as_bytes().to_vec(),
        ending: Ending::default(),
        cause,
    }
}

/// The state the one record is held in.
fn state(engine: &Paying) -> Option<String> {
    engine.store().iter().next().map(|held| held.state.clone())
}

/// **`STOL-ended`** / **`STOL-restart`.** Each cause a host says is shown
/// as its word, and a guard on `failed` picks it: a weave goes round again
/// on a restart and a timeout, and not on the command's own failure.
#[test]
fn stol_ended_a_failed_command_shows_why_in_one_word() -> TestResult {
    for (cause, to) in [
        (Cause::Restarted, "again"),
        (Cause::Timeout, "again"),
        (Cause::Unstarted, "unstarted"),
        (Cause::Exited, "broken"),
    ] {
        let mut engine = paying("run")?;
        engine.step(&[], &[ending(Exited::Failed, cause, "")], 20)?;
        assert_eq!(state(&engine).as_deref(), Some(to), "{}", cause.word());
    }
    Ok(())
}

/// **`STOL-ended`** / **`STOL-query`.** A `query` that failed shows only
/// its word, whatever it printed; one that completed shows what it
/// printed, and no word.
#[test]
fn stol_ended_a_failed_query_shows_only_its_word() -> TestResult {
    let mut failed = paying("query")?;
    let printed = r#"{ "ended": "restarted" }"#;
    failed.step(&[], &[ending(Exited::Failed, Cause::Exited, printed)], 20)?;
    assert_eq!(state(&failed).as_deref(), Some("broken"));

    let mut completed = paying("query")?;
    completed.step(&[], &[ending(Exited::Completed, Cause::Exited, "{}")], 20)?;
    assert_eq!(state(&completed).as_deref(), Some("paid"));
    Ok(())
}

/// **`STOL-ended`** / **`STOL-take`.** A `take` or a `query` that exited 0
/// and printed no JSON object failed `malformed`.
#[test]
fn stol_ended_a_call_that_printed_no_object_is_malformed() -> TestResult {
    for verb in ["take", "query"] {
        let mut engine = paying(verb)?;
        engine.step(&[], &[ending(Exited::Completed, Cause::Exited, "paid")], 20)?;
        assert_eq!(state(&engine).as_deref(), Some("malformed"), "{verb}");
    }
    Ok(())
}

/// **`STOL-ended`.** The word is for the one try after the command ended:
/// it is not kept on the record.
#[test]
fn stol_ended_the_word_is_kept_nowhere() -> TestResult {
    let mut engine = paying("run")?;
    engine.step(&[], &[ending(Exited::Failed, Cause::Restarted, "")], 20)?;
    let held = engine.store().iter().next().ok_or("not held")?;
    assert_eq!(held.record(), &json!({ "id": "a" }));
    Ok(())
}

/// **`STOL-ended`** / **`STOL-ask-ends`.** An ask its host stopped while it
/// waited shows `restarted`, as a command does, in place of what it
/// printed; one that failed otherwise shows the word its answer gave.
#[test]
fn stol_ended_an_ask_cut_off_by_a_restart_says_restarted() -> TestResult {
    #[rustfmt::skip]
    let weave: Weave = Weave::new()
        .reaches(["writer"])
        .start("asking")
        .state("asking")
            .ask("writer", Question::prompt("idea"), "draft")
            .completed("done")
            .failed("again").when(ended("restarted"))
            .failed("waiting").when(ended("unanswered"))
            .failed("broken")
        .state("again")
        .state("waiting")
        .state("broken")
        .state("done")
        .into();
    for (cause, printed, to) in [
        (Cause::Restarted, "", "again"),
        (Cause::Exited, r#"{ "ended": "unanswered" }"#, "waiting"),
    ] {
        let mut parts: StolParts<Value> = weave
            .clone()
            .parts("asking")
            .map_err(|errors| format!("{errors:?}"))?;
        parts.manifest.endpoint = "http://asking.test".to_string();
        let stol = Stol::new(parts).map_err(|errors| format!("{errors:?}"))?;
        let mut engine = Engine::new(stol, MemoryStore::new());
        let record = json!({ "idea": "a lamp" });
        let stepped = engine.step(&[Arrival::handed(record)], &[], 10)?;
        let number = stepped.asked.first().ok_or("nothing asked")?.number;
        let ended = Ended {
            number,
            ..ending(Exited::Failed, cause, printed)
        };
        engine.step(&[], &[ended], 20)?;
        assert_eq!(state(&engine).as_deref(), Some(to), "{}", cause.word());
    }
    Ok(())
}
