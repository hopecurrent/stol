//! What only the journal's private parts can show: a write that fails.

use std::error::Error;
use std::fs;

use serde_json::{Value, json};

use super::*;

/// **`STOL-host`.** A record whose line cannot be written is not kept:
/// the step fails, so a sender is
/// never replied to for a record a restart would lose. The file handle
/// here is read-only, which makes every write fail.
#[test]
fn stol_host_journal_that_cannot_write_keeps_nothing() -> Result<(), Box<dyn Error>> {
    let path = std::env::temp_dir().join(format!(
        "stol-journal-{}-cannot-write.jsonl",
        std::process::id()
    ));
    fs::write(&path, b"")?;
    let mut journal: Journal<Value> = Journal {
        file: File::open(&path)?,
        len: 0,
        kept: MemoryStore::new(),
        holding: None,
    };
    let saved = journal.save(Held::new("r1", "s", json!({}), 0), Some(5));
    let on_disk = fs::read(&path);
    fs::remove_file(&path)?;

    assert!(saved.is_err());
    assert!(journal.held().is_empty());
    assert_eq!(journal.next_wake()?, None);
    assert!(journal.due(u64::MAX)?.is_empty());
    assert!(on_disk?.is_empty());
    Ok(())
}

/// **`STOL-gone`.** A record whose letting go cannot be written is held as
/// it was: a restart would find it, so the store does not let it go.
#[test]
fn stol_gone_journal_that_cannot_write_keeps_the_record() -> Result<(), Box<dyn Error>> {
    let path = std::env::temp_dir().join(format!(
        "stol-journal-{}-cannot-forget.jsonl",
        std::process::id()
    ));
    fs::write(&path, b"")?;
    let mut kept = MemoryStore::new();
    let Ok(()) = kept.save(Held::new("r1", "s", json!({}), 0), Some(5));
    let mut journal: Journal<Value> = Journal {
        file: File::open(&path)?,
        len: 0,
        kept,
        holding: None,
    };

    let forgot = journal.forget("r1");
    fs::remove_file(&path)?;

    assert!(forgot.is_err());
    assert_eq!(journal.held().len(), 1);
    assert_eq!(journal.next_wake()?, Some(5));
    Ok(())
}

/// **`STOL-arrival`.** A step's writes held that cannot be written as one
/// line are not kept, nor is the post's key: the store holds what it
/// held before the step, and the ID it handed out is handed out again.
#[test]
fn stol_arrival_journal_that_cannot_write_a_step_keeps_none_of_it() -> Result<(), Box<dyn Error>> {
    let path = std::env::temp_dir().join(format!(
        "stol-journal-{}-cannot-write-a-step.jsonl",
        std::process::id()
    ));
    fs::write(&path, b"")?;
    let mut journal: Journal<Value> = Journal {
        file: File::open(&path)?,
        len: 0,
        kept: MemoryStore::new(),
        holding: None,
    };

    journal.hold();
    journal.hold();
    let id = journal.id()?;
    journal.number()?;
    journal.save(Held::new(id.clone(), "s", json!({}), 0), Some(5))?;
    journal.forget("r0")?;
    assert_eq!(journal.held().len(), 1);
    let written = journal.write_held(Some(("e-1", &id)));
    let on_disk = fs::read(&path);
    fs::remove_file(&path)?;

    assert!(written.is_err());
    assert!(journal.held().is_empty());
    assert_eq!(journal.sent("e-1")?, None);
    assert_eq!(journal.next_wake()?, None);
    journal.hold();
    assert_eq!(journal.id()?, id);
    assert!(on_disk?.is_empty());
    Ok(())
}

/// **`STOL-arrival`.** Nothing held, and no key, writes nothing; a
/// key alone is written on a line of its own.
#[test]
fn stol_arrival_journal_writes_nothing_for_nothing_held() -> Result<(), Box<dyn Error>> {
    let path = std::env::temp_dir().join(format!(
        "stol-journal-{}-nothing-held.jsonl",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);
    let mut journal: Journal<Value> = Journal::open(&path)?;
    journal.hold();
    journal.write_held(None)?;
    // Its length, which a journal's lock does not keep from being read.
    let empty = fs::metadata(&path)?.len();
    journal.write_held(Some(("e-1", "1")))?;
    // One journal has the file at a time (`STOL-writer`).
    drop(journal);
    let one = fs::read_to_string(&path)?;
    let opened: Journal<Value> = Journal::open(&path)?;
    let sent = opened.sent("e-1")?;
    drop(opened);
    fs::remove_file(&path)?;

    assert_eq!(empty, 0);
    assert_eq!(one, "{\"Step\":[{\"Sent\":[\"e-1\",\"1\"]}]}\n");
    assert_eq!(sent.as_deref(), Some("1"));
    Ok(())
}

/// **`STOL-host`.** A write that failed, and whose cut back failed too,
/// leaves no file that will not open. Here the failed write's bytes are a
/// whole line, longer than the next, as when they reached the disk and the
/// flush did not: the file is written past its whole lines, and the
/// journal's handle is read-only, so its write fails and so does its cut.
/// While the cut cannot be made, a later write fails and writes nothing.
/// Once it can, the next write cuts the failed one off first and is
/// written where it was: the file opens again, holding what was written,
/// and not the failed write's record.
#[test]
fn stol_host_journal_whose_cut_failed_writes_nothing_until_it_is_cut() -> Result<(), Box<dyn Error>>
{
    let path = std::env::temp_dir().join(format!(
        "stol-journal-{}-cut-failed.jsonl",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);
    let mut journal: Journal<Value> = Journal::open(&path)?;
    journal.save(Held::new("r1", "s", json!({}), 0), None)?;
    let whole = fs::read(&path).ok();
    // A read-only handle in its place, which also lets go of the file.
    journal.file = File::open(&path)?;
    let ghost = Held::new("ghost", "s", json!({ "pad": "x".repeat(200) }), 0);
    let mut left = serde_json::to_vec(&Wrote::Saved(&ghost, None))?;
    left.push(b'\n');
    OpenOptions::new()
        .append(true)
        .open(&path)?
        .write_all(&left)?;

    let failed = journal.save(Held::new("r2", "s", json!({}), 0), None);
    let again = journal.save(Held::new("r2", "s", json!({}), 0), None);
    let held_then: Vec<String> = journal.held().iter().map(|held| held.id.clone()).collect();
    journal.file = OpenOptions::new().read(true).write(true).open(&path)?;
    let written = journal.save(Held::new("r2", "s", json!({}), 0), None);
    drop(journal);
    let opened: io::Result<Journal<Value>> = Journal::open(&path);
    let held_now: Option<Vec<String>> = opened
        .as_ref()
        .ok()
        .map(|journal| journal.held().iter().map(|held| held.id.clone()).collect());
    drop(opened);
    fs::remove_file(&path)?;

    assert!(whole.is_some());
    assert!(failed.is_err());
    assert!(again.is_err());
    assert_eq!(held_then, ["r1"]);
    assert!(written.is_ok(), "{written:?}");
    assert_eq!(held_now, Some(vec!["r1".to_string(), "r2".to_string()]));
    Ok(())
}
