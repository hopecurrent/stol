//! The host's commands: a state's command, run so that everything it
//! starts ends with it, within its limit.
//!
//! **`STOL-verb`** / **`STOL-exit`** / **`STOL-command`.** A step returns
//! each command it started, with its number. The host finds the command for
//! its line (`found`): the threading's leaf of that
//! name, else the file `leaves/<line>` beside the weave, else the line
//! itself, run with `sh -c`. A list is the program and each argument, and
//! is never handed to a shell. A host started from a weave's file
//! checks first that each command found as a file is there and, run on
//! this machine, can be run here (`missing`): a name in no leaf and no
//! folder is not run as a line, it refuses the start. The command is
//! handed the record as JSON on its standard input, and how it ended goes
//! back to `step` by its number, with what it printed ([`Ran`]): completed
//! on status 0, failed on any other end.
//!
//! - It has a **time limit**, the leaf's `limit`, [`DEFAULT_LIMIT`] when
//!   none is written. A command still running when its limit passes is
//!   killed, and so is everything it started, with no warning: it is
//!   started so that all it starts ends with it (`system`, decision 0054).
//!   It has then failed. The limit counts until the command's stdout and
//!   stderr are closed, so a command that ends and leaves something holding
//!   them is still running.
//! - A command still running when its host stops is killed the same way.
//!   One that ends in time leaves what it started in the background alone.
//!
//! **In the weave's image** (decision 0029, points 1 and 2). When the
//! threading names an `image`, every command of the weave is run in a new
//! container of it (`Container`): the program is `docker`, found on the
//! `PATH`, and the command is
//! `docker run --rm -i --name stol-<the host's pid>-<the command's number>
//! --entrypoint "" <image>` followed by what is run without one, `sh -c
//! <line>` or the list. A name found in the `leaves/` folder is named
//! `leaves/<name>`, relative to the image's working directory, as on a
//! Worker: the image holds the file. `missing` still looks in the folder
//! beside the weave, which the image is built from, and asks only that
//! the file is there: whether this machine could run it is not asked,
//! since this machine does not run it, and the image's build, not this
//! folder, sets what its copy can be run by. A list whose first item is a
//! path names a file in the image, which is not looked for here. At the
//! limit, or when the host stops, `docker kill <name>` is run before what
//! the `docker` client started is killed, so no container is left running.
//! A `docker` that cannot be found, or an image that cannot be run, is a
//! command that failed.
//!
//! **The variables a container is handed** (decision 0031, point 4). A
//! container is handed none of the host's variables but those the
//! threading's `variables` names: each one that is set in the host's
//! environment is passed as `-e NAME`, before `--entrypoint`, and `docker`
//! takes its value from its own environment, which is the host's. No value
//! is ever an argument, where `ps` would show it. A name that is not set is
//! not passed.

use std::cell::Cell;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use stol_core::Exited;
use stol_engine::Line;
use stol_engine::construct::{Command as EngineCommand, Verb};
use stol_host::host::{self, End};
use stol_host::serve::{self, Exit, STDERR_TAIL, command_not_started, command_out_of_time};
use stol_host::threading;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::system::{self, Tree};

pub use stol_host::threading::{DEFAULT_LIMIT, Leaf, Leaves};

/// The path the file `leaves/<name>` in `folder` is run by, when it is
/// there: its path on this machine, or, run `inside` an image,
/// `leaves/<name>`, relative to the image's working directory.
fn leaf_file(folder: &Path, name: &str, inside: bool) -> Option<String> {
    let file = folder.join("leaves").join(name);
    file.is_file().then(|| {
        if inside {
            format!("leaves/{name}")
        } else {
            file.to_string_lossy().into_owned()
        }
    })
}

/// **`STOL-command`.** The state's command `line` as it is run, and its
/// limit, as [`Leaves::found`] finds it: the host's leaf of that name, else
/// the file `leaves/<name>` in `folder`, `leaves/<name>` when it is run
/// `inside` an image, else the line itself.
pub(crate) fn found(leaves: &Leaves, line: Line, folder: &Path, inside: bool) -> (Line, Duration) {
    leaves.found(line, |name| leaf_file(folder, name, inside))
}

