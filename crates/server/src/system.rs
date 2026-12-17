//! What differs by system, behind one seam (decision 0054). Outside this
//! module no source of this repository says `cfg(unix)`, `cfg(windows)` or
//! `target_os`, uses `std::os::` or `nix`, or names a signal (point 1).
//! Each system has a file of its own, with the same items under the same
//! signatures.
//!
//! What the place needs, and nothing more:
//!
//! - a command started so that everything it starts ends with it
//!   (`start`): ended at once, with no warning, when its `Tree` is
//!   dropped, and left alone once it is `done`, having ended by itself;
//! - why a file cannot be run, when it cannot (`why_not_run`), and the
//!   command that starts a program with its arguments (`program`), each
//!   argument reaching it as it is written;
//! - the command that runs a line (`line`): `sh -c <line>`, `sh` found on
//!   the `PATH` on every system (point 4);
//! - the wait until this program is asked to stop ([`told_to_stop`]).

use std::io;
use std::path::Path;

use tokio::process::Command;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::told_to_stop;
#[cfg(unix)]
use unix::{NO_SHELL, why_file_not_run};
#[cfg(unix)]
pub(crate) use unix::{Tree, line, program, start};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::told_to_stop;
#[cfg(windows)]
use windows::{NO_SHELL, why_file_not_run};
#[cfg(windows)]
pub(crate) use windows::{Tree, line, program, start};

#[cfg(not(any(unix, windows)))]
compile_error!("no file of `system` is written for this system (decision 0054, point 3)");

/// The program that runs a line: `sh`, found on the `PATH`, on every
/// system (decision 0054, point 4).
const SHELL: &str = "sh";

/// Why the file at `path` cannot be run as a command, when it cannot: it
/// is not there, it is not a file, or this system cannot run it.
pub(crate) fn why_not_run(path: &Path) -> Option<&'static str> {
    match std::fs::metadata(path) {
        Err(_) => Some("there is no such file"),
        Ok(found) if !found.is_file() => Some("it is not a file"),
        Ok(found) => why_file_not_run(path, &found),
    }
}

/// Whether `command` runs `sh`.
fn runs_shell(command: &Command) -> bool {
    command.as_std().get_program() == SHELL
}

/// `error`, the reason `command` could not be started, in words: a
/// missing `sh` is said to be missing (decision 0054, point 4).
fn not_started(shell: bool, error: io::Error) -> io::Error {
    if shell && error.kind() == io::ErrorKind::NotFound {
        io::Error::new(io::ErrorKind::NotFound, NO_SHELL)
    } else {
        error
    }
}
