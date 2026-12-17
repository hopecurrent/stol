//! What differs by system, behind one seam (decision 0054): the one module
//! of this repository that names a system. Each system has a file of its
//! own, with the same items under the same signatures; no source outside
//! this module names a system.
//!
//! What the place needs, and nothing more:
//!
//! - a command started so that everything it starts ends with it
//!   (`start`): ended at once, with no warning, when its `Tree` is
//!   dropped, and left alone once it is `done`, having ended
//!   by itself;
//! - whether a file can be run (`can_run`), and how it is started
//!   (`started`);
//! - the program that runs a line (`line`): `sh`, found on the `PATH`,
//!   on every system (decision 0054, point 4);
//! - the wait until this program is asked to stop ([`told_to_stop`]).

use tokio::process::Command;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::told_to_stop;
#[cfg(unix)]
pub(crate) use unix::{Tree, can_run, start, started};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::told_to_stop;
#[cfg(windows)]
pub(crate) use windows::{Tree, can_run, start, started};

#[cfg(not(any(unix, windows)))]
compile_error!("no file of `system` is written for this system (decision 0054, point 3)");

/// The program that runs a line: `sh`, found on the `PATH`, on every
/// system (decision 0054, point 4). One that is not found is a command
/// that could not be started.
const SHELL: &str = "sh";

/// The command that runs `line`: `sh -c <line>`, with no other argument
/// yet.
pub(crate) fn line(line: &str) -> Command {
    let mut command = Command::new(SHELL);
    command.arg("-c").arg(line);
    command
}
