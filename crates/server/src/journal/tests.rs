//! What only the journal's private parts can show: a write that fails.

use std::error::Error;
use std::fs;

use serde_json::{Value, json};

use super::*;

/// A journal over `file`, an empty file, holding `kept`, built by hand
/// rather than opened: the one place these tests build one, so a change to
/// what a journal holds is one edit here.
fn by_hand(file: File, kept: MemoryStore<Value>) -> Journal<Value> {
    Journal {
        file,
        len: 0,
        kept,
        holding: None,
        shortened: false,
        _lock: None,
    }
}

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
    let mut journal = by_hand(File::open(&path)?, MemoryStore::new());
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
    let mut journal = by_hand(File::open(&path)?, kept);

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
    let mut journal = by_hand(File::open(&path)?, MemoryStore::new());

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
    let temp = Temp::new("nothing-held");
    let path = temp.0.clone();
    let mut journal: Journal<Value> = Journal::open(&path)?;
    journal.hold();
    journal.write_held(None)?;
    // Its length, read while the journal is open: the journal's file is
    // not locked, its lock file beside it is (decision 0057).
    let empty = fs::metadata(&path)?.len();
    journal.write_held(Some(("e-1", "1")))?;
    // One journal has the file at a time (`STOL-writer`).
    drop(journal);
    let one = fs::read_to_string(&path)?;
    let opened: Journal<Value> = Journal::open(&path)?;
    let sent = opened.sent("e-1")?;
    drop(opened);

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
    let temp = Temp::new("cut-failed");
    let path = temp.0.clone();
    let mut journal: Journal<Value> = Journal::open(&path)?;
    journal.save(Held::new("r1", "s", json!({}), 0), None)?;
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

    assert!(failed.is_err());
    assert!(again.is_err());
    assert_eq!(held_then, ["r1"]);
    assert!(written.is_ok(), "{written:?}");
    assert_eq!(held_now, Some(vec!["r1".to_string(), "r2".to_string()]));
    Ok(())
}

/// A journal's file in the temporary directory, `name` its own, with the
/// lock file a journal opened by its path may make beside it (decision
/// 0057): both removed when made and when dropped.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("stol-journal-{}-{name}.jsonl", std::process::id()));
        let temp = Self(path);
        temp.remove();
        temp
    }

    fn remove(&self) {
        let _ = fs::remove_file(&self.0);
        let mut lock = self.0.as_os_str().to_owned();
        lock.push(".lock");
        let _ = fs::remove_file(lock);
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        self.remove();
    }
}

/// The IDs of the records `journal` holds, in order.
fn ids(journal: &Journal<Value>) -> Vec<String> {
    journal.held().iter().map(|held| held.id.clone()).collect()
}

/// **`STOL-host`** / **`STOL-writer`**; finding 159, a line is written at
/// the end of the whole lines a journal read. Another program shortens the
/// file while a journal holds it, emptying it or cutting it to its first
/// line, so the file ends before the lines the journal wrote. The next
/// write fails and says why in words; it writes nothing, so no `NUL` byte
/// fills the file up to where the journal's lines ended; the record is not
/// held. The journal stays refused for its life: once the file is as long
/// as it was again, a write still fails. The file opens afterwards, as it
/// was put back and as the other program left it.
#[test]
fn stol_host_journal_shortened_by_another_program_writes_nothing() -> Result<(), Box<dyn Error>> {
    for (name, lines_left) in [("emptied", 0), ("shortened", 1)] {
        let temp = Temp::new(name);
        let mut journal: Journal<Value> = Journal::open(&temp.0)?;
        journal.save(Held::new("r1", "s", json!({}), 0), None)?;
        journal.save(Held::new("r2", "s", json!({}), 0), None)?;
        let whole = fs::read(&temp.0)?;
        let left: Vec<u8> = whole
            .split_inclusive(|byte| *byte == b'\n')
            .take(lines_left)
            .flatten()
            .copied()
            .collect();
        // Another program's own handle on the file.
        OpenOptions::new()
            .write(true)
            .open(&temp.0)?
            .set_len(left.len() as u64)?;

        let written = journal.save(Held::new("r3", "s", json!({}), 0), None);
        let held = ids(&journal);
        let on_disk = fs::read(&temp.0)?;
        // The other program puts the whole lines back.
        fs::write(&temp.0, &whole)?;
        let again = journal.save(Held::new("r4", "s", json!({}), 0), None);
        drop(journal);
        let put_back = fs::read(&temp.0)?;
        let opened_put_back = Journal::<Value>::open(&temp.0).map(|journal| ids(&journal));
        fs::write(&temp.0, &left)?;
        let opened_left = Journal::<Value>::open(&temp.0).map(|journal| ids(&journal));

        let Err(error) = written else {
            return Err(format!("{name}: the write after the file was shortened succeeded").into());
        };
        let said = error.to_string();
        assert!(
            said.contains("shorter than what this stol wrote"),
            "{name}: {said}"
        );
        assert!(!held.contains(&"r3".to_string()), "{name}: {held:?}");
        assert!(!on_disk.contains(&0), "{name}: NUL bytes written");
        assert_eq!(on_disk, left, "{name}");
        assert!(again.is_err(), "{name}: written once the file was put back");
        assert_eq!(put_back, whole, "{name}");
        let both = ["r1", "r2"].map(str::to_string).to_vec();
        assert_eq!(
            opened_put_back.map_err(|error| error.to_string()),
            Ok(both),
            "{name}"
        );
        let kept: Vec<String> = ["r1"]
            .iter()
            .take(lines_left)
            .map(|id| id.to_string())
            .collect();
        assert_eq!(
            opened_left.map_err(|error| error.to_string()),
            Ok(kept),
            "{name}"
        );
    }
    Ok(())
}

/// **`STOL-host`**; finding 159. Another program adds bytes past the
/// whole lines while a journal holds the file, a stray tail with no
/// newline: the next write cuts it off first and is written where the
/// whole lines end, so the file holds each line written and nothing of
/// the tail, and opens again holding each record.
#[test]
fn stol_host_journal_longer_than_its_whole_lines_is_cut_before_the_next_line()
-> Result<(), Box<dyn Error>> {
    let temp = Temp::new("stray-tail");
    let mut journal: Journal<Value> = Journal::open(&temp.0)?;
    journal.save(Held::new("r1", "s", json!({}), 0), None)?;
    let first = fs::read(&temp.0)?;
    OpenOptions::new()
        .append(true)
        .open(&temp.0)?
        .write_all(b"a stray tail, with no newline")?;

    journal.save(Held::new("r2", "s", json!({}), 0), None)?;
    drop(journal);
    let on_disk = fs::read(&temp.0)?;
    let opened = ids(&Journal::<Value>::open(&temp.0)?);

    let mut second = serde_json::to_vec(&Wrote::Saved(&Held::new("r2", "s", json!({}), 0), None))?;
    second.push(b'\n');
    assert_eq!(on_disk, [first, second].concat());
    assert_eq!(opened, ["r1", "r2"]);
    Ok(())
}
