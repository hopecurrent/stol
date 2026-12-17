//! `Journal`: a stol's store that survives a restart.
//!
//! The engine's [`Store`] over one append-only file. Every record a step
//! saves or lets go and each number it hands a command is one line of
//! JSON, written and flushed
//! to the disk before the step is replied to; opening the file again replays
//! it, so the stol holds after a restart what it held before, each record in
//! its state with `since`, the time it entered it, beside it, and its wake
//! time (`STOL-host`). A journal saved before `since` was kept beside the
//! record holds `entered_at` in its place: it is not read. Nor is one saved
//! before the state was kept beside the record, in a `state` beside `since`.
//!
//! The store is crash-only: there is no clean shutdown to run, and a process
//! killed at any moment leaves a file that opens again. A line ends with its
//! newline, the last byte written, so a file's tail with no newline is a
//! write that never finished, in a step that was never replied to.
//! [`Journal::open`] cuts that tail off and carries on.
//!
//! What is guaranteed of the file, on every system:
//!
//! - One journal writes it (**`STOL-writer`**): [`Journal::open`] takes
//!   the journal's lock (`Lock`), on a small file beside it, the journal's
//!   name with `.lock` added (`dev.journal.lock`), before it reads the
//!   file, and the journal holds it as long as it is open. A second
//!   journal opened over the same file, in this process or another, does
//!   not take it and does not open, so a second stol does not start. The
//!   one way past the lock is [`Journal::open_unlocked`], hidden from the
//!   documentation, which no stol calls: the store contract's tests open
//!   a file again while the first journal is open.
//! - The journal itself is not locked: a program can read it while a stol
//!   runs, to back it up or to look at it. On Windows the stol holds it
//!   open to write, so a program that opens it sharing writing with
//!   others, as copying it does, reads it, and one that asks no other
//!   program to be writing it is refused.
//! - Each line is written at the end of the file's whole lines, never
//!   where an earlier write stopped, and flushed to the disk before the
//!   store says it is written.
//! - Nothing follows the whole lines when a line is written. A write that
//!   fails is cut back to them; when that cut fails too, every later write
//!   tries the cut again first, and fails, writing nothing, until it holds.
//! - A process that ends while such a cut is pending leaves the failed
//!   write's bytes at the end of the file. Cut short of its newline, the
//!   next open removes them; whole, the line is replayed, though the step
//!   that wrote it was failed: the disk failed to say it was written, not
//!   that it was not. So does a process that ends after a cut was made
//!   and its flush failed, before a later write's flush made the file's
//!   new length durable.
//! - A file another program shortened while the stol ran, below the whole
//!   lines this journal wrote, is written no more: the write that finds it
//!   fails, writing nothing, and so does every later write of this
//!   journal, whatever the file's length is then. What the journal holds
//!   in memory is no longer what the file holds, and a line written after
//!   a shortened file's end, or after bytes put back in its place, would
//!   make a file that does not open again. Each step that writes fails;
//!   what is held is still read. The stol started again reads the file as
//!   it is then. A file another program lengthened is cut back to the
//!   whole lines, as a failed write's bytes are: the journal cannot tell
//!   the two apart.
//!
//! A step is one write ([`Keep::one_write`]): its lines are held while it
//! runs and written, with the `Idempotency-Key` of the post the step was
//! handed, as one line: a file cut anywhere in that line holds all of
//! them or none, so a record is never held without its key
//! (`STOL-arrival`). A step that fails writes nothing.
//!
//! Nothing produced is kept (**`STOL-no-produce`**): a file with a line of
//! what a step produced is not one this store writes.

use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use stol_engine::{Engine, Held, MemoryStore, Stepped, Store};
use stol_host::keep::{self, Keep, Work};
use stol_host::serve::Served;

