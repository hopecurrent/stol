//! The four things of `crates/server/src/system` (decision 0054, point 2),
//! run on whichever system the tests run on, through what stol offers
//! outside: a command run as a line or a list, the commands a start
//! refuses, and the binary asked to stop.
//!
//! - **The tree.** A command is started so that everything it starts ends
//!   with it: at its limit, and when the future that runs it is dropped,
//!   all of it ends at once; when it ends by itself, what it left in the
//!   background is left alone. Its output is what it printed until its
//!   stdout and stderr closed.
//! - **A file.** A file made by the tests' one helper can be run, and is
//!   started; one that cannot be run is refused at the start.
//! - **A line** is run by `sh`, on every system.
//! - **Asked to stop**, the running program ends, cleanly.
//!
//! Each body here is the same for both systems. What only one system
//! means, a file with no execute bit, a name that ends as Windows runs, a
//! request to terminate sent to this very process, is in that system's
//! part at the end, the one place in the tests besides
//! `crates/host/tests/support/program.rs` that names a system.

#[path = "../../host/tests/support/program.rs"]
mod program;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use stol_core::Exited;
use stol_engine::Line;
use stol_engine::construct::{Command as EngineCommand, Verb};
use stol_server::command::{DEFAULT_LIMIT, Leaves, Ran, run_line, run_list, unfound};
use tokio::io::{AsyncBufReadExt, BufReader};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

/// A folder of its own in the temporary directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("stol-system-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// The path of `name` here.
    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Run `line` with `sh -c`, with nothing on its stdin, for no longer than
/// `limit`.
async fn ran(line: &str, limit: Duration) -> Ran {
    run_line(line, limit, Vec::new()).await
}

