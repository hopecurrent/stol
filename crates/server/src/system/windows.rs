//! The seam of decision 0054 on Windows: a command is started in a job
//! object of its own, with no console shared with this program; a file is
//! run by itself when its name ends as Windows runs, and by `sh` when it
//! does not; every argument reaches the program as it is written, quoted
//! for `sh` when `sh` is what is started ([`is_shell`]) and by Rust's own
//! rules when anything else is; and this
//! program stops at Ctrl-C, Ctrl-Break, or the console closing, the user
//! logging off or the system shutting down.
//!
//! The job object comes from `process-wrap`, since this workspace forbids
//! `unsafe` and Windows' own calls need it (decision 0054, point 6). The
//! job is not one that kills what is in it when it is closed: a command
//! that ended by itself leaves what it started in the background running,
//! as on Unix, and only a [`Tree`] dropped before then ends it.

use std::any::Any;
use std::ffi::OsStr;
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Output;

use process_wrap::tokio::{
    ChildWrapper, CommandWrap, CreationFlags, JobObject, JobObjectChild, JobObjectHandle,
};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{ChildStdin, Command};
use tokio::signal::windows;

use super::{SHELL, not_started, runs_shell};

/// What a command that is run by `sh` says when no `sh` is found: a line,
/// a list that names `sh`, and a file whose name does not end as Windows
/// runs are each run by it.
pub(super) const NO_SHELL: &str = "no `sh` is found on the PATH: a line, a list that names `sh`, \
     and a file whose name does not end as Windows runs one (`.exe`, `.com`, `.cmd`, `.bat`) \
     are each run by `sh`; Git for Windows has one in its `usr\\bin` folder";

/// `CREATE_NO_WINDOW`: the command is given a console of its own, with no
/// window, so Ctrl-C and Ctrl-Break typed in this program's console do not
/// reach it. The host ends it, as a process group does on Unix.
const NO_SHARED_CONSOLE: u32 = 0x0800_0000;

/// The endings of a file's name that Windows runs as it is; any other file
/// is run by `sh` (decision 0054, point 5).
const RUN_AS_THEY_ARE: [&str; 4] = ["exe", "com", "cmd", "bat"];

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

/// The program `name` in the first folder of the `PATH` that holds it, a
/// name with no ending looked for as an `.exe`, as Windows finds a program
/// by its name; nothing for a name that holds a folder, or that no folder
/// of the `PATH` holds.
fn found_on_path(name: &str) -> Option<PathBuf> {
    if name.contains(std::path::is_separator) {
        return None;
    }
    let file = if Path::new(name).extension().is_some() {
        PathBuf::from(name)
    } else {
        PathBuf::from(format!("{name}.exe"))
    };
    let folders = std::env::var_os("PATH")?;
    std::env::split_paths(&folders)
        .map(|folder| folder.join(&file))
        .find(|found| found.is_file())
}

/// The program `name`, as the `PATH` this program was started with finds
/// it (decision 0029: `docker` is found on the `PATH`). Windows' own way to
/// start a program by its name looks in this program's folder, `System32`
/// and the Windows folder before the `PATH`, so a `docker.exe` there would
/// be run in place of the one the `PATH` names: a name the `PATH` holds is
/// handed to Windows as the file the `PATH` finds. A name it does not hold,
/// or a path, is handed as it is.
pub(crate) fn on_path(name: &str) -> PathBuf {
    found_on_path(name).unwrap_or_else(|| PathBuf::from(name))
}

/// Whether `sh` is found on the `PATH`, as Windows finds it.
pub(super) fn shell_found() -> bool {
    found_on_path(SHELL).is_some()
}

/// Why the file at `path` cannot be run, when it cannot: a file whose name
/// does not end as Windows runs is run by `sh`, which must be found.
pub(super) fn why_file_not_run(path: &Path, _found: &Metadata) -> Option<&'static str> {
    (!ends_as(path, &RUN_AS_THEY_ARE) && !shell_found()).then_some(
        "it cannot be run: Windows does not run a file with this ending, so it is run by `sh`, \
         and no `sh` is found on the PATH",
    )
}

/// Whether `program` names the shell, the one place this file decides
/// it: a name with no folder that is `sh` or `sh.exe`, in any case, as
/// Windows finds `sh` on the `PATH`. The seam names it so to run a line,
/// and so may a list's first item, as `stol-host` writes the list of a leaf
/// with a command (`sh -c "<command> \"$@\""`). A path to a shell is a
/// program like any other.
pub(super) fn is_shell(program: &OsStr) -> bool {
    let Some(program) = program.to_str() else {
        return false;
    };
    !program.contains(std::path::is_separator)
        && [SHELL, "sh.exe"]
            .iter()
            .any(|name| program.eq_ignore_ascii_case(name))
}

/// `argument` quoted as `sh` reads its Windows command line. Git's `sh`
/// runs on the MSYS runtime, which reads `\\` as one `\` wherever it
/// stands, where Microsoft's C runtime does so only before a `"`. So the
/// argument is put in double quotes, every `\` written `\\` and every `"`
/// written `\"`. Unquoted, `sh` would read quotes, `*` and `?` in it as
/// its own.
fn for_shell(argument: &str) -> String {
    let mut quoted = String::with_capacity(argument.len() + 2);
    quoted.push('"');
    for character in argument.chars() {
        if matches!(character, '\\' | '"') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    quoted
}

/// The shell started with `arguments`, each one [quoted for it](for_shell).
fn shell(program: &str, arguments: &[&str]) -> Command {
    let mut command = Command::new(on_path(program));
    for argument in arguments {
        command.raw_arg(for_shell(argument));
    }
    command
}

/// The command that starts `program` with `arguments`, each one reaching
/// it as it is written:
///
/// - the shell ([`is_shell`]), each argument quoted as it reads them;
/// - a file whose name ends as a batch file's, by `cmd.exe`, as Rust
///   quotes for it;
/// - any other file whose name does not end as Windows runs, by `sh`, as
///   `sh <file> <arguments>`, quoted for the shell;
/// - anything else, a file Windows runs or a program found on the `PATH`
///   ([`on_path`]), as it is, its arguments quoted by Rust as Microsoft's C runtime reads
///   them. They are not quoted when they need not be, since a program that
///   reads its command line by other rules, as `cmd.exe` does, would read
///   the quotes.
pub(crate) fn program(program: &str, arguments: &[String]) -> Command {
    let path = Path::new(program);
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    if is_shell(OsStr::new(program)) {
        shell(program, &arguments)
    } else if path.is_file() && !ends_as(path, &RUN_AS_THEY_ARE) {
        shell(SHELL, &[&[program], arguments.as_slice()].concat())
    } else {
        // A batch file too: Rust quotes its arguments for `cmd.exe`.
        let mut command = Command::new(on_path(program));
        command.args(arguments);
        command
    }
}

/// The command that runs `line`: `sh -c <line>`.
pub(crate) fn line(line: &str) -> Command {
    shell(SHELL, &["-c", line])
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
