//! **`STOL-retry`.** The example weave `examples/weaves/retry.stol.json`
//! runs through `stol test` (decision 0023, point 8): one state runs its
//! command, and a command that times out is waited on and run once more
//! before the record is `broken`.
//!
//! Three cases, one for each way the weave ends: a command that succeeds
//! at once moves the record to `done`; one that times out once is retried,
//! and the retry succeeds, so the record reaches `done` — a timeout with no
//! retry would have gone to `broken`, so reaching `done` is what says the
//! retry happened; and one that times out twice is `broken`. The case's
//! answers are the only place a command ends: nothing is run, and time
//! passes by itself.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn Error>>;

/// The example weave these cases run: `examples/weaves/retry.stol.json`
/// from this crate's folder.
fn weave() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/weaves/retry.stol.json")
}

/// A folder in the temporary directory holding the cases, removed when
/// dropped.
struct Folder(PathBuf);

impl Folder {
    fn named(name: &str) -> std::io::Result<Self> {
        let folder = format!("stol-retry-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(folder);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// Write `case` as `name` in this folder.
    fn write(&self, name: &str, case: &Value) -> std::io::Result<()> {
        std::fs::write(self.0.join(name), case.to_string())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A case of the retry weave: it posts `r1`, ends the one call of `true`
/// as `answers` says, and wants `r1` to have entered `working` and then
/// `to`.
fn case(why: &str, answers: Value, to: &str) -> Value {
    json!({
        "weave": weave().display().to_string(),
        "why": why,
        "post": [{ "id": "r1" }],
        "answers": { "true": { "r1": answers } },
        "expect": { "r1": { "trace": ["working", to] } }
    })
}

/// The three states the cases want `r1` to end in, by case file stem.
fn wanted() -> BTreeMap<&'static str, &'static str> {
    [
        ("success", "done"),
        ("retried", "done"),
        ("broken", "broken"),
    ]
    .into_iter()
    .collect()
}

/// **`STOL-retry`.** The example weave's three cases pass: a command that
/// succeeds at once moves the record to `done`; one that times out once is
/// retried and, succeeding, moves to `done`; one that times out twice is
/// `broken`. `stol test` exits 0.
#[test]
fn stol_retry_the_example_weave_runs_its_cases() -> TestResult {
    let folder = Folder::named("cases")?;
    folder.write(
        "success.json",
        &case(
            "A command that succeeds at once moves the record to done.",
            json!([{}]),
            "done",
        ),
    )?;
    folder.write(
        "retried.json",
        &case(
            "A command that times out is retried once, and the retry succeeds.",
            json!([{ "ended": "timeout" }, {}]),
            "done",
        ),
    )?;
    folder.write(
        "broken.json",
        &case(
            "A command that times out twice is broken.",
            json!([{ "ended": "timeout" }, { "ended": "timeout" }]),
            "broken",
        ),
    )?;

    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = stol_server::test::test(std::slice::from_ref(&folder.0), true, &mut out, &mut err);

    assert!(
        err.is_empty(),
        "{}",
        String::from_utf8_lossy(&err).trim_end()
    );
    let report: Value = serde_json::from_slice(&out)?;
    assert_eq!(report["passed"], json!(3), "{report:#}");
    assert_eq!(report["failed"], json!(0), "{report:#}");
    assert_eq!(report["unread"], json!([]), "{report:#}");

    // Each case, found by its file stem, wants the state the map names.
    let wanted = wanted();
    let mut seen = 0;
    for one in report["cases"].as_array().ok_or("cases is not an array")? {
        let case = one["case"].as_str().ok_or("a case names no file")?;
        let stem = Path::new(case)
            .file_stem()
            .ok_or("a case has no stem")?
            .to_string_lossy()
            .into_owned();
        let to = wanted
            .get(stem.as_str())
            .ok_or_else(|| format!("no case wanted the state of {stem}"))?;
        assert_eq!(one["ok"], json!(true), "{stem}: {report:#}");
        assert_eq!(
            one["records"]["r1"]["trace"],
            json!(["working", to]),
            "{stem}: {report:#}"
        );
        seen += 1;
    }
    assert_eq!(seen, 3, "{report:#}");

    assert_eq!(status, 0, "{report:#}");
    Ok(())
}