/// Wait, for a bounded time, until the file `file` holds `count` lines,
/// and read them: the IDs a command's `sh` wrote there.
async fn written(file: &Path, count: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for _ in 0..2_000 {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        lines = text.lines().map(str::to_string).collect();
        if text.ends_with('\n') && lines.len() >= count {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    lines
}

/// The command of the state `checking`, `run` with `line`.
fn checking(line: Line) -> EngineCommand {
    EngineCommand {
        state: "checking".to_string(),
        verb: Verb::Run,
        line,
    }
}

/// **`STOL-exit`** / **`STOL-host`**; decision 0054, point 2. The limit
/// ends the whole tree, not only the shell: a process the command started,
/// and one that process started, are gone too. The command here ends at
/// once and leaves a grandchild holding its stdout, so it is the
/// grandchild the host is waiting for when the limit passes.
#[tokio::test]
async fn stol_exit_limit_kills_what_the_command_started() -> TestResult {
    let scratch = Scratch::new("limit")?;
    let ids = program::word(scratch.at("ids"));
    // The shell starts a second shell in the background, which starts a
    // sleep and waits for it. Each writes its process ID.
    let line = format!(
        "sh -c 'echo $$ >>\"$1\"; sleep 30 & echo $! >>\"$1\"; wait' sh {ids} & echo $$ >>{ids}"
    );

    let running = tokio::spawn(async move { ran(&line, Duration::from_millis(400)).await.said() });
    let started = written(&scratch.at("ids"), 3).await;
    assert_eq!(started.len(), 3, "{started:?}");
    // The child and the grandchild are running before the limit passes.
    assert!(started.iter().filter(|id| program::alive(id)).count() >= 2);

    let reason = running.await?;

    assert!(reason.contains("ran out of time"), "{reason}");
    for id in started {
        assert!(program::gone(&id).await, "process {id} outlived the limit");
    }
    Ok(())
}

/// **`STOL-host`**; decision 0054, point 2. A command dropped before it is
/// done, as it is when its host stops, is ended with everything it
/// started.
#[tokio::test]
async fn stol_host_command_dropped_is_killed_with_what_it_started() -> TestResult {
    let scratch = Scratch::new("dropped")?;
    let line = format!(
        "sleep 30 & echo $! >>{}; wait",
        program::word(scratch.at("ids"))
    );

    let running = tokio::spawn(async move { ran(&line, DEFAULT_LIMIT).await });
    let started = written(&scratch.at("ids"), 1).await.concat();
    assert!(program::alive(&started), "{started:?}");
    running.abort();
    let _ = running.await;

    assert!(
        program::gone(&started).await,
        "process {started} outlived its host"
    );
    Ok(())
}

/// **`STOL-exit`**; decision 0054, point 2. A command that ends within its
/// limit is not ended, and neither is what it left running in the
/// background.
#[tokio::test]
async fn stol_exit_command_done_in_time_leaves_its_background_alone() -> TestResult {
    let scratch = Scratch::new("background")?;
    let line = format!(
        "sleep 30 >/dev/null 2>&1 & echo $! >>{}; echo done",
        program::word(scratch.at("ids"))
    );

    let done = ran(&line, Duration::from_secs(20)).await;

    assert_eq!(done.exited(), Exited::Completed);
    assert_eq!(done.stdout, b"done\n");
    let started = written(&scratch.at("ids"), 1).await.concat();
    let left = program::alive(&started);
    program::end(&started);
    assert!(left, "{started:?}");
    Ok(())
}

/// **`STOL-exit`** / **`STOL-host`**; decision 0054, point 2. A command's
/// output is what it printed until its stdout and its stderr closed: the
/// shell here ends at once, and what it left in the background writes to
/// each a moment later. It is all read, in order, and the command has
/// completed.
#[tokio::test]
async fn decision_0054_point_2_output_is_read_until_stdout_and_stderr_close() {
    let line = "{ sleep 1; echo out; } & { sleep 1; echo err >&2; } & echo now";

    let done = ran(line, Duration::from_secs(20)).await;

    assert_eq!(done.exited(), Exited::Completed);
    assert_eq!(String::from_utf8_lossy(&done.stdout), "now\nout\n");
    assert_eq!(String::from_utf8_lossy(&done.stderr), "err\n");
}

/// **`STOL-command`**; decision 0054, point 4. A line is run by `sh`: its
/// variables, its tests and its `$0` are the shell's, on every system.
#[tokio::test]
async fn decision_0054_point_4_a_line_is_run_by_sh() {
    let line = r#"a=1; [ "$a" = 1 ] && printf '%s %s' "${a}ok" "$(basename "$0")""#;

    let done = ran(line, Duration::from_secs(20)).await;

    assert_eq!(done.exited(), Exited::Completed);
    assert_eq!(String::from_utf8_lossy(&done.stdout), "1ok sh");
}

/// **`STOL-command`**; decision 0054, point 5. A file made by the tests'
/// one helper can be run: no start refuses it. Run as a list's first
/// item, it is started, handed each argument as it is and the record on
/// its standard input; run as a line, `sh` starts it.
#[tokio::test]
async fn decision_0054_point_5_a_leaf_file_is_started() -> TestResult {
    let scratch = Scratch::new("leaf")?;
    let leaf = scratch.at("leaf");
    program::program(&leaf, r#"printf '%s|' "$@"; cat"#)?;
    let path = leaf.to_string_lossy().into_owned();

    let refused = unfound(
        &Leaves::none(),
        &[checking(Line::List(vec![path.clone()]))],
        &scratch.0,
    );
    let listed = run_list(
        &[path, "a b".to_string(), "$c".to_string()],
        Duration::from_secs(20),
        b"{}".to_vec(),
    )
    .await;
    let lined = run_line(
        &program::word(&leaf),
        Duration::from_secs(20),
        b"{}".to_vec(),
    )
    .await;

    assert_eq!(refused, []);
    assert_eq!(listed.exited(), Exited::Completed, "{}", listed.said());
    assert_eq!(String::from_utf8_lossy(&listed.stdout), "a b|$c|{}");
    assert_eq!(lined.exited(), Exited::Completed, "{}", lined.said());
    assert_eq!(String::from_utf8_lossy(&lined.stdout), "|{}");
    Ok(())
}

/// **`STOL-command`**; decision 0054, point 5. A file that cannot be run
/// is refused at the start, with why: on every system, one that is not
/// there, and a folder where a file is looked for.
#[test]
fn decision_0054_point_5_a_file_that_cannot_be_run_is_refused() -> TestResult {
    let scratch = Scratch::new("unrunnable")?;
    std::fs::create_dir_all(scratch.at("leaves").join("folder"))?;
    let commands = [
        checking(Line::String("absent".to_string())),
        checking(Line::String("folder".to_string())),
    ];

    let why: Vec<&str> = unfound(&Leaves::none(), &commands, &scratch.0)
        .iter()
        .map(|missing| missing.why)
        .collect();

    assert_eq!(why, ["there is no such file", "it is not a file"]);
    Ok(())
}

/// **`STOL-host`**; decision 0054, point 2. Asked to stop as a person asks
/// it, the running program stops and exits with success: on Unix a
/// request to terminate, on Windows Ctrl-Break (`program::ask_to_stop`).
#[tokio::test]
async fn decision_0054_point_2_asked_to_stop_the_program_ends_cleanly() -> TestResult {
    let scratch = Scratch::new("stop")?;
    let weave = scratch.at("weave.json");
    std::fs::write(
        &weave,
        r#"{ "weavecode": 0.1, "start": "new", "state": { "new": { "move": [{ "go": "done" }] }, "done": {} } }"#,
    )?;
    let mut process = program::stoppable(env!("CARGO_BIN_EXE_stol"))
        .arg(&weave)
        .args(["--port", "0"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = process.stdout.take().ok_or("the process has no stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    while !lines
        .next_line()
        .await?
        .ok_or("the stol never listened")?
        .contains(" listening on ")
    {}
    assert!(process.try_wait()?.is_none());

    program::ask_to_stop(&process).await?;
    let status = tokio::time::timeout(Duration::from_secs(20), process.wait()).await??;

    assert!(status.success(), "{status}");
    Ok(())
}

/// What only Unix means.
#[cfg(unix)]
mod unix {
    use super::{Leaves, Line, Scratch, TestResult, checking, unfound};

    /// **`STOL-command`**; decision 0054, point 5. On Unix a file can be
    /// run when it has an execute bit: one with none is refused at the
    /// start, with why.
    #[test]
    fn decision_0054_point_5_a_file_with_no_execute_bit_is_refused() -> TestResult {
        let scratch = Scratch::new("no-bit")?;
        std::fs::create_dir_all(scratch.at("leaves"))?;
        std::fs::write(scratch.at("leaves").join("check"), "exit 0\n")?;

        let refused = unfound(
            &Leaves::none(),
            &[checking(Line::String("check".to_string()))],
            &scratch.0,
        );

        let why: Vec<&str> = refused.iter().map(|missing| missing.why).collect();
        assert_eq!(why, ["it cannot be run: it is not executable"]);
        Ok(())
    }

    /// **`STOL-host`**; decision 0054, point 2. On Unix the binary serves
    /// until it is told to stop, and a request to terminate is that: the
    /// future `main` waits on resolves when one arrives. The request is
    /// sent to this process, which hears it and carries on.
    #[tokio::test]
    async fn main_is_told_to_stop_by_a_request_to_terminate() -> TestResult {
        use nix::sys::signal::{Signal, kill};
        use nix::unistd::Pid;
        use stol_server::system::told_to_stop;
        use tokio::signal::unix::{SignalKind, signal};

        // Listening before anything is sent: a request to terminate that
        // nothing listens for ends the process.
        let _listening = signal(SignalKind::terminate())?;
        let stopping = tokio::spawn(told_to_stop());

        for _ in 0..1_000 {
            if stopping.is_finished() {
                break;
            }
            kill(Pid::this(), Signal::SIGTERM)?;
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }

        assert!(stopping.is_finished());
        Ok(())
    }
}

/// What only Windows means.
#[cfg(windows)]
mod windows {
    use std::time::Duration;

    use stol_core::Exited;
    use stol_server::command::run_list;

    use super::{Leaves, Line, Scratch, TestResult, checking, unfound};

    /// **`STOL-command`**; decision 0054, point 5. On Windows a file can be
    /// run when it is a file: one written with nothing given to it is not
    /// refused, and is started with `sh`.
    #[tokio::test]
    async fn decision_0054_point_5_any_file_is_run_by_sh() -> TestResult {
        let scratch = Scratch::new("any-file")?;
        std::fs::create_dir_all(scratch.at("leaves"))?;
        let check = scratch.at("leaves").join("check");
        std::fs::write(&check, "echo \"by $0\"\n")?;

        let refused = unfound(
            &Leaves::none(),
            &[checking(Line::String("check".to_string()))],
            &scratch.0,
        );
        let done = run_list(
            &[check.to_string_lossy().into_owned()],
            Duration::from_secs(20),
            Vec::new(),
        )
        .await;

        assert_eq!(refused, []);
        assert_eq!(done.exited(), Exited::Completed, "{}", done.said());
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(
            said.starts_with("by ") && said.ends_with("check\n"),
            "{said}"
        );
        Ok(())
    }

    /// **`STOL-command`**; decision 0054, point 5. On Windows a file whose
    /// name ends as Windows runs, `.cmd` here, is started as it is, not by
    /// `sh`: it is read by Windows' own command processor.
    #[tokio::test]
    async fn decision_0054_point_5_a_name_windows_runs_is_started_as_it_is() -> TestResult {
        let scratch = Scratch::new("cmd")?;
        let check = scratch.at("check.cmd");
        std::fs::write(&check, "@echo off\r\necho by cmd %1\r\n")?;

        let done = run_list(
            &[check.to_string_lossy().into_owned(), "a".to_string()],
            Duration::from_secs(20),
            Vec::new(),
        )
        .await;

        assert_eq!(done.exited(), Exited::Completed, "{}", done.said());
        assert_eq!(String::from_utf8_lossy(&done.stdout), "by cmd a\r\n");
        Ok(())
    }
}
