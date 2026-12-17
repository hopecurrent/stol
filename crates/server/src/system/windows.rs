//! The seam of decision 0054 on Windows: a command is started in a job
//! object of its own, with no console shared with this program; a file is
//! run by itself when its name ends as Windows runs, and by `sh` when it
//! does not; every argument reaches the program as it is written; and this
//! program stops at Ctrl-C, Ctrl-Break, or the console closing, the user
//! logging off or the system shutting down.
//!
//! The job object comes from `process-wrap`, since this workspace forbids
//! `unsafe` and Windows' own calls need it (decision 0054, point 6). The
//! job is not one that kills what is in it when it is closed: a command
//! that ended by itself leaves what it started in the background running,
//! as on Unix, and only a [`Tree`] dropped before then ends it.

use std::any::Any;
use std::fs::Metadata;
use std::io;
use std::path::Path;
use std::process::Output;

use process_wrap::tokio::{
    ChildWrapper, CommandWrap, CreationFlags, JobObject, JobObjectChild, JobObjectHandle,
};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{ChildStdin, Command};
use tokio::signal::windows;

use super::{SHELL, not_started, runs_shell};

/// What a command that runs a line says when no `sh` is found.
pub(super) const NO_SHELL: &str = "no `sh` is found on the PATH, and a line is run by `sh`: \
     Git for Windows has one in its `usr\\bin` folder";

/// `CREATE_NO_WINDOW`: the command is given a console of its own, with no
/// window, so Ctrl-C and Ctrl-Break typed in this program's console do not
/// reach it. The host ends it, as a process group does on Unix.
const NO_SHARED_CONSOLE: u32 = 0x0800_0000;

/// The endings of a file's name that Windows runs as it is; any other file
/// is run by `sh` (decision 0054, point 5).
const RUN_AS_THEY_ARE: [&str; 4] = ["exe", "com", "cmd", "bat"];

/// The endings of a batch file's name, which Windows runs with `cmd.exe`:
/// Rust's own quoting for `cmd.exe` passes its arguments.
const BATCH: [&str; 2] = ["cmd", "bat"];

/// Start `command` so that everything it starts ends with it: it is the
/// first process of a job object of its own, which its [`Tree`] ends, and
/// it is killed itself when its [`Child`] is dropped. What it starts is in
/// the job too.
pub(crate) fn start(mut command: Command) -> io::Result<(Child, Tree)> {
    let shell = runs_shell(&command);
    command.kill_on_drop(true);
    let child = CommandWrap::from(command)
        .wrap(CreationFlags(NO_SHARED_CONSOLE))
        .wrap(JobObject)
        .spawn()
        .map_err(|error| not_started(shell, error))?;
    let job = (child.as_ref() as &dyn Any)
        .downcast_ref::<JobObjectChild>()
        .map(|started| started.job_handle().clone());
    match job {
        Some(job) => Ok((Child(child), Tree(Some(job)))),
        // Dropped here, the command is killed: it is started with kill on
        // drop, and it is in no job that could hold anything else.
        None => Err(io::Error::other(
            "the command was not started in a job object",
        )),
    }
}

/// A command [`start`] started.
pub(crate) struct Child(Box<dyn ChildWrapper>);

impl Child {
    /// Its standard input, when it was piped and not yet taken.
    pub(crate) fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.0.stdin().take()
    }

    /// How it ended, and what it printed: ready once it has ended and its
    /// stdout and stderr are closed.
    ///
    /// The command's own process is waited for, not the whole job: a job
    /// is empty only once what the command left in the background has
    /// ended too, which is not this command's end.
    pub(crate) async fn output(mut self) -> io::Result<Output> {
        let mut stdout = self.0.stdout().take();
        let mut stderr = self.0.stderr().take();
        let (status, stdout, stderr) = tokio::try_join!(
            self.0.inner_mut().wait(),
            read_all(stdout.as_mut()),
            read_all(stderr.as_mut()),
        )?;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    }
}

/// Everything `pipe` holds until it is closed; nothing when there is none.
async fn read_all(pipe: Option<&mut (impl AsyncRead + Unpin)>) -> io::Result<Vec<u8>> {
    let mut read = Vec::new();
    if let Some(pipe) = pipe {
        pipe.read_to_end(&mut read).await?;
    }
    Ok(read)
}

