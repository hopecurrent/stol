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
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use stol_core::Exited;
use stol_engine::Line;
use stol_engine::construct::{Command as EngineCommand, Verb};
use stol_server::command::{DEFAULT_LIMIT, Leaves, Ran, run_line, run_list, unfound};
use tokio::io::{AsyncBufReadExt, BufReader};

type Failure = Box<dyn Error + Send + Sync>;
type TestResult = Result<(), Failure>;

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

/// A line that ends its own `sh` outright, `kill -9 $$`, run: what each
/// system says of how it ended is in that system's part.
async fn killed() -> Ran {
    run_line("kill -9 $$", Duration::from_secs(20), Vec::new()).await
}

/// A weave whose start, `checking`, runs `command`, written in `folder` as
/// `weave.json`: its path.
fn checker(folder: &Path, command: &Value) -> std::io::Result<PathBuf> {
    let weave = json!({
        "weavecode": 0.1,
        "start": "checking",
        "state": {
            "checking": { "run": command, "move": [{ "completed": "done" }, { "failed": "done" }] },
            "done": {}
        }
    });
    let path = folder.join("weave.json");
    std::fs::write(&path, weave.to_string())?;
    Ok(path)
}

/// The built binary, started with `args` as a user starts it, with `path`
/// as its own `PATH` when one is given, never this process's: `None` when
/// it started and listened, and was then ended; else what it said on its
/// standard error as it ended without starting.
async fn refusal(args: &[&OsStr], path: Option<&OsStr>) -> Result<Option<String>, Failure> {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_stol"));
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let mut process = command.spawn()?;
    let stdout = process.stdout.take().ok_or("the binary has no stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    let listened = tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(line) = lines.next_line().await? {
            if line.contains(" listening on ") {
                return Ok::<bool, std::io::Error>(true);
            }
        }
        Ok(false)
    })
    .await??;
    if listened {
        process.kill().await?;
        return Ok(None);
    }
    let output =
        tokio::time::timeout(Duration::from_secs(30), process.wait_with_output()).await??;
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!output.status.success(), "{}: {said}", output.status);
    Ok(Some(said))
}

/// The built binary started on the weave `weave`, on a free port, as
/// [`refusal`] starts it.
async fn refusal_of(weave: &Path, path: Option<&OsStr>) -> Result<Option<String>, Failure> {
    let args = [weave.as_os_str(), OsStr::new("--port"), OsStr::new("0")];
    refusal(&args, path).await
}

/// **`STOL-command`**; decision 0054, point 5. Started as a user starts
/// it, the built binary refuses a weave whose leaf is a folder where a file
/// is looked for, and says which and why, on every system.
#[tokio::test]
async fn stol_command_the_binary_refuses_a_folder_where_a_leaf_file_is_looked_for() -> TestResult {
    let scratch = Scratch::new("binary-folder")?;
    let looked = scratch.at("leaves").join("check");
    std::fs::create_dir_all(&looked)?;
    let weave = checker(&scratch.0, &json!("check"))?;

    let said = refusal_of(&weave, None)
        .await?
        .ok_or("the binary started")?;

    let why = format!(
        "state \"checking\": command \"check\": {}: it is not a file",
        looked.display()
    );
    assert!(said.contains(&why), "{said}");
    Ok(())
}

/// The dashboard's patience with a stol (`crates/server/src/dash.rs`,
/// `PATIENCE`).
const PATIENCE: Duration = Duration::from_secs(2);

