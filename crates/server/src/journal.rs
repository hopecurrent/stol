//! The journal: the file of lines a stol kept its records in before decision
//! 0051, read once and carried over into the file [`store`](crate::store)
//! keeps.
//!
//! Every record a step saved or let go, and each number it handed a command,
//! is one line of JSON. A line ends with its newline, the last byte written,
//! so a tail with no newline is a write that never finished, in a step that
//! was never replied to: it is left out.
//!
//! A journal saved before a record's state, `since` and log were kept beside
//! it is not read, as before (R12).

use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use stol_engine::{Held, Store};
use stol_host::sql::Sql;
use stol_host::store::SqlStore;

use crate::store::{Records, Sqlite, in_use};

/// One line of the file: what one call to the store was handed.
#[derive(Deserialize)]
enum Line<R> {
    /// A record as a step left it, with its wake time.
    Saved(Box<Held<R>>, Option<u64>),
    /// A number handed out for a command: the next one.
    Numbered,
    /// An ID handed out for a record placed: the next one.
    Identified,
    /// **`STOL-gone`.** A record let go.
    Forgotten(String),
    /// **`STOL-arrival`.** The `Idempotency-Key` of a post handed to
    /// `step`, with the ID its record was held under (R16).
    Sent(String, String),
    /// One step's lines, written as one.
    Step(Vec<Line<R>>),
}

/// Whether the file at `path` is a journal: its first byte opens a line of
/// JSON. A database's is the `S` of `SQLite format 3`.
fn is_journal(path: &Path) -> io::Result<bool> {
    let mut first = [0];
    match File::open(path).and_then(|mut file| file.read(&mut first)) {
        Ok(read) => Ok(read == 1 && matches!(first, [b'{' | b'"'])),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// The path of `path` with `.<end>` after its name.
fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(".");
    name.push(end);
    PathBuf::from(name)
}

/// When the file at `path` is a journal, put a database that holds what it
/// held in its place, and keep the journal as it was beside it, its name
/// ending in `.before-sqlite`. Any other file, and none, is left as it is.
///
/// The database is written whole beside the journal and then given its
/// name, so a process killed at any moment leaves one or the other.
///
/// # Errors
///
/// An [`io::Error`] when a file cannot be read or written, when another stol
/// is carrying the journal over, and one of kind
/// [`io::ErrorKind::InvalidData`] naming the line when a whole line is not
/// one a stol wrote: that is damage, not a crash, and nothing is guessed
/// past it. The journal is as it was.
pub(crate) fn carry_over<R>(path: &Path) -> io::Result<()>
where
    R: Serialize + DeserializeOwned,
{
    if !is_journal(path)? {
        return Ok(());
    }
    let journal = File::open(path)?;
    journal.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => in_use(path),
        TryLockError::Error(error) => error,
    })?;
    // Looked at again now that it is locked: another stol may have carried
    // it over in between, and the file locked is then no longer this one.
    if !is_journal(path)? {
        return Ok(());
    }

    let mut bytes = fs::read(path)?;
    let whole = bytes.iter().rposition(|byte| *byte == b'\n');
    bytes.truncate(whole.map_or(0, |last| last + 1));

    let written = beside(path, "new");
    if let Err(error) = fs::remove_file(&written)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    let sql = Sqlite::open(&written).map_err(io::Error::other)?;
    let mut records = SqlStore::open(sql.clone()).map_err(io::Error::other)?;
    sql.transaction(|| replay::<R>(&bytes, &mut records))
        .map_err(io::Error::other)??;
    // Closed, so that the file is whole before it takes the name.
    drop((sql, records));

    let before = beside(path, "before-sqlite");
    fs::copy(path, &before)?;
    fs::rename(&written, path)?;
    // The name is flushed too, before anything is written under it.
    let folder = path.parent().filter(|folder| *folder != Path::new(""));
    File::open(folder.unwrap_or(Path::new(".")))?.sync_all()?;
    eprintln!(
        "stol: the records in {} are kept in a SQLite file now; the journal it was is {}",
        path.display(),
        before.display()
    );
    Ok(())
}

/// Do to `records` what each line of `bytes` says was done.
fn replay<R>(bytes: &[u8], records: &mut Records<R>) -> io::Result<()>
where
    R: Serialize + DeserializeOwned,
{
    for (number, line) in bytes.split(|byte| *byte == b'\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let line: Line<R> = serde_json::from_slice(line).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("line {}: {error}", number + 1),
            )
        })?;
        one(line, records).map_err(io::Error::other)?;
    }
    Ok(())
}

/// Do to `records` what `line` says was done.
fn one<R>(line: Line<R>, records: &mut Records<R>) -> Result<(), <Records<R> as Store<R>>::Error>
where
    R: Serialize + DeserializeOwned,
{
    match line {
        Line::Saved(held, wake) => records.save(*held, wake),
        Line::Numbered => records.number().map(|_| ()),
        Line::Identified => records.id().map(|_| ()),
        Line::Forgotten(id) => records.forget(&id),
        Line::Sent(key, held) => records.keep_sent(&key, &held),
        Line::Step(lines) => lines.into_iter().try_for_each(|line| one(line, records)),
    }
}
