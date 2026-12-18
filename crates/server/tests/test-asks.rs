//! **`STOL-ask-stand-in`.** `stol test` stands in for an ask (plan item
//! 40.19; decision 0058, point 24; decision 0059, point 18): a case's answer
//! for a model, by the name the weave asks, is `reply` with `usage`, `ended`
//! with `status` and `wait`, or `recorded`, a recorded reply read through the
//! host's own reading. The keys of a command's answer are refused for an
//! ask, and the other way round; an ask with no answer left ends
//! `unanswered`, and the case says so.

use std::error::Error;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn Error>>;

/// The weave of decision 0058, with one command beside it.
const DRAFTS: &str = r#"{
  "weavecode": 0.1,
  "why": "An idea is drafted by a model, and asked again when the service says to wait.",
  "reaches": { "models": ["writer"] },
  "start": "drafting",
  "state": {
    "drafting": {
      "ask": { "model": "writer", "system": "brief", "prompt": "idea", "into": "draft", "usage": "spent" },
      "move": [
        { "completed": "drafted" },
        { "failed": "waiting", "when": { "eq": [{ "query": "ended" }, "limited"] } },
        { "failed": "sent-back", "when": { "eq": [{ "query": "ended" }, "refused"] } },
        { "failed": "broken" }
      ]
    },
    "waiting":   { "move": [{ "after": "1m", "go": "drafting" }] },
    "drafted":   { "take": "polish", "move": [{ "completed": "polished" }] },
    "polished":  { "rests": "finished" },
    "sent-back": { "rests": "returned" },
    "broken":    { "rests": "failed" }
  }
}
"#;

/// The recorded replies of the host's tests.
const RECORDED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../host/tests/recorded");

/// A folder in the temporary directory, holding `drafts.stol.json` and
/// two recorded replies, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn named(name: &str) -> std::io::Result<Self> {
        let folder = format!("stol-test-asks-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(folder).join("drafts");
        std::fs::create_dir_all(&path)?;
        std::fs::write(path.join("drafts.stol.json"), DRAFTS)?;
        for file in ["2026-12-18-answer.json", "2026-12-18-cut.json"] {
            let from = Path::new(RECORDED).join("ollama").join(file);
            std::fs::copy(from, path.join(file))?;
        }
        Ok(Self(path))
    }

    /// `stol test --json` of `case`, written in this folder: the report and
    /// the status.
    fn test(&self, case: &Value) -> Result<(Value, u8), Box<dyn Error>> {
        let file = self.0.join("case.json");
        std::fs::write(&file, case.to_string())?;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = stol_server::test::test(&[file], true, &mut out, &mut err);
        Ok((serde_json::from_slice(&out)?, status))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if let Some(above) = self.0.parent() {
            let _ = std::fs::remove_dir_all(above);
        }
    }
}

/// A case of `DRAFTS` posting `i1`, with `answers` and `expect` as given.
fn case(answers: &Value, expect: &Value) -> Value {
    json!({
        "why": "An idea is drafted.",
        "post": [{ "id": "i1", "idea": "a lamp that dims itself", "brief": "Draft it in three lines." }],
        "answers": answers,
        "expect": { "i1": expect }
    })
}

/// The one case's report.
fn tested(report: &Value) -> &Value {
    &report["cases"][0]
}

/// **`STOL-ask-stand-in`.** The case of decision 0058: `limited`, with
/// `status` and `wait`, moves the record to `waiting`, and `reply` with
/// `usage` sets `into` and the field `usage` names.
#[test]
fn stol_ask_stand_in_the_case_of_decision_0058_passes() -> TestResult {
    let folder = Folder::named("0058")?;
    let answers = json!({
        "writer": { "i1": [
            { "ended": "limited", "status": 429, "wait": 20 },
            { "reply": "A lamp that learns your evenings.", "usage": { "total_tokens": 41 } }
        ] },
        "polish": { "i1": [{}] }
    });
    let expect = json!({
        "trace": ["drafting", "waiting", "drafting", "drafted", "polished"],
        "record": { "draft": "A lamp that learns your evenings.", "spent": { "total_tokens": 41 } },
        "rests": "finished"
    });

    let (report, status) = folder.test(&case(&answers, &expect))?;

    assert_eq!(tested(&report)["ok"], json!(true), "{report:#}");
    assert_eq!(status, 0);
    Ok(())
}

/// **`STOL-ask-stand-in`.** Any of the nine words is how the ask failed:
/// `refused` goes where the weave sends it, and `cut` to the way out left.
#[test]
fn stol_ask_stand_in_any_of_the_nine_words() -> TestResult {
    let folder = Folder::named("words")?;
    for (word, trace) in [
        ("refused", json!(["drafting", "sent-back"])),
        ("cut", json!(["drafting", "broken"])),
        ("unasked", json!(["drafting", "broken"])),
    ] {
        let answers = json!({ "writer": { "i1": [{ "ended": word }] } });
        let (report, status) = folder.test(&case(&answers, &json!({ "trace": trace })))?;
        assert_eq!(tested(&report)["ok"], json!(true), "{word}: {report:#}");
        assert_eq!(status, 0, "{word}");
    }
    Ok(())
}

