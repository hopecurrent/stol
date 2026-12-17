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
   = "wasm32")` in `stol-worker` is another matter and stays.
2. **The module is named for what the place needs.** It offers four things:
   - a command started so that everything it starts ends with it, ended at once when asked or
     when dropped, and left alone once it ended by itself;
   - whether a file can be run, and how it is started;
   - the program that runs a line;
   - the wait until this program is asked to stop.
3. **Each of the four is written for both systems, with one signature, and no body does
   nothing.** A system with neither file does not compile.
4. **A line is run by `sh`, found on the `PATH`, on every system.** On Windows that is the `sh`
   a person installed, Git's being the expected one. A stol that finds no `sh` says so when a
   line is first run, as a command that could not be started.
5. **A file can be run** on Unix when it has an execute bit, and is started as it is. On
   Windows it can be run when it is a file; one whose name ends as Windows runs (`.exe`, `.cmd`,
   `.bat`) is started as it is, and any other is started with `sh`.
6. **The tree of processes comes from a library** that does a process group on Unix and a job
   object on Windows, since this workspace denies `unsafe` and Windows' own calls need it. The
   `process-wrap` crate is the first read; it is taken only when it passes the spec's
   `decided-library-acceptance-criteria`.
7. **A test holds point 1**: it reads the source of the workspace and fails on a system's name
   outside `system`.
8. **The pipeline runs the tests on Windows** beside the Unix it runs, and a release carries a
   program for `x86_64-pc-windows-msvc`.

## What a host does now

Nothing changes on macOS or Linux: the same group, the same `SIGKILL`, the same signals heard.
On Windows a stol starts, runs a line with `sh`, ends a command with all it started at its
limit, and stops on Ctrl-C.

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