/// **`STOL-command`.** Why each of `commands` cannot be run, one line for
/// each, as [`unfound`] finds them, run `inside` an image or not:
/// what a host's start refuses with.
pub(crate) fn missing(
    leaves: &Leaves,
    commands: &[EngineCommand],
    folder: &Path,
    inside: bool,
) -> Vec<String> {
    unfound(leaves, commands, folder, inside)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// One command that cannot be run: its state, how the state runs it, the
/// name it is looked up by, the path looked at, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// The state whose command it is.
    pub state: String,
    /// The key the state's command is written under.
    pub verb: Verb,
    /// The command's name: the line, or a list's first item.
    pub name: String,
    /// The file looked at.
    pub path: PathBuf,
    /// Why that file cannot be run.
    pub why: &'static str,
}

impl fmt::Display for Missing {
    /// `state "<state>": command "<name>": <path>: <why>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "state {:?}: command {:?}: {}: {}",
            self.state,
            self.name,
            self.path.display(),
            self.why
        )
    }
}

/// **`STOL-command`.** Each of `commands` that cannot be run where it
/// will run, found as `found` finds it, before any is started: what a
/// host's start and `stol check --host` both ask.
///
/// A command that is a name, a line or a list's first item, and that the
/// host names no command for, is the file `leaves/<name>` in `folder`:
/// only that folder is looked in (decision 0017). A list whose first item
/// is a path, a `/` or a `\` in it on every system, is that file. What is
/// asked of the file depends on where the
/// command runs:
///
/// - on this machine, with no image: a file that is not there, is not a
///   file, or this system cannot run as it will be started is one
///   [`Missing`] here. A list's file is started as it is
///   (`system::why_not_run`); a line's is run by `sh -c`, so `sh` must be
///   found too, whatever the file's name (`system::why_line_not_run`):
///   on Windows a `.cmd` file a line names needs `sh`, though Windows runs
///   it by itself when a list names it;
/// - `inside` the weave's image (decision 0029, points 1 and 2; decision
///   0055): the image is built from `folder`, so a leaf file that is not
///   there or is not a file is one [`Missing`], and whether this machine
///   could run it is not asked, on any system. A list's path names a file
///   in the image, which this machine cannot look at, and is not checked.
///
/// A command line the host runs with `sh -c`, its own or the state's, is
/// not checked.
#[must_use]
pub fn unfound(
    leaves: &Leaves,
    commands: &[EngineCommand],
    folder: &Path,
    inside: bool,
) -> Vec<Missing> {
    commands
        .iter()
        .filter_map(|command| {
            let (name, list) = match &command.line {
                Line::String(line) => (line.as_str(), false),
                Line::List(list) => (list.first()?.as_str(), true),
            };
            let path = file_of(leaves, name, list && !inside, folder)?;
            let why = if inside {
                system::why_not_there(&path)?
            } else if list {
                system::why_not_run(&path)?
            } else {
                system::why_line_not_run(&path)?
            };
            Some(Missing {
                state: command.state.clone(),
                verb: command.verb,
                name: name.to_string(),
                path,
                why,
            })
        })
        .collect()
}

/// The file the command `name` is run as, when it is one: the file in the
/// leaves folder for a name the host names no command for, or, for a
/// list's first item that is a path, that path, when `list` says to look
/// at one. A path is what `stol-host` says is one ([`threading::is_path`]),
/// a `/` or a `\` in it, on every system: this machine's system is not
/// asked (decision 0054, finding 171).
fn file_of(leaves: &Leaves, name: &str, list: bool, folder: &Path) -> Option<PathBuf> {
    let looked = Cell::new(None);
    // The folder is asked only for a name the host names no command for.
    let _ = leaves.for_line(name, |name| {
        looked.set(Some(folder.join("leaves").join(name)));
        None
    });
    looked.take().or_else(|| {
        let hosts = leaves.of(name).is_some_and(|given| given.command.is_some());
        (list && !hosts && threading::is_path(name)).then(|| PathBuf::from(name))
    })
}

/// Read one `<effect>=<command>`, as the `--run` flag gives it: the effect's
/// name is everything before the first `=`, the command line everything
/// after.
///
/// # Errors
///
/// What was expected, when either side is empty or there is no `=`.
pub fn parse(pair: &str) -> Result<(String, String), String> {
    match pair.split_once('=') {
        Some((effect, command)) if !effect.trim().is_empty() && !command.trim().is_empty() => {
            Ok((effect.trim().to_string(), command.to_string()))
        }
        _ => Err(format!("expected <effect>=<command>, got {pair:?}")),
    }
}