/// One line of the file: what one call to the store was handed.
#[derive(Deserialize)]
enum Line<R> {
    /// A record as a step left it, with its wake time. Boxed, as it is the
    /// largest line by far; it is written as the record itself.
    Saved(Box<Held<R>>, Option<u64>),
    /// A number handed out for a command: the next one. A replay hands it
    /// out again, so a number is never handed out twice, across a restart
    /// too.
    Numbered,
    /// An ID handed out for a record placed: the next one. A replay hands
    /// it out again, as for [`Line::Numbered`].
    Identified,
    /// A record let go (`STOL-gone`): nothing of it is held after this
    /// line.
    Forgotten(String),
    /// **`STOL-arrival`.** A post the host handed to `step`, by its
    /// `Idempotency-Key`, with the ID its record was held under (R16).
    Sent(String, String),
    /// One step's lines, written as one: replayed in order, all of them or,
    /// when the line was cut, none.
    Step(Vec<Line<R>>),
}

/// A [`Line`] as it is written, borrowing what it carries.
#[derive(Serialize)]
enum Wrote<'a, R> {
    /// See [`Line::Saved`].
    Saved(&'a Held<R>, Option<u64>),
    /// See [`Line::Numbered`].
    Numbered,
    /// See [`Line::Identified`].
    Identified,
    /// See [`Line::Forgotten`].
    Forgotten(&'a str),
    /// See [`Line::Sent`].
    Sent(&'a str, &'a str),
    /// See [`Line::Step`]: each line as it was written.
    Step(Vec<serde_json::Value>),
}

/// The writes of one step, held until the host writes them as one line.
#[derive(Debug)]
struct Holding<R> {
    /// Each line the step wrote, in order.
    lines: Vec<serde_json::Value>,
    /// The store as it was before the step, put back when the line cannot
    /// be written: nothing is in memory that is not on the disk.
    before: MemoryStore<R>,
}

/// A stol's records, kept in one file.
///
/// The file is the store; what is in memory is a replay of it, kept so that
/// a step or a read of what is held does not read the disk. Nothing is in memory that is not
/// on the disk.
#[derive(Debug)]
pub struct Journal<R> {
    /// The file, open to read and write. It is only added to at its end and
    /// cut back to its last whole line, so it is opened to write, not to
    /// append: a file opened to append alone cannot be cut on every system.
    file: File,
    /// The length of the file's whole lines, in bytes: where the next line
    /// is written, and where a failed write is cut back to.
    len: u64,
    /// The replay of the file, each post's key the host handed to `step`
    /// among it.
    kept: MemoryStore<R>,
    /// A step's writes, while the host holds them.
    holding: Option<Holding<R>>,
    /// Whether the file was found shorter than its whole lines: from then
    /// on nothing is written ([`Journal::cut`]).
    shortened: bool,
    /// The journal's lock (`STOL-writer`), held as long as the journal is;
    /// none when it was [opened unlocked](Journal::open_unlocked).
    _lock: Option<Lock>,
}

/// **`STOL-writer`.** The lock that one journal at a time writes a file:
/// taken by [`Journal::open`] before it reads the file, and held by the
/// journal for as long as it is open, so by a stol for as long as it runs.
///
/// It is a lock on the lock file beside the journal, the journal's name
/// with `.lock` added, in the same folder: `dev.journal` is locked by
/// `dev.journal.lock`. The lock is the system's own (`File::try_lock`):
/// the open file holds it, not the file's being there, and the system
/// lets it go however the process ends. So a lock file a killed stol left
/// behind stops no one, and the lock file is never removed: removed while
/// a stol held it, a second stol would make a new one and lock that. It
/// holds nothing: on a system whose locks bind every program, nothing in a
/// locked file can be read while a stol runs, so what it said could not
/// be read when it mattered.
///
/// The journal is not locked, so a program can read it while a stol runs,
/// on every system, as the module says of Windows. A lock on the journal
/// itself would keep every other program from reading it on a system
/// whose locks bind every program, as Windows' do, and keep none on one
/// whose locks bind only a program that asks for one, as Unix's do: the
/// same stol would behave differently by system (decision 0057).
#[derive(Debug)]
struct Lock {
    /// The lock file, open and locked.
    _file: File,
}

impl Lock {
    /// Take the lock of the journal at `journal`, making the journal and
    /// its lock file when there are none.
    ///
    /// The lock file is found from the journal's path with every link and
    /// `..` resolved, so each spelling of the path, relative or not, and a
    /// symbolic link to the journal, find the same lock. Two names of one
    /// file by a hard link do not: each has its own lock file, and the lock
    /// does not hold between them.
    ///
    /// Where the system cannot resolve the path, as on some RAM disks and
    /// network drives on Windows, the lock file is named from the path as
    /// it is given. It is still in the journal's own folder, so every
    /// spelling that differs only in the folders it passes through, a
    /// link to a folder among them, finds the same lock file; a symbolic
    /// link to the journal file itself does not, there. Refusing to start
    /// there instead would refuse a journal that opens.
    ///
    /// # Errors
    ///
    /// One of kind [`io::ErrorKind::ResourceBusy`] when another stol holds
    /// the lock, in this process or another. An [`io::Error`] naming the
    /// file when the journal cannot be made, or the lock file cannot be
    /// opened, made or locked: in a folder this account cannot write to, a
    /// stol whose journal is there does not start.
    fn take(journal: &Path) -> io::Result<Self> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(journal)?;
        let mut name =
            OsString::from(fs::canonicalize(journal).unwrap_or_else(|_| journal.to_path_buf()));
        name.push(".lock");
        let path = PathBuf::from(name);
        let named = |error: io::Error| {
            io::Error::new(
                error.kind(),
                format!(
                    "the lock file of {}, {}, cannot be made or locked: {error}",
                    journal.display(),
                    path.display()
                ),
            )
        };
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(named)?;
        file.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::ResourceBusy,
                format!(
                    "another stol is running with its records in {}: stop it, or give this one \
                     another file (data, or --data)",
                    journal.display()
                ),
            ),
            TryLockError::Error(error) => named(error),
        })?;
        Ok(Self { _file: file })
    }
}

