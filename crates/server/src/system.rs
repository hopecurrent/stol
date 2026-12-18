//! What differs by system, behind one seam (decision 0054). Outside this
//! module no source of this repository says `cfg(unix)`, `cfg(windows)` or
//! `target_os`, uses `std::os::` or `nix`, or names a signal (point 1).
//! Test code is not source here: the tests of these four things
//! (`crates/server/tests/system.rs`) and the tests' one helper that makes
//! a program (`crates/server/tests/support/program.rs`) each have a part for
//! each system, and the test of point 7 reads every other file. Each
//! system has a file of its own, with the same items under the same
//! signatures.
//!
//! What the place needs, and nothing more:
//!
//! - a command started so that everything it starts ends with it
//!   (`start`): ended at once, with no warning, when its `Tree` is
//!   dropped, and left alone once it is `done`, having ended by itself;
//! - why a file cannot be run, when it cannot (`why_not_run`), and the
//!   command that starts a program with its arguments (`program`), each
//!   argument reaching it as it is written; beside it, why a file a line
//!   names cannot be run by that line (`why_line_not_run`), and why there
//!   is no file at a path at all (`why_not_there`), the same on every
//!   system, for a file this machine does not run;
//! - the command that runs a line (`line`): `sh -c <line>`, `sh` found on
//!   the `PATH` on every system (point 4);
//! - the program a name is, as the `PATH` this program was started with
//!   finds it (`on_path`), on every system: Windows' own search looks in
//!   its own folders first, so a `docker` there would be run in place of
//!   the one the `PATH` names (decision 0029);
//! - the wait until this program is asked to stop ([`told_to_stop`]).

use std::fs::Metadata;
use std::io;
use std::path::Path;

use tokio::process::Command;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::told_to_stop;
#[cfg(unix)]
use unix::{NO_SHELL, is_shell, shell_found, why_file_not_run};
#[cfg(unix)]
pub(crate) use unix::{Tree, line, on_path, program, start};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::told_to_stop;
#[cfg(windows)]
use windows::{NO_SHELL, is_shell, shell_found, why_file_not_run};
#[cfg(windows)]
pub(crate) use windows::{Tree, line, on_path, program, start};

#[cfg(not(any(unix, windows)))]
compile_error!("no file of `system` is written for this system (decision 0054, point 3)");

/// The program that runs a line: `sh`, found on the `PATH`, on every
/// system (decision 0054, point 4).
const SHELL: &str = "sh";

/// The file at `path`, or why there is none: it is not there, or it is
/// not a file.
fn file_at(path: &Path) -> Result<Metadata, &'static str> {
    match std::fs::metadata(path) {
        Err(_) => Err("there is no such file"),
        Ok(found) if !found.is_file() => Err("it is not a file"),
        Ok(found) => Ok(found),
    }
}

/// Why the file at `path` cannot be run as a command on this machine, when
/// it cannot: it is not there, it is not a file, or this system cannot run
/// it.
pub(crate) fn why_not_run(path: &Path) -> Option<&'static str> {
    match file_at(path) {
        Err(why) => Some(why),
        Ok(found) => why_file_not_run(path, &found),
    }
}

/// Why the file at `path` cannot be run by a line, when it cannot: as
/// [`why_not_run`], and then because no `sh` is found. A state's command
/// written as a line, a name a leaf file is found for, is run as `sh -c
/// <file>` whatever the file's name, on every system (decision 0054, point
/// 4): `sh` starts it, so `sh` must be found, even for a file Windows would
/// run by itself.
pub(crate) fn why_line_not_run(path: &Path) -> Option<&'static str> {
    why_not_run(path).or_else(|| {
        (!shell_found()).then_some(
            "it cannot be run: a command written as a line is run by `sh`, and no `sh` is found \
             on the PATH",
        )
    })
}

/// Why there is no file at `path`, when there is none: it is not there, or
/// it is not a file. The same on every system: it asks nothing of what
/// this machine can run, for a file that is run elsewhere, as in a weave's
/// image.
pub(crate) fn why_not_there(path: &Path) -> Option<&'static str> {
    file_at(path).err()
}

/// Whether `command` runs `sh`, by the system's one rule (`is_shell`).
fn runs_shell(command: &Command) -> bool {
    is_shell(command.as_std().get_program())
}

/// `error`, the reason a command could not be started, in words: a
/// missing `sh`, when it is the `shell` that is started, is said to be
/// missing (decision 0054, point 4).
fn not_started(shell: bool, error: io::Error) -> io::Error {
    if shell && error.kind() == io::ErrorKind::NotFound {
        io::Error::new(io::ErrorKind::NotFound, NO_SHELL)
    } else {
        error
    }
}