/// Everything a command started, and the container it runs in when there
/// is one, killed when this is dropped unless the command is
/// [`done`](Guard::done).
///
/// A command run in a container is killed first with `docker kill`, by the
/// container's name: killing the `docker` client leaves the container
/// running. Then its [`Tree`] is dropped, which kills the rest.
struct Guard(Option<Tree>, Option<String>);

impl Guard {
    /// What `tree` holds, running in the container named `container`, when
    /// there is one.
    fn of(tree: Tree, container: Option<&str>) -> Self {
        Self(Some(tree), container.map(str::to_string))
    }

    /// The command ended by itself: what it started and its container are
    /// left alone.
    fn done(mut self) {
        self.1 = None;
        if let Some(tree) = self.0.take() {
            tree.done();
        }
    }
}

impl Drop for Guard {
    /// The container is killed here; the tree, a field, is dropped after.
    fn drop(&mut self) {
        if let Some(name) = &self.1 {
            // Waited for, so the container is gone before its client is
            // killed. A container already gone, or no `docker`, is no
            // matter: there is nothing left to kill.
            let _ = std::process::Command::new(system::on_path("docker"))
                .args(["kill", name])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

/// How a command run by [`run_line`] came to its end, and what it printed.
#[derive(Debug)]
pub struct Ran {
    /// How it ended: its exit status, or, for a command that could not be
    /// started, could not be waited for, or was still running at its time
    /// limit and was killed, why not. [`Ran::exited`] reads it as
    /// [`serve::exited`] does, where such a command has no exit.
    pub exit: Result<ExitStatus, String>,
    /// What it printed on its standard output: empty when it has no exit.
    pub stdout: Vec<u8>,
    /// What it printed on its standard error: empty when it has no exit.
    pub stderr: Vec<u8>,
    /// Whether it was still running at its time limit and was killed: the
    /// host says `TimedOut` of it.
    pub timed_out: bool,
}

impl Ran {
    /// **`STOL-exit`.** How the command ended, as a way out reads it:
    /// completed on status 0, failed on any other end, and failed when it was
    /// not started or was killed at its limit.
    #[must_use]
    pub fn exited(&self) -> Exited {
        let Ok(status) = &self.exit else {
            return serve::exited(None);
        };
        let words = status.to_string();
        serve::exited(Some(exit_of(*status, &words)))
    }

    /// **`STOL-host`.** What the host writes of the command to its own
    /// standard error: the end of what the command wrote there,
    /// [`STDERR_TAIL`] bytes at most, trimmed; or why it has no exit.
    #[must_use]
    pub fn said(&self) -> String {
        match &self.exit {
            Ok(_) => {
                let from = self.stderr.len().saturating_sub(STDERR_TAIL);
                let tail = self.stderr.get(from..).unwrap_or_default();
                String::from_utf8_lossy(tail).trim().to_string()
            }
            Err(why) => why.clone(),
        }
    }

    /// How it ended, as plain things every host reads: an exit with a code
    /// is that status, one with none, as when it was killed, is said in
    /// the status's own words, and a command with no exit was not waited for, and why.
    #[must_use]
    pub fn ran(self) -> host::Ran {
        let end = match self.exit {
            Ok(status) => status
                .code()
                .map_or_else(|| End::Otherwise(status.to_string()), End::Status),
            Err(why) => End::Unwaited(why),
        };
        host::Ran {
            end,
            stdout: self.stdout,
            stderr: self.stderr,
            timed_out: self.timed_out,
        }
    }

    /// A command with no exit, for the reason `why`, that printed nothing.
    const fn none(why: String) -> Self {
        Self {
            exit: Err(why),
            stdout: Vec::new(),
            stderr: Vec::new(),
            timed_out: false,
        }
    }
}

/// `status` as an [`Exit`]: its code, or `words` for a command that ended
/// some other way, as when it was killed.
fn exit_of(status: ExitStatus, words: &str) -> Exit<'_> {
    status.code().map_or(Exit::Otherwise(words), Exit::Status)
}

/// Run `line` with `sh -c`, `stdin` on its standard input, for no longer
/// than `limit`, and say how it ended.
///
/// The command is started so that everything it starts ends with it
/// (`system`). When `limit` passes before the command is done, or this
/// future is dropped, as it is when the host stops, all of it is killed.
/// This never fails: a command that could not be started or was killed is
/// a [`Ran`] with no exit.
pub async fn run_line(line: &str, limit: Duration, stdin: Vec<u8>) -> Ran {
    run_command(system::line(line), limit, stdin, None).await
}

/// Run the program `list` names first, each item after it one argument,
/// `stdin` on its standard input, for no longer than `limit`, and say how
/// it ended, as [`run_line`] does. No shell is started: nothing in `list`
/// is split or quoted. An empty list is a command that could not be
/// started.
pub async fn run_list(list: &[String], limit: Duration, stdin: Vec<u8>) -> Ran {
    let Some((program, arguments)) = list.split_first() else {
        return Ran::none(command_not_started("the list names no program"));
    };
    run_command(system::program(program, arguments), limit, stdin, None).await
}

/// **Decision 0029, points 1 and 2.** A new container of the weave's
/// image, which one command is run in: named for this host's process and
/// the command's number, so the host can kill it by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Container {
    /// The image, as `docker run` takes it.
    image: String,
    /// The container's name: `stol-<the host's pid>-<the command's number>`.
    name: String,
    /// The variables it is handed, by name, each one set in the host's
    /// environment.
    variables: Vec<String>,
}

impl Container {
    /// The container of `image` the command numbered `number` runs in,
    /// handed those of `variables` that are set in the host's environment.
    pub(crate) fn of(image: &str, variables: &[String], number: u64) -> Self {
        Self {
            image: image.to_string(),
            name: format!("stol-{}-{number}", std::process::id()),
            variables: variables
                .iter()
                .filter(|name| std::env::var_os(name).is_some())
                .cloned()
                .collect(),
        }
    }

