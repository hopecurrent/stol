//! The seam of decision 0054 on Unix: a command leads a process group of
//! its own, a file is run when it has an execute bit, and the program stops
//! at an interrupt or a request to terminate.

use std::ffi::OsStr;
use std::fs::Metadata;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;

use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use tokio::process::{ChildStdin, Command};
use tokio::signal::unix::{SignalKind, signal};

use super::{SHELL, not_started, runs_shell};

/// What a command that is run by `sh` says when no `sh` is found: a line,
/// and a list that names `sh`, are run by it.
pub(super) const NO_SHELL: &str = "no `sh` is found on the PATH, and a line is run by `sh`";

/// Whether `program` names the shell: it is `sh`, as the seam names it to
/// run a line, and as a list's first item may.
pub(super) fn is_shell(program: &OsStr) -> bool {
    program == SHELL
}

/// Start `command` so that everything it starts ends with it: it leads a
/// process group of its own, which its [`Tree`] kills, and it is killed
/// itself when its [`Child`] is dropped.
///
/// A command run by `sh -c` starts processes of its own, and killing the
/// shell alone leaves them running. They are all in the shell's group, so
/// the group is what is killed.
pub(crate) fn start(mut command: Command) -> io::Result<(Child, Tree)> {
    let shell = runs_shell(&command);
    let child = command
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| not_started(shell, error))?;
    let tree = Tree::led_by(child.id());
    Ok((Child(child), tree))
}

/// A command [`start`] started.
pub(crate) struct Child(tokio::process::Child);

impl Child {
    /// Its standard input, when it was piped and not yet taken.
    pub(crate) fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.0.stdin.take()
    }

    /// How it ended, and what it printed: ready once it has ended and its
    /// stdout and stderr are closed.
    pub(crate) async fn output(self) -> io::Result<Output> {
        self.0.wait_with_output().await
    }
}

/// Everything a command [`start`] started: its process group, sent
/// `SIGKILL` when this is dropped unless the command is
/// [`done`](Tree::done).
pub(crate) struct Tree(Option<Pid>);

impl Tree {
    /// The group led by the process `id`. A process that has been waited
    /// for has no ID, and then there is no group to kill.
    fn led_by(id: Option<u32>) -> Self {
        // A process ID past `i32::MAX` is none this system hands out.
        Self(id.and_then(|id| i32::try_from(id).ok()).map(Pid::from_raw))
    }

    /// The command ended by itself: its group is left alone.
    pub(crate) fn done(mut self) {
        self.0 = None;
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if let Some(group) = self.0 {
            // A group with nothing left in it is already gone.
            let _ = killpg(group, Signal::SIGKILL);
        }
    }
}

/// Why the file `found` at `_path` cannot be run, when it cannot: it has
/// no execute bit.
pub(super) fn why_file_not_run(_path: &Path, found: &Metadata) -> Option<&'static str> {
    (found.permissions().mode() & 0o111 == 0).then_some("it cannot be run: it is not executable")
}

/// Whether `sh` is found as a line's command finds it: in a folder of the
/// `PATH`, or, with no `PATH`, where the system looks then, which holds
/// one.
pub(super) fn shell_found() -> bool {
    std::env::var_os("PATH").is_none_or(|folders| {
        std::env::split_paths(&folders).any(|folder| folder.join(SHELL).is_file())
    })
}

/// The program `name`, as the `PATH` this program was started with finds
/// it (decision 0029: `docker` is found on the `PATH`): the name as it is,
/// which Unix looks for in the `PATH` alone.
pub(crate) fn on_path(name: &str) -> PathBuf {
    PathBuf::from(name)
}

/// The command that starts `program`, as it is, with `arguments`.
pub(crate) fn program(program: &str, arguments: &[String]) -> Command {
    let mut command = Command::new(program);
    command.args(arguments);
    command
}

/// The command that runs `line`: `sh -c <line>`.
pub(crate) fn line(line: &str) -> Command {
    let mut command = Command::new(SHELL);
    command.arg("-c").arg(line);
    command
}

/// Resolves when the process is told to stop: an interrupt, as Ctrl-C
/// sends, or a request to terminate.
///
/// A command the host runs is in a process group of its own, so neither
/// signal reaches it by itself. The host stops when this resolves, and a
/// host that stops kills what it was running.
pub async fn told_to_stop() {
    let terminated = async {
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                terminate.recv().await;
            }
            // With no way to hear it, only the interrupt stops the host.
            Err(_) => std::future::pending().await,
        }
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = terminated => {}
    }
}