/// Why a journal whose file another program shortened writes nothing
/// more.
fn shortened() -> io::Error {
    io::Error::other(
        "the journal's file is shorter than what this stol wrote to it: another program          shortened it while the stol ran, so nothing more is written to it; stop the stol, and          start it again to read the file as it is now",
    )
}

/// Replay `line` onto `kept`, as [`Journal::open`] reads it.
fn replay<R: Clone>(line: Line<R>, kept: &mut MemoryStore<R>) {
    // The store in memory cannot fail.
    match line {
        Line::Saved(held, wake) => {
            let Ok(()) = kept.save(*held, wake);
        }
        Line::Numbered => {
            let Ok(_) = kept.number();
        }
        Line::Identified => {
            let Ok(_) = kept.id();
        }
        Line::Forgotten(id) => {
            let Ok(()) = kept.forget(&id);
        }
        Line::Sent(key, held) => kept.keep_sent(key, held),
        Line::Step(lines) => {
            for line in lines {
                replay(line, kept);
            }
        }
    }
}

impl<R> Journal<R>
where
    R: Clone + Serialize + DeserializeOwned,
{
    /// Open the store kept in the file at `path`, creating the file if there
    /// is none, and replay what it holds.
    ///
    /// A tail with no newline is a write a crash cut short: it is removed
    /// from the file, and the cut is on the disk before anything is written
    /// after it, so a kill at any point of opening leaves a file that opens
    /// again. The store opens without it. The directory the file lives in is
    /// not created.
    ///
    /// **`STOL-writer`.** The journal's lock (`Lock`) is taken first, before
    /// the file is read, and held as long as the journal is, so two
    /// journals never write one file. Each line is written at the end of
    /// the whole lines this journal read, and a second writer would write
    /// over the first's.
    ///
    /// # Errors
    ///
    /// As `Lock::take` when the lock is not taken: of kind
    /// [`io::ErrorKind::ResourceBusy`] when another journal holds it. An
    /// [`io::Error`] when the file cannot be opened, read or cut back, and
    /// one of kind [`io::ErrorKind::InvalidData`] naming the line when a
    /// whole line is not one this store wrote: that is damage, not a
    /// crash, and the store does not guess past it.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let lock = Lock::take(path.as_ref())?;
        let mut journal = Self::open_unlocked(path)?;
        journal._lock = Some(lock);
        Ok(journal)
    }

    /// Open the journal at `path` as [`Journal::open`] does, taking no lock:
    /// a second journal over the file is not refused, and two writing it
    /// would write over each other's lines.
    ///
    /// Only for the store contract's tests, which open a file again while
    /// the first journal over it is open and write through one at a time.
    /// No stol calls it.
    ///
    /// # Errors
    ///
    /// As [`Journal::open`], but for the lock.
    #[doc(hidden)]
    pub fn open_unlocked(path: impl AsRef<Path>) -> io::Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;

        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;

        let whole = bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |last| last + 1);
        if whole < bytes.len() {
            file.set_len(whole as u64)?;
            file.sync_data()?;
            bytes.truncate(whole);
        }

        let mut kept = MemoryStore::new();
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
            replay(line, &mut kept);
        }

        Ok(Self {
            file,
            len: whole as u64,
            kept,
            holding: None,
            shortened: false,
            _lock: None,
        })
    }

    /// Every record held, in the order each was first saved.
    pub fn held(&self) -> Vec<&Held<R>> {
        self.kept.iter().collect()
    }

    /// Write `line` and flush it to the disk, or, while a step's writes are
    /// held, add it to them.
    fn write(&mut self, line: &Wrote<'_, R>) -> io::Result<()> {
        if let Some(holding) = &mut self.holding {
            holding.lines.push(serde_json::to_value(line)?);
            return Ok(());
        }
        self.append(line)
    }

    /// Write `line` after the file's last whole line and flush it to the
    /// disk.
    ///
    /// The file holds nothing past its whole lines when a line is written:
    /// what a failed write left there is cut off first ([`Journal::cut`]),
    /// and while it cannot be, the write fails and nothing is written. A
    /// write that fails is cut back at once, and when that cut fails too,
    /// it is the next write's to make.
    fn append(&mut self, line: &Wrote<'_, R>) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(line)?;
        bytes.push(b'\n');

        self.cut()?;
        let written = self
            .file
            .seek(SeekFrom::Start(self.len))
            .and_then(|_| self.file.write_all(&bytes))
            .and_then(|()| self.file.sync_data());
        if let Err(error) = written {
            // When this cut fails too, the next write tries it again first.
            let _ = self.cut();
            return Err(error);
        }
        self.len += bytes.len() as u64;
        Ok(())
    }

    /// Cut the file back to its whole lines, and flush the cut to the disk,
    /// when it holds more: the bytes a failed write left past them. The
    /// cut is pending while the file is longer than its whole lines, which
    /// the file's own length says.
    ///
    /// A cut made whose flush fails leaves the file as long as its whole
    /// lines, so it is not tried again: the next write's flush makes the
    /// file's new length durable, as a flush of data does the length it
    /// needs to read it back, and the cut with it.
    ///
    /// # Errors
    ///
    /// An [`io::Error`] when the file's length cannot be read or the cut
    /// cannot be made, and one saying so when the file is shorter than
    /// its whole lines, another program having shortened it: then and from
    /// then on, as the module says.
    fn cut(&mut self) -> io::Result<()> {
        if self.shortened {
            return Err(shortened());
        }
        let on_disk = self.file.metadata()?.len();
        if on_disk < self.len {
            self.shortened = true;
            return Err(shortened());
        }
        if on_disk > self.len {
            self.file.set_len(self.len)?;
            self.file.sync_data()?;
        }
        Ok(())
    }
}