    /// Run `line` in this container, `stdin` on its standard input, for no
    /// longer than `limit`, and say how it ended, as [`run_line`] and
    /// [`run_list`] do: `docker run --rm -i --name <name>`, `-e <variable>`
    /// for each variable it is handed, `--entrypoint "" <image>`, then `sh -c <line>`, or the list. At the limit, or when
    /// this future is dropped, the container is killed by its name before
    /// what the `docker` client started is.
    pub(crate) async fn run(&self, line: &Line, limit: Duration, stdin: Vec<u8>) -> Ran {
        let mut command = Command::new(system::on_path("docker"));
        command.args(["run", "--rm", "-i", "--name", &self.name]);
        for variable in &self.variables {
            command.args(["-e", variable]);
        }
        command.args(["--entrypoint", "", &self.image]);
        match line {
            // The image's own `sh`, whatever system this host runs on.
            Line::String(line) => {
                command.args(["sh", "-c", line]);
            }
            Line::List(list) if list.is_empty() => {
                return Ran::none(command_not_started("the list names no program"));
            }
            Line::List(list) => {
                command.args(list);
            }
        }
        run_command(command, limit, stdin, Some(&self.name)).await
    }
}

/// Run `command`, `input` on its standard input, for no longer than
/// `limit`: the body of [`run_line`], [`run_list`] and [`Container::run`].
/// A command run in the container named `container` has it killed first.
async fn run_command(
    mut command: Command,
    limit: Duration,
    input: Vec<u8>,
    container: Option<&str>,
) -> Ran {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, tree) = match system::start(command) {
        Ok(started) => started,
        Err(error) => return Ran::none(command_not_started(&error.to_string())),
    };

    // Written while the output is read, so neither side waits on a full
    // pipe. A command that does not read its stdin is not failed for that:
    // its exit status says how it went.
    let stdin = child.take_stdin();
    let fed = async move {
        if let Some(mut stdin) = stdin {
            let _ = stdin.write_all(&input).await;
        }
    };
    let ended = async { tokio::join!(child.output(), fed).0 };
    tokio::pin!(ended);
    // Declared after the command, so dropped before it: what it started is
    // killed while the command is not yet reaped.
    let guard = Guard::of(tree, container);

    let Ok(output) = tokio::time::timeout(limit, &mut ended).await else {
        drop(guard);
        return Ran {
            timed_out: true,
            ..Ran::none(command_out_of_time(limit))
        };
    };
    guard.done();
    match output {
        Ok(output) => Ran {
            exit: Ok(output.status),
            stdout: output.stdout,
            stderr: output.stderr,
            timed_out: false,
        },
        Err(error) => Ran::none(format!("the command could not be waited for: {error}")),
    }
}
