//! The tests of the ending of an answer (plan item 40.10). The bodies here
//! are written in the test, not recordings: `tests/ask_ending.rs` runs every
//! recorded reply through to its ending.

use serde_json::json;
use stol_engine::Question;

use super::*;

/// The ask of decision 0058: `draft` takes the text, `spent` the usage.
fn the_ask() -> Ask {
    Ask {
        state: "drafting".to_string(),
        model: "writer".to_string(),
        question: Question::prompt("idea"),
        into: "draft".to_string(),
        usage: Some("spent".to_string()),
    }
}

/// An answer that came, with `status`, `headers` and `body`.
fn came(status: u16, headers: &[(&str, &str)], body: &Value) -> Answer {
    Answer::Came {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
        body: body.to_string().into_bytes(),
    }
}

/// A reply in R1's shape, with `content` and `finish_reason`.
fn reply(content: &Value, finish: &str) -> Value {
    json!({
        "id": "r-1",
        "model": "m",
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": content }, "finish_reason": finish }],
        "usage": { "total_tokens": 41 }
    })
}

/// The word, `status` and `wait` of an ending that failed; none for one
/// that completed.
fn word_of(ending: &Ending) -> Option<(Failed, Option<u16>, Option<u64>)> {
    match ending {
        Ending::Failed {
            failed,
            status,
            wait,
            ..
        } => Some((*failed, *status, *wait)),
        Ending::Completed { .. } => None,
    }
}

/// **`STOL-ask-ends`.** A reply with text completes, and its patch sets
/// `into` to the text and the field `usage` names to the reply's `usage`
/// (0058, point 7); the log keeps the model, `id` and `finish_reason`
/// (0059, point 13).
#[test]
fn stol_ask_ends_a_reply_with_text_completes_with_its_patch() -> Result<(), String> {
    let ending = Ending::of(
        &the_ask(),
        None,
        &came(200, &[], &reply(&json!("A lamp."), "stop")),
        0,
    );
    let Ending::Completed { patch, log } = ending else {
        return Err(format!("not completed: {ending:?}"));
    };
    assert_eq!(
        patch,
        json!({ "draft": "A lamp.", "spent": { "total_tokens": 41 } })
    );
    assert_eq!(log.get("model"), Some(&json!("m")));
    assert_eq!(log.get("id"), Some(&json!("r-1")));
    assert_eq!(log.get("finish_reason"), Some(&json!("stop")));
    Ok(())
}

/// **`STOL-ask-ends`.** An ask that names no `usage` sets only `into`; a
/// reply with no `usage` sets nothing under the field `usage` names (0058,
/// point 7).
#[test]
fn stol_ask_ends_usage_is_set_only_when_both_are_written() {
    let mut ask = the_ask();
    ask.usage = None;
    let ending = Ending::of(&ask, None, &came(200, &[], &reply(&json!("x"), "stop")), 0);
    assert!(
        matches!(ending, Ending::Completed { ref patch, .. } if *patch == json!({ "draft": "x" }))
    );
    let mut body = reply(&json!("x"), "stop");
    if let Some(body) = body.as_object_mut() {
        body.remove("usage");
    }
    let ending = Ending::of(&the_ask(), None, &came(200, &[], &body), 0);
    assert!(
        matches!(ending, Ending::Completed { ref patch, .. } if *patch == json!({ "draft": "x" }))
    );
}

/// **`STOL-ask-ends`.** No answer within the limit is `timeout`; no answer
/// otherwise is `unanswered`; neither has a status or a wait (0058).
#[test]
fn stol_ask_ends_no_answer_is_timeout_or_unanswered() {
    let none = |limit_passed| Answer::NoneCame {
        why: "no connection".to_string(),
        limit_passed,
    };
    assert_eq!(
        word_of(&Ending::of(&the_ask(), None, &none(true), 0)),
        Some((Failed::Timeout, None, None))
    );
    assert_eq!(
        word_of(&Ending::of(&the_ask(), None, &none(false), 0)),
        Some((Failed::Unanswered, None, None))
    );
}

/// **`STOL-ask-ends`.** A body longer than 1 MiB is `malformed`, even of a
/// 2xx whose start reads as a reply, and of a status that would say
/// another word (0058); one of exactly 1 MiB is read.
#[test]
fn stol_ask_ends_a_body_over_one_mib_is_malformed() {
    let mut long = reply(&json!("x"), "stop").to_string().into_bytes();
    let short = long.clone();
    long.resize(BODY_MOST + 1, b' ');
    for status in [200, 429] {
        let answer = Answer::Came {
            status,
            headers: Vec::new(),
            body: long.clone(),
        };
        assert_eq!(
            word_of(&Ending::of(&the_ask(), None, &answer, 0)),
            Some((Failed::Malformed, Some(status), None))
        );
    }
    let mut exact = short;
    exact.resize(BODY_MOST, b' ');
    let answer = Answer::Came {
        status: 200,
        headers: Vec::new(),
        body: exact,
    };
    assert!(matches!(
        Ending::of(&the_ask(), None, &answer, 0),
        Ending::Completed { .. }
    ));
}