/// Everything a command [`start`] started: its job object, every process
/// in it ended when this is dropped unless the command is
/// [`done`](Tree::done).
pub(crate) struct Tree(Option<JobObjectHandle>);

impl Tree {
    /// The command ended by itself: its job is let go of, and what is
    /// still in it is left alone.
    pub(crate) fn done(mut self) {
        self.0 = None;
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if let Some(job) = &self.0 {
            // A job with nothing left in it has nothing to end.
            let _ = job.terminate(1);
        }
    }
}

/// Whether the name of the file at `path` ends as one of `endings`, in
/// any case.
fn ends_as(path: &Path, endings: &[&str]) -> bool {
    path.extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| endings.iter().any(|one| ending.eq_ignore_ascii_case(one)))
}

/// Whether `program` is found in a folder of the `PATH`, as Windows finds
/// a program named with no ending.
fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|folders| {
        std::env::split_paths(&folders)
            .any(|folder| folder.join(program).with_extension("exe").is_file())
    })
}

/// Why the file at `path` cannot be run, when it cannot: a file whose name
/// does not end as Windows runs is run by `sh`, which must be found.
pub(super) fn why_file_not_run(path: &Path, _found: &Metadata) -> Option<&'static str> {
    (!ends_as(path, &RUN_AS_THEY_ARE) && !on_path(SHELL))
        .then_some("it cannot be run: it is run by `sh`, and no `sh` is found on the PATH")
}

/// `argument` quoted as a program built with Microsoft's C runtime reads
/// its command line, and as Git's `sh` reads it too: always in double
/// quotes, a double quote and the backslashes before one escaped. Rust
/// quotes only an argument with a space, a tab or nothing in it, and `sh`
/// then reads quotes, `*` and `?` in an unquoted one as its own.
fn quoted(argument: &str) -> String {
    let mut quoted = String::with_capacity(argument.len() + 2);
    quoted.push('"');
    let mut backslashes = 0;
    for character in argument.chars() {
        if character == '\\' {
            backslashes += 1;
            continue;
        }
        let escaped = if character == '"' {
            2 * backslashes + 1
        } else {
            backslashes
        };
        quoted.extend(std::iter::repeat_n('\\', escaped));
        quoted.push(character);
        backslashes = 0;
    }
    quoted.extend(std::iter::repeat_n('\\', 2 * backslashes));
    quoted.push('"');
    quoted
}

/// `program` started with `arguments`, each one [`quoted`].
fn with_quoted(program: &str, arguments: &[&str]) -> Command {
    let mut command = Command::new(program);
    for argument in arguments {
        command.raw_arg(quoted(argument));
    }
    command
}

/// The command that starts `program` with `arguments`, each one reaching
/// it as it is written: a file whose name ends as a batch file's, by
/// `cmd.exe`, as Rust quotes for it; one that ends as another Windows runs,
/// or a program found on the `PATH`, as it is; any other file by `sh`, as
/// `sh <file> <arguments>`.
pub(crate) fn program(program: &str, arguments: &[String]) -> Command {
    let path = Path::new(program);
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if ends_as(path, &BATCH) {
        let mut command = Command::new(program);
        command.args(arguments);
        command
    } else if path.is_file() && !ends_as(path, &RUN_AS_THEY_ARE) {
        with_quoted(SHELL, &[&[program], arguments.as_slice()].concat())
    } else {
        with_quoted(program, &arguments)
    }
}

/// The command that runs `line`: `sh -c <line>`.
pub(crate) fn line(line: &str) -> Command {
    with_quoted(SHELL, &["-c", line])
}

/// Resolves when one of `listen`'s events arrives; never, when it cannot
/// be listened for.
macro_rules! heard {
    ($listen:expr) => {
        async {
            match $listen {
                Ok(mut event) => {
                    event.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        }
    };
}

/// Resolves when the process is told to stop: Ctrl-C or Ctrl-Break, or
/// its console closing, the user logging off or the system shutting down,
/// the counterparts of a request to terminate.
///
/// A command the host runs has a console of its own, so none of these
/// reaches it from this program's console. The host stops when this
/// resolves, and a host that stops kills what it was running. Windows ends
/// this program a few seconds after the last three, which is time enough.
pub async fn told_to_stop() {
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = heard!(windows::ctrl_break()) => {}
        () = heard!(windows::ctrl_close()) => {}
        () = heard!(windows::ctrl_logoff()) => {}
        () = heard!(windows::ctrl_shutdown()) => {}
    }
}
