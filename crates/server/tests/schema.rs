//! The JSON Schemas in `schema/`, one for a weave, a threading and a case of
//! `stol test`, held to what stol itself reads (decision 0051).
//!
//! They are for an editor, and the reader is the authority. Every document
//! stol reads, its schema passes: the examples, the weaves and cases among
//! the tests' fixtures, and `schema/testdata/<document>/ok`. Every one in
//! `bad`, stol refuses, and its schema does too, but for those in
//! [`NOT_OF_SHAPE`].

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use jsonschema::Validator;
use serde_json::Value;
use stol_engine::construct::Stol;
use stol_engine::define::Weave;
use stol_host::threading::Threading;

type TestResult = Result<(), Box<dyn Error>>;

/// The bad weaves the schema passes: each breaks a rule that needs more of
/// the weave than one value's shape. `stol check` says each.
const NOT_OF_SHAPE: &[&str] = &[
    // `reaches` at the top and the `ask` in a state, side by side.
    "ask-not-reached.json",
    "beside-command.json",
    "dead-after-command.json",
    "dead-way-out.json",
    "no-command.json",
    "no-rows.json",
    "rests-beside-call.json",
    "say-trace.json",
    "say-unknown.json",
    "two-commands.json",
    "unknown-start.json",
    // At most 500 bytes, and a schema counts characters.
    "why-over-500-bytes.json",
    "why-over-500-bytes-at-the-top.json",
];

/// Why stol does not read the document in a file, or `Ok` when it does.
type Reader = fn(&Path) -> Result<(), String>;

fn weave(file: &Path) -> Result<(), String> {
    let text = fs::read_to_string(file).map_err(|error| error.to_string())?;
    let weave = Weave::from_json(&text).map_err(|error| error.to_string())?;
    let mut parts = weave
        .parts::<Value, ()>("fixture")
        .map_err(|errors| format!("{errors:?}"))?;
    "http://localhost:1".clone_into(&mut parts.manifest.endpoint);
    Stol::new(parts)
        .map(|_| ())
        .map_err(|errors| format!("{errors:?}"))
}

fn threading(file: &Path) -> Result<(), String> {
    let text = fs::read_to_string(file).map_err(|error| error.to_string())?;
    Threading::from_json(&text)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// `stol test` exits 2 for a case it cannot read, whatever a case it reads
/// then shows.
fn case(file: &Path) -> Result<(), String> {
    let mut said = Vec::new();
    match stol_server::test::test(&[file.to_path_buf()], false, &mut Vec::new(), &mut said) {
        2 => Err(String::from_utf8_lossy(&said).into_owned()),
        _ => Ok(()),
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn json(file: &Path) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(file)?)?)
}

/// Every `.json` file under `folder`, in path order.
fn files(folder: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(files(&path)?);
        } else if path.extension().is_some_and(|ext| ext == "json") {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// The documents written to be used: the examples, and the weaves and cases
/// among the tests' fixtures. A weave's name ends in `.stol.json`; of the
/// rest, a threading is under `examples/` and a case is not.
fn written(document: &str) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut found = Vec::new();
    for folder in [
        "examples",
        "crates/engine/tests/fixtures",
        "crates/server/tests/fixtures",
    ] {
        let rest = if folder == "examples" {
            "threading"
        } else {
            "case"
        };
        for file in files(&root().join(folder))? {
            let is_weave = file.to_string_lossy().ends_with(".stol.json");
            if document == if is_weave { "weave" } else { rest } {
                found.push(file);
            }
        }
    }
    Ok(found)
}

fn validator(schema: &str) -> Result<Validator, Box<dyn Error>> {
    let file = root().join("schema").join(format!("{schema}.schema.json"));
    Ok(jsonschema::draft202012::new(&json(&file)?)?)
}

/// `schema` and `reads` agree on each `document`, good and bad.
fn agree(document: &str, schema: &str, reads: Reader) -> TestResult {
    let schema = validator(schema)?;
    let testdata = root().join("schema/testdata").join(document);

    let mut good = written(document)?;
    assert!(!good.is_empty(), "no {document} is written anywhere");
    good.extend(files(&testdata.join("ok"))?);
    for file in good {
        let shown = file.display();
        assert_eq!(reads(&file), Ok(()), "{shown}: stol refuses it");
        let errors: Vec<String> = schema
            .iter_errors(&json(&file)?)
            .map(|error| format!("{error} at {}", error.instance_path()))
            .collect();
        assert!(errors.is_empty(), "{shown}: {errors:?}");
    }

    let bad = files(&testdata.join("bad"))?;
    assert!(!bad.is_empty(), "no bad {document}");
    for file in bad {
        let shown = file.display();
        assert!(reads(&file).is_err(), "{shown}: stol reads it");
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        assert_eq!(
            schema.is_valid(&json(&file)?),
            document == "weave" && NOT_OF_SHAPE.contains(&name.as_ref()),
            "{shown}: whether the schema passes it"
        );
    }
    Ok(())
}

/// **`STOL-construct`**, decision 0051.
#[test]
fn stol_construct_the_weave_schema_agrees_with_the_reader() -> TestResult {
    agree("weave", "weavecode", weave)
}

/// **`STOL-host`**, decision 0051.
#[test]
fn stol_host_the_threading_schema_agrees_with_the_reader() -> TestResult {
    agree("threading", "threading", threading)
}

/// **`STOL-test`**, decision 0051.
#[test]
fn stol_test_the_case_schema_agrees_with_the_reader() -> TestResult {
    agree("case", "case", case)
}