/// **`STOL-ask-ends`.** A status that is not 2xx is worded by its rows
/// (plan item 40.8), with its `status` and the `wait` its headers say
/// (plan item 40.9); the log keeps the error (0059, point 13).
#[test]
fn stol_ask_ends_a_status_is_worded_with_status_and_wait() -> Result<(), String> {
    let body =
        json!({ "error": { "message": "slow down", "type": "t", "code": "rate_limit_exceeded" } });
    let ending = Ending::of(
        &the_ask(),
        None,
        &came(429, &[("Retry-After", "1.5")], &body),
        0,
    );
    assert_eq!(
        word_of(&ending),
        Some((Failed::Limited, Some(429), Some(2)))
    );
    let Ending::Failed { log, .. } = ending else {
        return Err(format!("not failed: {ending:?}"));
    };
    assert_eq!(log["error"]["code"], json!("rate_limit_exceeded"));
    let spent = json!({ "error": { "message": "m", "code": "insufficient_quota" } });
    assert_eq!(
        word_of(&Ending::of(&the_ask(), None, &came(429, &[], &spent), 0)),
        Some((Failed::Spent, Some(429), None))
    );
    assert_eq!(
        word_of(&Ending::of(
            &the_ask(),
            Some(Service::OpenRouter),
            &came(503, &[], &json!({})),
            0
        )),
        Some((Failed::Refused, Some(503), None))
    );
    Ok(())
}

/// **`STOL-ask-ends`.** An error inside a 200 ends as the status its
/// `code` names (R7, R5; 0059, point 7), and `status` stays 200; with no
/// status to read, `unanswered`. `wait` comes with it when a header says
/// one (point 14).
#[test]
fn stol_ask_ends_an_error_inside_a_200_ends_as_the_status_it_names() {
    let named = |code: Value| json!({ "error": { "message": "m", "code": code } });
    let hint = [("retry-after-ms", "2500")];
    assert_eq!(
        word_of(&Ending::of(
            &the_ask(),
            None,
            &came(200, &hint, &named(json!(429))),
            0
        )),
        Some((Failed::Limited, Some(200), Some(3)))
    );
    assert_eq!(
        word_of(&Ending::of(
            &the_ask(),
            None,
            &came(200, &[], &named(json!("403"))),
            0
        )),
        Some((Failed::Refused, Some(200), None))
    );
    assert_eq!(
        word_of(&Ending::of(
            &the_ask(),
            Some(Service::OpenRouter),
            &came(200, &[], &named(json!(503))),
            0
        )),
        Some((Failed::Refused, Some(200), None))
    );
    assert_eq!(
        word_of(&Ending::of(
            &the_ask(),
            None,
            &came(200, &[], &named(json!("oops"))),
            0
        )),
        Some((Failed::Unanswered, Some(200), None))
    );
}

/// **`STOL-ask-ends`.** The rows for a 2xx, in their order: `refused`
/// before `cut`, `cut` whatever `content` holds, `empty` for no text,
/// `malformed` for no reply (R1, R5, R7); each with status 200.
#[test]
fn stol_ask_ends_the_rows_for_a_2xx_in_order() {
    let refused = json!({
        "choices": [{ "message": { "content": "x", "refusal": "No." }, "finish_reason": "length" }]
    });
    let rows = [
        (refused, Failed::Refused),
        (reply(&json!("half a"), "length"), Failed::Cut),
        (reply(&json!(null), "length"), Failed::Cut),
        (reply(&json!("x"), "content_filter"), Failed::Refused),
        (reply(&json!("x"), "tool_calls"), Failed::Malformed),
        (reply(&json!("  "), "stop"), Failed::Empty),
        (reply(&json!("x"), "error"), Failed::Unanswered),
        (json!({ "choices": [] }), Failed::Malformed),
    ];
    for (body, word) in rows {
        assert_eq!(
            word_of(&Ending::of(&the_ask(), None, &came(200, &[], &body), 0)),
            Some((word, Some(200), None)),
            "{body}"
        );
    }
    let not_json = Answer::Came {
        status: 200,
        headers: Vec::new(),
        body: b"<html>busy</html>".to_vec(),
    };
    let ending = Ending::of(&the_ask(), None, &not_json, 0);
    assert_eq!(word_of(&ending), Some((Failed::Malformed, Some(200), None)));
}

/// **`STOL-ask-ends`.** The engine is told a completed ask as a command
/// that exited 0 and printed the patch; a failed one as exit 1 printing
/// `ended`, with `status` and `wait` when there are; `timeout` as past its
/// limit (0058, points 7 to 9).
#[test]
fn stol_ask_ends_the_engine_is_told_as_for_a_command() {
    let completed = Ending::completed(&the_ask(), "A lamp.", None).ran();
    assert_eq!(completed.end, End::Status(0));
    assert_eq!(completed.stdout, br#"{"draft":"A lamp."}"#);
    assert!(!completed.timed_out);
    let limited = failed(Failed::Limited, Some(429), Some(20), Map::new()).ran();
    assert_eq!(limited.end, End::Status(1));
    let printed: Value = serde_json::from_slice(&limited.stdout).unwrap_or_default();
    assert_eq!(
        printed,
        json!({ "ended": "limited", "status": 429, "wait": 20 })
    );
    let timeout = failed(Failed::Timeout, None, None, Map::new()).ran();
    assert_eq!(timeout.stdout, br#"{"ended":"timeout"}"#);
    assert!(timeout.timed_out);
}