impl<R> Store<R> for Journal<R>
where
    R: Clone + Serialize + DeserializeOwned,
{
    type Error = io::Error;

    /// Write the line that an ID was handed out and flush it, then hand
    /// it out, as [`Store::number`] does.
    fn id(&mut self) -> io::Result<String> {
        self.write(&Wrote::Identified)?;
        let Ok(id) = self.kept.id();
        Ok(id)
    }

    /// Write the line that a number was handed out and flush it, then
    /// hand it out: a number whose line is not on the disk is not handed
    /// out.
    fn number(&mut self) -> io::Result<u64> {
        self.write(&Wrote::Numbered)?;
        let Ok(number) = self.kept.number();
        Ok(number)
    }

    fn commanded(&self, number: u64) -> io::Result<Option<Held<R>>> {
        let Ok(held) = self.kept.commanded(number);
        Ok(held)
    }

    fn due(&self, now: u64) -> io::Result<Vec<Held<R>>> {
        let Ok(due) = self.kept.due(now);
        Ok(due)
    }

    /// Write the record's line and flush it, then keep the record.
    fn save(&mut self, held: Held<R>, wake: Option<u64>) -> io::Result<()> {
        self.write(&Wrote::Saved(&held, wake))?;
        let Ok(()) = self.kept.save(held, wake);
        Ok(())
    }

    /// Write the line that the record is let go and flush it, then let it
    /// go.
    fn forget(&mut self, id: &str) -> io::Result<()> {
        self.write(&Wrote::Forgotten(id))?;
        let Ok(()) = self.kept.forget(id);
        Ok(())
    }

    fn next_wake(&self) -> io::Result<Option<u64>> {
        let Ok(wake) = self.kept.next_wake();
        Ok(wake)
    }
}

