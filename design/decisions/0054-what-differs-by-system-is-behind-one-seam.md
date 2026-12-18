# 0054 — What differs by system is behind one seam

Date: 2026-12-17. Decided by the writer, on the owner's word of that day: the code becomes
independent of the system by refactoring, and nothing is added on the side where a refactor is
the right thing. Adds to decision 0034 (each crate holds one thing).

## Context

stol was written on macOS and is released for macOS and Linux. `crates/server` names Unix where
it runs a command: `nix` signals and `killpg`, `process_group(0)`, and the execute bit, all in
`command.rs`, and `tokio::signal::unix` in `main.rs`. On Windows the crate does not compile:
eight errors, every one in `command.rs` (run 2026-12-17, `cargo check --workspace
--all-targets`). `stol-core`, `stol-engine`, `stol-host` and `stol-tools` do no IO and compile
everywhere.

A Windows branch beside each Unix line would compile, and would leave the place speaking Unix's
words, a group and a signal, with a second body under each. Thread Flow did that, and on
Windows it builds and drops what it promises.

## Decision

1. **`crates/server/src/system` is the one module that names a system.** It has a file for
   Unix and a file for Windows. Outside it no source of this repository says `cfg(unix)`,
   `cfg(windows)` or `target_os`, uses `std::os::` or `nix`, or names a signal. `cfg(target_arch
   = "wasm32")` in `stol-worker` is another matter and stays. Test code is not source here: the
   seam's own tests (`crates/server/tests/system.rs`) and the tests' one helper that makes a
   program (`crates/server/tests/support/program.rs`) have a part for each system.
2. **The module is named for what the place needs.** It offers four things:
   - a command started so that everything it starts ends with it, ended at once when asked or
     when dropped, and left alone once it ended by itself;
   - whether a file can be run, and how it is started;
   - the program that runs a line;
   - the wait until this program is asked to stop.
3. **Each of the four is written for both systems, with one signature, and no body does
   nothing.** A system with neither file does not compile.
4. **A line is run by `sh`, found on the `PATH`, on every system.** On Windows that is the `sh`
   a person installed, Git's being the expected one. When no `sh` is found, a line that names a
   leaf file, the file `leaves/<line>` beside the weave, is refused at the start, and by `stol
   check --host`, on every system, with no `image`: it is run as `sh -c <file>`, so it could not
   be run (finding 166; amended 2026-12-17, after the third review). Any other line fails when
   it is run, as a command that could not be started, and says in words that no `sh` is found.
5. **A file can be run** on Unix when it has an execute bit, and is started as it is. On
   Windows it can be run when it is a file; one whose name ends as Windows runs (`.exe`, `.com`,
   `.cmd`, `.bat`) is started as it is, and any other is started with `sh`.
6. **The tree of processes comes from a library** that does a process group on Unix and a job
   object on Windows, since this workspace denies `unsafe` and Windows' own calls need it. The
   `process-wrap` crate is the first read; it is taken only when it passes the spec's
   `decided-library-acceptance-criteria`.
7. **A test holds point 1**: it reads the source of the workspace and fails on a system's name
   outside `system`.
8. **The pipeline runs the tests on Windows** beside the Unix it runs, and a release carries a
   program for `x86_64-pc-windows-msvc`.

## What a host does now

On macOS and Linux a command is run as before: the same group, the same `SIGKILL`, the same
signals heard, its arguments passed as they are. What changed there, with the rest of section 39
(written 2026-12-17, after review):

- The journal is written at the end of its whole lines on every system, not opened to append,
  and a write's cut back that fails is made before any later write, which fails while it cannot
  be (finding 159). A journal whose file another program shortened while the stol ran writes
  nothing more, and each step that writes fails until the stol is started again. A second stol
  over the same journal does not start: the journal holds a lock on a file beside it, the
  journal's name with `.lock` added, and the journal itself is not locked, so a program can read
  it (plan item 38.3, decision 0057).
- A command that cannot start because no `sh` is found says so in words.
- With no `sh` on the `PATH` and no `image`, a stol whose weave has a line that names a leaf
  file does not start, and `stol check --host` refuses it (point 4, finding 166). Before, it
  started, and the command failed when it ran. A stol run with `PATH=/opt/app/bin`, whose weave
  has the line `check` and a file `leaves/check`, now does not start.
- A line holding a `\` is a path or a command line, never a name, on every system and every
  place, as `/` makes one (finding 167). On Unix a file in `leaves/` whose name holds a `\` is no
  longer found for a line of that name: the line is run with `sh -c` as it is written.
- A list's first item holding a `\` is a path, as one holding a `/` is, by the same rule in
  `stol-host` (`threading::is_path`), and the system the place was built for is not asked
  (finding 171). With no `image`, the start and `stol check --host` now look for it on this
  machine, and refuse a weave whose item is not there or cannot be run, as on Windows: a list
  whose first item is `C:\x\check` now does not start on Unix, where before it started and the
  command failed when it ran. Unix itself still runs a program whose name holds no `/` by
  looking on the `PATH`, so a program on the `PATH` whose name holds a `\` is now refused at
  the start; no weave that runs on Windows could name one. With an `image`, such an item names a
  file in the image and is not looked for, as before (decision 0055, point 2).
- With an `image`, the start and `stol check --host` ask only that a leaf file is there, and no
  longer whether it has an execute bit (decision 0055).

On Windows a stol starts, runs a line with `sh`, ends a command with all it started at its
limit, and stops on Ctrl-C, Ctrl-Break, the console closing, logoff and shutdown. Each argument
handed to `sh` is put in double quotes with every `\` and `"` escaped, as the MSYS runtime that
Git's `sh` runs on reads them; a native program's arguments are passed by Rust's own rules.

That quoting assumes the `sh` first on the `PATH` reads its command line as the MSYS or Cygwin
runtime does, as Git's does. One that reads it by Microsoft's C runtime's rules, as
busybox-w32's `sh.exe` does, reads `\\` as `\` only before a `"`, so each `\` elsewhere in an
argument reaches it doubled. Two limits were measured with Git's `sh` in the third review
(2026-12-17): a carriage return inside a line's script text is dropped by Git's bash; and each
`\` and `"` in an argument is written as two characters, so an argument made of them alone fits
in half the 32,767 characters of a Windows command line.

## Not decided here

- A container's commands (`docker run`) are not changed. Whether `docker` on Windows behaves is
  not looked at.
- `./check` and `scripts/` are shell. They run under Git's `sh`; whether every step of them
  passes on Windows is plan item 39.3.
- Whether a line could be run by another shell on Windows.
- A file with a `#!` line for another program. On Unix the system reads the line, so a leaf
  written in Python runs. On Windows a file that Windows does not run by its ending is run by
  `sh` (point 5), which reads it as a shell script, whatever its `#!` says. A weave that must
  run on both systems writes such a leaf as a line, `python leaves/x`, or as a shell script.
  Read 2026-12-17 in review: a Perl file run this way did the wrong thing and ended with
  status 0.
- What Git's `sh` does to an argument that looks like a Unix path when it starts a Windows
  program: `/tmp/x` becomes the Windows path of its own `/tmp`, and `/c/x` becomes `C:/x`. It is
  `sh`'s doing, on every line it runs, and stol leaves it. `MSYS_NO_PATHCONV=1` in a weave's
  environment turns it off.

## Consequences

- `nix` leaves `crates/server`'s source, or stays only inside `system`.
- A third system is two files' worth of work, known in advance.
- The tests that make a program by writing `#!/bin/sh` and a mode need one helper (39.2).