/// **`STOL-ask-stand-in`.** A recorded reply is read through the host's own
/// reading: Ollama's answer completes with its text, and its reply cut at
/// its cap ends `cut` (decision 0059, point 18).
#[test]
fn stol_ask_stand_in_a_recorded_reply_through_the_hosts_reading() -> TestResult {
    let folder = Folder::named("recorded")?;
    let answered = json!({
        "writer": { "i1": [{ "recorded": "2026-12-18-answer.json" }] },
        "polish": { "i1": [{}] }
    });
    let (report, status) = folder.test(&case(
        &answered,
        &json!({ "trace": ["drafting", "drafted", "polished"] }),
    ))?;
    assert_eq!(tested(&report)["ok"], json!(true), "{report:#}");
    assert_eq!(status, 0);
    let draft = &tested(&report)["records"]["i1"]["record"]["draft"];
    assert!(
        draft.as_str().is_some_and(|draft| !draft.is_empty()),
        "{report:#}"
    );

    let cut = json!({ "writer": { "i1": [{ "recorded": "2026-12-18-cut.json" }] } });
    let (report, _) = folder.test(&case(&cut, &json!({ "trace": ["drafting", "broken"] })))?;
    assert_eq!(tested(&report)["ok"], json!(true), "{report:#}");
    assert_eq!(
        tested(&report)["records"]["i1"]["record"].get("draft"),
        None
    );
    Ok(())
}

/// **`STOL-ask-stand-in`.** An ask with no answer left ends `unanswered`,
/// to the way out left, and the case fails, saying so; so does a recorded
/// reply that is not there.
#[test]
fn stol_ask_stand_in_no_answer_left_is_unanswered_and_the_case_says_so() -> TestResult {
    let folder = Folder::named("none")?;
    let expect = json!({ "trace": ["drafting", "broken"] });

    let (report, status) = folder.test(&case(&json!({}), &expect))?;
    assert_eq!(tested(&report)["ok"], json!(false));
    assert_eq!(
        tested(&report)["failures"],
        json!(["the case has no answer 1 of `writer` for the record i1"])
    );
    assert_eq!(tested(&report)["records"]["i1"]["wanted"], Value::Null);
    assert_eq!(status, 1);

    let missing = json!({ "writer": { "i1": [{ "recorded": "no-such.json" }] } });
    let (report, _) = folder.test(&case(&missing, &expect))?;
    let failures = tested(&report)["failures"].to_string();
    assert!(
        failures.contains("the recorded reply no-such.json"),
        "{failures}"
    );
    assert_eq!(tested(&report)["records"]["i1"]["wanted"], Value::Null);
    Ok(())
}

/// **`STOL-ask-stand-in`.** The keys of a command's answer are refused in
/// an answer for an ask, and an ask's in one for a command: the case fails,
/// saying which.
#[test]
fn stol_ask_stand_in_a_commands_keys_and_an_asks_are_kept_apart() -> TestResult {
    let folder = Folder::named("apart")?;
    let answers = json!({ "writer": { "i1": [{ "exit": 0 }] } });
    let (report, _) = folder.test(&case(&answers, &json!({ "trace": ["drafting", "broken"] })))?;
    assert_eq!(
        tested(&report)["failures"],
        json!([
            "the answer for the ask of `writer` writes `exit`, which only an answer for a command writes"
        ])
    );

    let answers = json!({
        "writer": { "i1": [{ "reply": "A lamp." }] },
        "polish": { "i1": [{ "reply": "Polished." }] }
    });
    let (report, _) = folder.test(&case(
        &answers,
        &json!({ "trace": ["drafting", "drafted"] }),
    ))?;
    assert_eq!(
        tested(&report)["failures"],
        json!(["the answer for `polish` writes `reply`, which only an answer for an ask writes"])
    );
    Ok(())
}

/// **`STOL-ask-stand-in`.** An answer that is not one is refused as the case
/// is read, and `stol test` exits 2: one that writes an ask's keys and a
/// command's, two of `reply`, `ended` and `recorded`, `usage` with no
/// `reply`, or `ended` not one of the nine words.
#[test]
fn stol_ask_stand_in_an_answer_that_is_not_one_is_not_read() -> TestResult {
    let folder = Folder::named("unread")?;
    for (answer, says) in [
        (
            json!({ "reply": "x", "exit": 1 }),
            "writes `reply` of an ask's answer and `exit` of a command's",
        ),
        (
            json!({ "reply": "x", "ended": "cut" }),
            "one of `reply`, `ended` and `recorded`",
        ),
        (
            json!({ "ended": "cut", "usage": {} }),
            "`usage` is not written beside `ended`",
        ),
        (
            json!({ "ended": "late" }),
            "`ended` is `late`, not one of the nine words",
        ),
    ] {
        let answers = json!({ "writer": { "i1": [answer] } });
        let (report, status) = folder.test(&case(&answers, &json!({ "trace": [] })))?;
        let error = report["unread"][0]["error"].as_str().unwrap_or_default();
        assert!(error.contains(says), "{error}");
        assert_eq!(status, 2);
    }
    Ok(())
}