/// `stol dash`, watching one stol on a port nothing listens on, asked for
/// that stol's record `1`: the status it answered, the `error` it gave, and
/// how long the answer took.
async fn asked_of_a_closed_port(scratch: &Scratch) -> Result<(u16, String, Duration), Failure> {
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let threading = scratch.at("away.json");
    std::fs::write(
        &threading,
        json!({ "weave": "away.json", "port": port }).to_string(),
    )?;
    let mut dash = program::stoppable(env!("CARGO_BIN_EXE_stol"))
        .arg("dash")
        .arg(&threading)
        .args(["--port", "0"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = dash.stdout.take().ok_or("dash has no stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    let url = loop {
        let line = lines.next_line().await?.ok_or("dash never listened")?;
        if let Some(url) = line.strip_prefix("dash listening on ") {
            break url.to_string();
        }
    };

    let asked = Instant::now();
    let reply = reqwest::get(format!("{url}/stols/0/records/1")).await?;
    let took = asked.elapsed();
    let status = reply.status().as_u16();
    let said: Value = reply.json().await?;

    program::ask_to_stop(&dash).await?;
    let ended = tokio::time::timeout(Duration::from_secs(20), dash.wait()).await??;
    assert!(ended.success(), "{ended}");
    let error = said["error"].as_str().ok_or("no error")?.to_string();
    Ok((status, error, took))
}

/// What names a system in Rust: an attribute or macro that asks for one,
/// and the paths of what only one system has. The wasm `target_arch` of
/// `stol-worker` is another matter (decision 0054, point 1).
const NAMES_A_SYSTEM: [&str; 7] = [
    "unix",
    "windows",
    "target_os",
    "target_family",
    "std::os::",
    "nix::",
    "process_wrap",
];

/// Each line of the Rust under `root`, a workspace, that names a system
/// where no line may: outside `crates/server/src/system.rs` and
/// `crates/server/src/system/`, test code aside (a crate's `tests/`, and a
/// `tests.rs`). A line names one when it asks `cfg` for a system, or uses
/// a path only one system has; a comment does not. Each is
/// `<file>:<line>: <the line>`, the file from `root`, with `/`.
fn named_outside_the_seam(root: &Path) -> std::io::Result<Vec<String>> {
    let mut files = Vec::new();
    let mut folders = vec![root.join("crates")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut named = Vec::new();
    for file in files {
        let from_root = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        let seam = from_root == "crates/server/src/system.rs"
            || from_root.starts_with("crates/server/src/system/");
        let test = from_root.split('/').nth(2) == Some("tests") || from_root.ends_with("/tests.rs");
        if seam || test {
            continue;
        }
        for (number, line) in std::fs::read_to_string(&file)?.lines().enumerate() {
            let code = line.trim_start();
            let asks_cfg = code.contains("cfg(") || code.contains("cfg!(");
            let names = NAMES_A_SYSTEM.iter().any(|name| {
                code.contains(name) && (asks_cfg || name.ends_with("::") || *name == "process_wrap")
            });
            if names && !code.starts_with("//") {
                named.push(format!("{from_root}:{}: {code}", number + 1));
            }
        }
    }
    Ok(named)
}

/// **Decision 0054, points 1 and 7.** No source of this workspace names a
/// system outside `crates/server/src/system`: each line that does is said,
/// with its file and its line.
#[test]
fn decision_0054_point_7_no_source_names_a_system_outside_the_seam() -> TestResult {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

    let named = named_outside_the_seam(&root)?;

    assert!(
        named.is_empty(),
        "a system is named outside `system`:\n{}",
        named.join("\n")
    );
    Ok(())
}

/// **Decision 0054, point 7.** The check above finds what it looks for: in
/// a workspace made here, a system named in a crate's source is said with
/// its file and line, and one named in the seam, in a test, or in a
/// comment is not.
#[test]
fn decision_0054_point_7_a_system_named_outside_the_seam_is_said() -> TestResult {
    let scratch = Scratch::new("named")?;
    let write = |file: &str, text: &str| -> std::io::Result<()> {
        let path = scratch.at(file);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(path, text)
    };
    write("crates/server/src/system.rs", "#[cfg(unix)]\nmod unix;\n")?;
    write(
        "crates/server/src/system/windows.rs",
        "use process_wrap::tokio::JobObject;\n",
    )?;
    write("crates/server/tests/kill.rs", "use nix::unistd::Pid;\n")?;
    write(
        "crates/server/src/main/tests.rs",
        "#[cfg(windows)]\nfn f() {}\n",
    )?;
    write(
        "crates/server/src/command.rs",
        "// `std::os::unix` is not used here.\nfn f() {}\n#[cfg(not(unix))]\nfn g() {}\n",
    )?;
    write(
        "crates/host/src/lib.rs",
        "use std::os::unix::fs::PermissionsExt;\n",
    )?;
    write(
        "crates/worker/src/lib.rs",
        "#[cfg(target_arch = \"wasm32\")]\nmod object;\n",
    )?;

    let named = named_outside_the_seam(&scratch.0)?;

    assert_eq!(
        named,
        [
            "crates/host/src/lib.rs:1: use std::os::unix::fs::PermissionsExt;",
            "crates/server/src/command.rs:3: #[cfg(not(unix))]",
        ]
    );
    Ok(())
}

/// What only Unix means.
#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;

    use serde_json::json;
    use stol_core::Exited;
    use stol_host::host::End;

    use super::{
        Leaves, Line, PATIENCE, Scratch, TestResult, asked_of_a_closed_port, checker, checking,
        killed, refusal_of, unfound,
    };

    /// **`STOL-exit`**; decision 0054, point 2. On Unix a line killed by a
    /// signal has a status with no exit code: the signal ended it, and the
    /// host is told it ended some other way, which failed.
    #[tokio::test]
    async fn stol_exit_a_line_killed_by_a_signal_has_no_code() -> TestResult {
        let ran = killed().await;

        let status = ran.exit.clone()?;
        assert_eq!(status.code(), None, "{status}");
        assert_eq!(ran.exited(), Exited::Failed);
        assert!(matches!(ran.ran().end, End::Otherwise(_)));
        Ok(())
    }

    /// Decision 0026, point 5, item 24.13. On Unix a stol's port that
    /// nothing listens on refuses the dashboard's request at once: the
    /// dashboard answers 502 and says the connection was refused, before
    /// its patience runs out.
    #[tokio::test]
    async fn dash_says_a_port_nothing_listens_on_refused() -> TestResult {
        let scratch = Scratch::new("dash-refused")?;

        let (status, error, took) = asked_of_a_closed_port(&scratch).await?;

        assert_eq!(status, 502);
        assert!(
            error.starts_with("error sending request for url"),
            "{error}"
        );
        assert!(error.contains("Connection refused"), "{error}");
        assert!(took < PATIENCE, "{took:?}");
        Ok(())
    }

    /// **`STOL-command`**; decision 0054, point 5. On Unix, started as a
    /// user starts it, the built binary refuses a weave whose leaf file has
    /// no execute bit, and says which and why.
    #[tokio::test]
    async fn stol_command_the_binary_refuses_a_leaf_with_no_execute_bit() -> TestResult {
        let scratch = Scratch::new("binary-no-bit")?;
        std::fs::create_dir_all(scratch.at("leaves"))?;
        let leaf = scratch.at("leaves").join("check");
        std::fs::write(&leaf, "#!/bin/sh\nexit 0\n")?;
        std::fs::set_permissions(&leaf, std::fs::Permissions::from_mode(0o644))?;
        let weave = checker(&scratch.0, &json!("check"))?;

        let said = refusal_of(&weave, None)
            .await?
            .ok_or("the binary started")?;

        let why = format!(
            "state \"checking\": command \"check\": {}: it cannot be run: it is not executable",
            leaf.display()
        );
        assert!(said.contains(&why), "{said}");
        Ok(())
    }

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

    use serde_json::json;
    use stol_core::Exited;
    use stol_host::host::End;
    use stol_server::command::run_list;

    use super::{
        Leaves, Line, PATIENCE, Scratch, TestResult, asked_of_a_closed_port, checker, checking,
        killed, refusal_of, unfound,
    };

    /// **`STOL-exit`**; decision 0054, point 2. Windows has no signals:
    /// Git's `sh`, ended by `kill -9`, ends with an exit code, the signal's
    /// number times 256, as its runtime says a process a signal ended. The
    /// host is told that status, which failed.
    #[tokio::test]
    async fn stol_exit_a_line_killed_by_a_signal_ends_with_the_code_sh_gives() -> TestResult {
        let ran = killed().await;

        let status = ran.exit.clone()?;
        assert_eq!(status.code(), Some(9 << 8), "{status}");
        assert_eq!(ran.exited(), Exited::Failed);
        assert_eq!(ran.ran().end, End::Status(9 << 8));
        Ok(())
    }

    /// Decision 0026, point 5, item 24.13. On Windows a port that nothing
    /// listens on is tried again when it refuses, so the dashboard's
    /// patience runs out first: it answers 502, says the request timed
    /// out, and answers no sooner than its patience.
    #[tokio::test]
    async fn dash_says_a_port_nothing_listens_on_timed_out() -> TestResult {
        let scratch = Scratch::new("dash-refused")?;

        let (status, error, took) = asked_of_a_closed_port(&scratch).await?;

        assert_eq!(status, 502);
        assert!(
            error.starts_with("error sending request for url"),
            "{error}"
        );
        assert!(error.ends_with("operation timed out"), "{error}");
        assert!(took >= PATIENCE, "{took:?}");
        Ok(())
    }

    /// **`STOL-command`**; decision 0054, points 4 and 5. On Windows a leaf
    /// file whose name does not end as Windows runs is run by `sh`. Started
    /// as a user starts it, with a `PATH` of its own that holds no `sh`,
    /// the built binary refuses such a leaf and says which and why; a
    /// `.cmd` leaf, which Windows runs, starts. With this process's `PATH`,
    /// which holds `sh`, the first starts too.
    #[tokio::test]
    async fn stol_command_the_binary_with_no_sh_refuses_a_leaf_windows_does_not_run() -> TestResult
    {
        let scratch = Scratch::new("binary-no-sh")?;
        std::fs::create_dir_all(scratch.at("leaves"))?;
        let no_sh = scratch.at("empty");
        std::fs::create_dir_all(&no_sh)?;
        let leaf = scratch.at("leaves").join("check");
        std::fs::write(&leaf, "exit 0\n")?;
        std::fs::write(scratch.at("leaves").join("check.cmd"), "@exit /b 0\r\n")?;

        let weave = checker(&scratch.0, &json!("check"))?;
        let said = refusal_of(&weave, Some(no_sh.as_os_str()))
            .await?
            .ok_or("the binary started with no sh")?;
        let why = format!(
            "state \"checking\": command \"check\": {}: it cannot be run: it is run by `sh`, \
             and no `sh` is found on the PATH",
            leaf.display()
        );
        assert!(said.contains(&why), "{said}");
        let started_with_sh = refusal_of(&weave, None).await?;

        let weave = checker(&scratch.0, &json!(["check.cmd"]))?;
        let cmd = refusal_of(&weave, Some(no_sh.as_os_str())).await?;

        assert_eq!(started_with_sh, None);
        assert_eq!(cmd, None);
        Ok(())
    }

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
