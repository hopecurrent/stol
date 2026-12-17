//! The seam of decision 0054 on Windows: a command is started in a job
//! object of its own, a file is run when it is a file, by `sh` unless its
//! name ends as Windows runs, and the program stops at Ctrl-C or
//! Ctrl-Break.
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

use process_wrap::tokio::{ChildWrapper, CommandWrap, JobObject, JobObjectChild, JobObjectHandle};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{ChildStdin, Command};

use super::SHELL;

/// The endings of a file's name that Windows runs as it is; any other file
/// is run by `sh` (decision 0054, point 5).
const RUN_AS_THEY_ARE: [&str; 3] = ["exe", "cmd", "bat"];

/// Start `command` so that everything it starts ends with it: it is the
/// first process of a job object of its own, which its [`Tree`] ends.
/// What it starts is in the job too.
pub(crate) fn start(command: Command) -> io::Result<(Child, Tree)> {
    let child = CommandWrap::from(command).wrap(JobObject).spawn()?;
    let job = (child.as_ref() as &dyn Any)
        .downcast_ref::<JobObjectChild>()
        .map(|started| started.job_handle().clone());
    match job {
        Some(job) => Ok((Child(child), Tree(Some(job)))),
        // Dropped, the command is killed: it is started with kill on drop.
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

/// Whether the file `file` can be run: on Windows, any file can be, by
/// itself or by `sh` (decision 0054, point 5).
pub(crate) fn can_run(file: &Metadata) -> bool {
    file.is_file()
}

/// How the program `program` is started, with no argument yet: a file whose
/// name ends as Windows runs, or a program found on the `PATH`, as it is;
/// any other file by `sh`, as `sh <file>`.
pub(crate) fn started(program: &str) -> Command {
    let path = Path::new(program);
    let runs_itself = path
        .extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| {
            RUN_AS_THEY_ARE
                .iter()
                .any(|runs| ending.eq_ignore_ascii_case(runs))
        });
    if path.is_file() && !runs_itself {
        let mut command = Command::new(SHELL);
        command.arg(program);
        command
    } else {
        Command::new(program)
    }
}

/// Resolves when the process is told to stop: Ctrl-C or Ctrl-Break.
///
/// A command the host runs shares the host's console, so either key reaches
/// it too. The host stops when this resolves, and a host that stops kills
/// what it was running.
pub async fn told_to_stop() {
    let broken = async {
        match tokio::signal::windows::ctrl_break() {
            Ok(mut ctrl_break) => {
                ctrl_break.recv().await;
            }
            // With no way to hear it, only Ctrl-C stops the host.
            Err(_) => std::future::pending().await,
        }
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = broken => {}
    }
}