impl<R> Journal<R>
where
    R: Clone + Serialize + DeserializeOwned,
{
    /// Hold every line from here on, keeping what the store holds now to
    /// put back. Holding already, this changes nothing.
    fn hold(&mut self) {
        if self.holding.is_none() {
            self.holding = Some(Holding {
                lines: Vec::new(),
                before: self.kept.clone(),
            });
        }
    }

    /// Put back what the store held before [`Journal::hold`], and hold no
    /// more: nothing held is written.
    fn put_back(&mut self) {
        if let Some(Holding { before, .. }) = self.holding.take() {
            self.kept = before;
        }
    }

    /// Write the lines held, with the line that the post whose key is in
    /// `sent` was handed to `step` and held under `held` when there is one,
    /// as one [`Line::Step`], and flush it; then keep the key. Nothing held
    /// writes nothing.
    ///
    /// A line that cannot be written leaves the file as it was, and the
    /// store holds what it held before [`Journal::hold`].
    fn write_held(&mut self, sent: Option<(&str, &str)>) -> io::Result<()> {
        let (mut lines, before) = match self.holding.take() {
            Some(Holding { lines, before }) => (lines, Some(before)),
            None => (Vec::new(), None),
        };
        if let Some((key, held)) = sent {
            lines.push(serde_json::to_value(Wrote::<R>::Sent(key, held))?);
        }
        if lines.is_empty() {
            return Ok(());
        }
        if let Err(error) = self.append(&Wrote::Step(lines)) {
            if let Some(before) = before {
                self.kept = before;
            }
            return Err(error);
        }
        if let Some((key, held)) = sent {
            self.kept.keep_sent(key, held);
        }
        Ok(())
    }
}

impl<R> Keep<R> for Journal<R>
where
    R: Clone + Serialize + DeserializeOwned,
{
    fn sent(&self, key: &str) -> io::Result<Option<String>> {
        Ok(self.kept.sent(key).map(str::to_string))
    }

    /// Hold every line `work` writes, and write them, with the key, as one
    /// line (`Line::Step`). When `work` fails, or the line cannot be
    /// written, nothing is written and the store holds what it held before.
    fn one_write<E>(
        engine: &mut Engine<R, Self>,
        key: Option<&str>,
        work: impl Work<R, Self, E>,
    ) -> io::Result<Result<Stepped, E>> {
        engine.store_mut().hold();
        let stepped = work(engine);
        match &stepped {
            Ok(done) => engine.store_mut().write_held(keep::kept(key, done))?,
            Err(_) => engine.store_mut().put_back(),
        }
        Ok(stepped)
    }
}

impl<R> Served<R> for Journal<R>
where
    R: Clone + Serialize + DeserializeOwned,
{
    fn every_held(&self) -> io::Result<Vec<Held<R>>> {
        let Ok(held) = self.kept.every_held();
        Ok(held)
    }
}

#[cfg(test)]
mod tests;
