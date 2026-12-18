//! **`STOL-ask`.** A state may ask a model in place of a command (decision
//! 0058). These tests hold the contract of item 40.1: the weave of the
//! decision is written with the builder, makes a stol that lists its one
//! ask and no command, and is written as JSON as the decision writes it.

use std::error::Error;

use serde_json::{Value, json};
use stol_core::{Expr, Op};
use stol_engine::construct::{Stol, StolParts};
use stol_engine::define::{Weave, minutes};
use stol_engine::{Ask, Question};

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
