# 0057 — The journal is locked by a file beside it

Date: 2026-12-17. Decided by the owner's word of that day, that the lock beside the journal is
fine; the reason below is the writer's. Adds to decision 0054 and to plan item 38.3.

## Context

A second stol over the same journal must not start (`STOL-writer`, plan item 38.3): each line is
written at the end of the whole lines one journal read, and a second writer would write over the
first's. The lock brought in from the parked branch was the system's lock on the journal file
itself (`File::try_lock`). Its meaning differs by system. On Unix a lock binds only a program that
asks for one, so any program can still read the journal. On Windows a lock binds every program:
while a stol ran, no other program could read its journal, to back it up or to look at it
(measured 2026-12-17: os error 33, "another process has locked a portion of the file"). The same
stol behaved differently by system, which decision 0054 is written against.

## Decision

1. **The lock is on a file beside the journal**, named as the journal with `.lock` added, in the
   same folder: `dev.journal.lock` beside `dev.journal`. It is what `ls` shows a person next to
   the file it guards. It is made when there is none.
2. **The journal itself is not locked**, so a program can read it while a stol runs, on every
   system. On Windows the stol holds the journal open to write, so a program that opens it
   sharing writing with others, as `std::fs::read` and copying it do, reads it, and one that
   asks that no other program be writing it gets a sharing violation.
3. **The lock is the held file, not the file's being there.** It is the system's own lock, let go
   however the process ends, so a lock file a killed stol left behind stops no one. The lock file
   is never removed: removed while one stol held it, a second would make a new one and lock that.
4. **The lock file holds nothing.** On Windows a locked file cannot be read by another program,
   so a process ID written in it could not be read while it mattered, and after a kill it would
   name a process that is gone.
5. **The journal holds the lock**: `Journal::open` takes it before the file is read, and the
   journal holds it as long as it is open, so a stol holds it as long as it runs (amended
   2026-12-17, after the third review: the stol held it, beside a journal that took none). The
   one journal opened without it is `Journal::open_unlocked`, hidden from the documentation and
   called by no stol: the store contract's tests open a file again while the first journal over
   it is open.
6. **The lock file is found from the journal's path with links and `..` resolved**, so a relative
   path, another spelling, or a symbolic link to the journal finds the same lock. A hard link does
   not: two names of one file have two lock files, and two stols over them both start. Where the
   system cannot resolve the path, as `fs::canonicalize` cannot on some Windows volumes (RAM
   disks, some network drives), the lock file is named from the path as given (amended
   2026-12-17, after the third review). It is in the journal's own folder either way, so every
   spelling that differs only in the folders it passes through finds the same lock file; there,
   a symbolic link to the journal file itself does not. Refusing the start there would refuse a
   journal that opens, which the journal alone did not need the path resolved for.
7. **A stol with no `data` keeps its records in memory and takes no lock.**

## Consequences

- The words and the kind of the refusal are as before: "stol: another stol is running with its
  records in <path>", of kind `ResourceBusy`.
- A stol whose journal is in a folder this account cannot write to does not start, though the
  journal file there could be written: the lock file cannot be made. It says so, naming the lock
  file. With the lock on the journal itself, such a stol started.
- A lock file stays beside every journal ever opened, empty.
- On a file system whose locks do not reach every machine that mounts it, as some network ones,
  two stols on two machines are not kept apart; the lock on the journal itself was no better.
- On a file system that refuses the lock itself, a stol with `data` there does not start, and
  says the lock file cannot be locked, where before plan item 38.3 it started: an NFSv3 mount
  with no lock daemon (`ENOLCK`), and some SMB and AFP mounts (`ENOTSUP`).
- On Windows a program that opens the journal asking that no other program be writing it is
  refused while a stol runs (point 2).

## Not decided here

- Whether a journal named by two hard links should be one lock.
