# 0054 — The laptop keeps its records in SQLite

Date: 2026-12-14. Decided by the writer, on the owner's word that the work
is approved. Adds to decisions 0024, 0035 and 0047.

## Context

`stol --data <file>` kept its records in a journal, a file of lines that was
only ever added to. Each move wrote the whole record again, its log with it,
so the file grew with the square of a record's moves, and nothing made it
smaller. Measured 2026-12-14, one record patched back and forth between two
states over HTTP, on a busy laptop:

| moves | the journal | the time so far |
|---|---|---|
| 100 | 0.6 MB | 2 s |
| 500 | 14.7 MB | 29 s |
| 1,000 | 58 MB | 96 s |
| 2,000 | 233 MB | 298 s |

A start reads the whole file. A record's log had no bound either, in memory
or on the disk.

Two ways out were weighed.

- **Keep the journal and make it small**: at a start, write what is held to a
  temporary file, flush it and give it the name; and write a log's new entry
  in place of the record. That is a second kind of line, a compaction, a lock
  that must pass from the old file to the new, and still a file that grows
  for as long as one stol runs, which for an app is weeks, unless it is
  compacted while it runs too. All of it is ours to keep right at every kill.
- **SQLite.** `SqlStore`, the store a Worker has, already passes the one store
  contract. It asks a place for one thing, to run a statement. SQLite reuses
  the space a record's last row had, undoes a write cut short, and locks its
  file. `rusqlite`, with SQLite built in, was in the lock file for the tests.

## Decision

1. **`--data` names a SQLite file**, and the store over it is `SqlStore`.
   It moved from `stol-worker` to `stol-host`, beside the trait it keeps, as
   two places use it now. It still does no input or output itself.
2. **One stol, one file.** The file is locked while a stol runs over it. A
   second stol does not start.
3. **A step is one transaction, flushed before the reply**, as the journal's
   line was.
4. **A journal is carried over once.** A stol started over a journal writes a
   database beside it, gives that the journal's name, and keeps the journal
   as it was, its name ending in `.before-sqlite`. A kill in between leaves
   the one or the other whole. A journal with a damaged line is not carried
   over and the stol does not start, as before.
5. **A record's log keeps its last 200 entries.** The oldest goes first. A
   log whose first entry is not `Posted` is one that older entries left: no
   key says it again. With the kept end of each command's stderr at its
   default of 8 KB, a log is 1.6 MB at most.

## Consequences

- The 2,000 moves above leave a file of under 1 MB, and it stays there.
- Each move still writes its record whole, log included. The bound on the
  log is the bound on that write.
- While a stol runs, SQLite keeps a second file beside the first, its name
  ending in `-wal`. A copy made of a running stol's records takes both.
- The binary is about 1 MB larger, and a build needs a C compiler, which the
  release and the images already have.
- `stol test` reads each record's trace from its log, so a case whose record
  makes more than 200 moves sees the last 200.
- What reads a journal, `crates/server/src/journal.rs`, can be removed once
  no stol is started over one.
