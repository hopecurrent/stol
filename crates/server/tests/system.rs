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
//! `crates/server/tests/support/program.rs` that names a system.

#[path = "support/program.rs"]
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
use stol_server::command::{DEFAULT_LIMIT, Leaves, Missing, Ran, run_line, run_list};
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
///
/// The limit leaves time for a slow machine to start the three and to ask,
/// with one `sh`, which are running before it passes; that they were seen
/// before it is asserted, not hoped for. The sleep runs far past the limit
/// and past the wait for its end, so it is gone only because it was ended.
#[tokio::test]
async fn stol_exit_limit_kills_what_the_command_started() -> TestResult {
    const LIMIT: Duration = Duration::from_secs(3);
    let scratch = Scratch::new("limit")?;
    let ids = program::word(scratch.at("ids"));
    // The shell starts a second shell in the background, which starts a
    // sleep and waits for it. Each writes its process ID.
    let line = format!(
        "sh -c 'echo $$ >>\"$1\"; sleep 60 & echo $! >>\"$1\"; wait' sh {ids} & echo $$ >>{ids}"
    );

    let began = Instant::now();
    let running = tokio::spawn(async move { ran(&line, LIMIT).await.said() });
    let started = written(&scratch.at("ids"), 3).await;
    let living = program::living(&started);
    let seen = began.elapsed();
    assert_eq!(started.len(), 3, "{started:?}");
    // The child and the grandchild are running before the limit passes.
    assert!(seen < LIMIT, "seen only after the limit: {seen:?}");
    assert!(living.len() >= 2, "{living:?} of {started:?}");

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

    let commands = [checking(Line::List(vec![path.clone()]))];
    let here = unfound(&Leaves::none(), &commands, &scratch.0, false);
    let inside = unfound(&Leaves::none(), &commands, &scratch.0, true);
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

    assert_eq!(here, []);
    assert_eq!(inside, []);
    assert_eq!(listed.exited(), Exited::Completed, "{}", listed.said());
    assert_eq!(String::from_utf8_lossy(&listed.stdout), "a b|$c|{}");
    assert_eq!(lined.exited(), Exited::Completed, "{}", lined.said());
    assert_eq!(String::from_utf8_lossy(&lined.stdout), "|{}");
    Ok(())
}

/// **`STOL-command`.** `command::unfound`, the one place these tests call
/// it: each of `commands` that cannot be run where it will run, `inside`
/// the weave's image or on this machine.
fn unfound(
    leaves: &Leaves,
    commands: &[EngineCommand],
    folder: &Path,
    inside: bool,
) -> Vec<Missing> {
    stol_server::command::unfound(leaves, commands, folder, inside)
}

/// **`STOL-command`**; decision 0054, point 5; decision 0029, points 1 and
/// 2. A file that cannot be run is refused at the start, with why: on
/// every system, one that is not there, and a folder where a file is
/// looked for, whether the command runs on this machine or inside the
/// weave's image. A list whose program is a path is that file on this
/// machine, and is refused when it is not there; inside the image it names
/// a file in the image, which is not looked for here.
#[test]
fn decision_0054_point_5_a_file_that_cannot_be_run_is_refused() -> TestResult {
    let scratch = Scratch::new("unrunnable")?;
    std::fs::create_dir_all(scratch.at("leaves").join("folder"))?;
    let commands = [
        checking(Line::String("absent".to_string())),
        checking(Line::String("folder".to_string())),
        checking(Line::List(vec![
            "/stol-system-test-nowhere/check".to_string(),
        ])),
    ];
    let why = |inside: bool| -> Vec<&str> {
        unfound(&Leaves::none(), &commands, &scratch.0, inside)
            .iter()
            .map(|missing| missing.why)
            .collect()
    };

    let here = why(false);
    let inside = why(true);

    assert_eq!(
        here,
        [
            "there is no such file",
            "it is not a file",
            "there is no such file"
        ]
    );
    assert_eq!(inside, ["there is no such file", "it is not a file"]);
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

/// **`STOL-writer`.** A stol started with its records in `first`, in
/// `scratch`, and, while it serves, a second started over `second`, as
/// [`refusal`] starts it: `None` when the second started too, else what it
/// said as it ended without starting. The first is then ended. Each
/// system's part gives `second` as another path to `first`'s journal that
/// only it can make.
async fn second_stol_over(
    scratch: &Scratch,
    first: &Path,
    second: &Path,
) -> Result<Option<String>, Failure> {
    let weave = scratch.at("weave.json");
    std::fs::write(
        &weave,
        r#"{ "weavecode": 0.1, "start": "new", "state": { "new": { "move": [{ "go": "done" }] }, "done": {} } }"#,
    )?;
    let mut stol = tokio::process::Command::new(env!("CARGO_BIN_EXE_stol"))
        .arg(&weave)
        .args(["--port", "0", "--data"])
        .arg(first)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = stol.stdout.take().ok_or("the first stol has no stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    while !lines
        .next_line()
        .await?
        .ok_or("the first stol never listened")?
        .contains(" listening on ")
    {}
    let args = [
        weave.as_os_str(),
        OsStr::new("--port"),
        OsStr::new("0"),
        OsStr::new("--data"),
        second.as_os_str(),
    ];
    let said = refusal(&args, None).await;
    stol.kill().await?;
    said
}

/// The threading of the weave `weave` on a free port, with `image` when
/// one is given, written in `folder`: its path.
fn threading(folder: &Path, weave: &Path, image: Option<&str>) -> std::io::Result<PathBuf> {
    let mut document = json!({ "weave": weave, "port": 0 });
    if let Some(image) = image {
        document["image"] = json!(image);
    }
    let path = folder.join("threading.json");
    std::fs::write(&path, document.to_string())?;
    Ok(path)
}

/// **`STOL-command`**; decision 0054, point 4; finding 166. A leaf file a
/// line names is run by that line, as `sh -c <file>`, whatever the file's
/// name, so `sh` must be found for it, even for a name Windows runs by
/// itself. Started as a user starts it, with a `PATH` of its own that
/// holds no `sh`, the built binary refuses a weave whose line names such a
/// leaf, `check.cmd`, and says which and why. The same file named by a
/// list is started as it is, and the weave starts; with this process's
/// `PATH`, which holds `sh`, the line starts too.
#[tokio::test]
async fn decision_0054_point_4_a_leaf_a_line_names_needs_sh() -> TestResult {
    let scratch = Scratch::new("line-leaf-no-sh")?;
    std::fs::create_dir_all(scratch.at("leaves"))?;
    let no_sh = scratch.at("empty");
    std::fs::create_dir_all(&no_sh)?;
    let leaf = scratch.at("leaves").join("check.cmd");
    program::program(&leaf, "exit 0")?;

    let weave = checker(&scratch.0, &json!("check.cmd"))?;
    let lined = refusal_of(&weave, Some(no_sh.as_os_str())).await?;
    let lined_with_sh = refusal_of(&weave, None).await?;
    let weave = checker(&scratch.0, &json!(["check.cmd"]))?;
    let listed = refusal_of(&weave, Some(no_sh.as_os_str())).await?;

    let lined = lined.ok_or("the binary started a line's leaf with no sh")?;
    let why = format!(
        "state \"checking\": command \"check.cmd\": {}: it cannot be run: a command written \
         as a line is run by `sh`, and no `sh` is found on the PATH",
        leaf.display()
    );
    assert!(lined.contains(&why), "{lined}");
    assert_eq!(lined_with_sh, None);
    assert_eq!(listed, None);
    Ok(())
}

/// A path written with `\`, as Windows writes one, to a file that is on no
/// machine.
const BACKSLASHED: &str = r"C:\stol-system-test-nowhere\check";

/// **`STOL-command`**; decision 0029, points 1 and 2, and decision 0055;
/// finding 167. A list's first item that holds `\` is a path, not a name,
/// on every system, so it is never looked up in the leaves folder: with
/// an image it names a file in the image, which is not looked for on this
/// machine, and the built binary, started as a user starts it, starts.
#[tokio::test]
async fn decision_0055_with_an_image_a_path_written_with_backslashes_is_not_looked_for()
-> TestResult {
    let scratch = Scratch::new("backslash-image")?;
    std::fs::create_dir_all(scratch.at("leaves"))?;
    let commands = [checking(Line::List(vec![BACKSLASHED.to_string()]))];
    let weave = checker(&scratch.0, &json!([BACKSLASHED, "an argument"]))?;
    let inside = threading(&scratch.0, &weave, Some("stol-test:local"))?;

    let asked = unfound(&Leaves::none(), &commands, &scratch.0, true);
    let started = refusal(&[OsStr::new("--host"), inside.as_os_str()], None).await?;

    assert_eq!(asked, []);
    assert_eq!(started, None);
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

/// The files that may name a system (decision 0054, point 1): the seam,
/// `crates/server/src/system.rs` and the folder beside it, and the two
/// test files that hold what only one system means, the tests' one helper
/// and this file. Nothing else, test code included.
fn may_name_a_system(file: &str) -> bool {
    file == "crates/server/src/system.rs"
        || file.starts_with("crates/server/src/system/")
        || file == "crates/server/tests/support/program.rs"
        || file == "crates/server/tests/system.rs"
}

/// What a `cfg`, `cfg_attr` or `cfg!` may not ask for outside the seam: a
/// system, by its family, its name, its environment or its maker.
/// `target_arch` is one too, but for the wasm of `stol-worker`.
const ASKS_FOR_A_SYSTEM: [&str; 7] = [
    "unix",
    "windows",
    "target_os",
    "target_family",
    "target_env",
    "target_vendor",
    "target_arch",
];

/// The crates that are one system's own, or that hide which one: named
/// first in a path, or in a `use` or an `extern crate`.
const CRATES_OF_A_SYSTEM: [&str; 14] = [
    "nix",
    "libc",
    "rustix",
    "windows_sys",
    "winapi",
    "windows",
    "windows_core",
    "windows_targets",
    "windows_link",
    "process_wrap",
    "signal_hook",
    "signal_hook_registry",
    "signal_hook_tokio",
    "ctrlc",
];

/// Two parts of a path, one after the other, that name what only one
/// system has: `std::os`, `std::os::unix`, `tokio::signal::unix` and
/// `tokio::signal::windows` however they are reached, and
/// `std::env::consts`, the standard library's answers for the system it
/// was built for, whichever of them is read.
const PARTS_OF_A_SYSTEM: [(&str, &str); 12] = [
    ("std", "os"),
    ("core", "os"),
    ("os", "unix"),
    ("os", "windows"),
    ("os", "linux"),
    ("os", "macos"),
    ("signal", "unix"),
    ("signal", "windows"),
    ("env", "consts"),
    ("consts", "OS"),
    ("consts", "FAMILY"),
    ("consts", "ARCH"),
];

/// The standard library's answers that differ by the system it was built
/// for, said by their own names wherever they are written, as a signal's
/// name is: a program's and a library's ending, from `std::env::consts`,
/// and the separator of a path's parts, from `std::path`. Each is caught
/// wherever it is read, as a value or to branch on: a name built from one,
/// and one compared or matched, are told apart by what is done with them
/// afterwards, which a reading of tokens cannot follow (`let windows =
/// !EXE_SUFFIX.is_empty()`), so the guard does not try.
const ANSWERS_OF_A_SYSTEM: [&str; 8] = [
    "EXE_SUFFIX",
    "EXE_EXTENSION",
    "DLL_PREFIX",
    "DLL_SUFFIX",
    "DLL_EXTENSION",
    "MAIN_SEPARATOR",
    "MAIN_SEPARATOR_STR",
    "is_separator",
];

/// What a build script reads to learn the system it builds for, in a
/// string: Cargo's `CARGO_CFG_TARGET_OS` and every other
/// `CARGO_CFG_TARGET_*`, and `CARGO_CFG_UNIX` and `CARGO_CFG_WINDOWS`.
/// Such a script may emit a `cfg` of its own, which the code then asks
/// for under a name the guard does not know: the reading is said
/// wherever it is written.
const READS_THE_SYSTEM: [&str; 3] = ["CARGO_CFG_TARGET_", "CARGO_CFG_UNIX", "CARGO_CFG_WINDOWS"];

/// The words of Rust that may stand before `::` and are not a path's part:
/// a path starts after them. `crate`, `self`, `super` and `Self` are parts.
const KEYWORDS: [&str; 34] = [
    "as", "async", "await", "box", "break", "const", "continue", "dyn", "else", "enum", "extern",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "static", "struct", "trait", "type", "unsafe", "use", "where", "while", "yield",
];

/// The names of signals, which no code outside the seam says (decision
/// 0054, point 1).
const SIGNALS: [&str; 31] = [
    "SIGHUP",
    "SIGINT",
    "SIGQUIT",
    "SIGILL",
    "SIGTRAP",
    "SIGABRT",
    "SIGIOT",
    "SIGBUS",
    "SIGFPE",
    "SIGKILL",
    "SIGUSR1",
    "SIGSEGV",
    "SIGUSR2",
    "SIGPIPE",
    "SIGALRM",
    "SIGTERM",
    "SIGSTKFLT",
    "SIGCHLD",
    "SIGCONT",
    "SIGSTOP",
    "SIGTSTP",
    "SIGTTIN",
    "SIGTTOU",
    "SIGURG",
    "SIGXCPU",
    "SIGXFSZ",
    "SIGVTALRM",
    "SIGPROF",
    "SIGWINCH",
    "SIGIO",
    "SIGSYS",
];

/// One token of Rust's source, as far as the guard reads it: a word (a
/// name or a keyword), a string's text, a number, or one mark. A comment
/// is no token, and a string's text is never read as code.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    Text(String),
    Number,
    Mark(char),
}

/// The tokens of `source`, each with the line it starts on, counted from 1.
fn tokens(source: &str) -> Vec<(Token, usize)> {
    let chars: Vec<char> = source.chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let word_start = |c: Option<char>| c.is_some_and(|c| c.is_alphabetic() || c == '_');
    let in_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    // The end of a string whose text starts at `from`, `hashes` `#` after
    // its closing `"` (none for a string that is not raw, whose `\`
    // escapes the next character).
    let string_end = |from: usize, hashes: Option<usize>| {
        let mut i = from;
        while let Some(c) = at(i) {
            match (c, hashes) {
                ('\\', None) => i += 2,
                ('"', None) => return (i, i + 1),
                ('"', Some(n)) if (1..=n).all(|k| at(i + k) == Some('#')) => return (i, i + 1 + n),
                _ => i += 1,
            }
        }
        (chars.len(), chars.len())
    };
    let mut read = Vec::new();
    let mut i = 0;
    let mut line = 1;
    while let Some(c) = at(i) {
        let start = i;
        let starts_on = line;
        match c {
            '/' if at(i + 1) == Some('/') => {
                while at(i).is_some_and(|c| c != '\n') {
                    i += 1;
                }
            }
            '/' if at(i + 1) == Some('*') => {
                let mut depth = 0;
                while i < chars.len() {
                    if at(i) == Some('/') && at(i + 1) == Some('*') {
                        depth += 1;
                        i += 2;
                    } else if at(i) == Some('*') && at(i + 1) == Some('/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
            }
            '"' => {
                let (end, after) = string_end(i + 1, None);
                read.push((Token::Text(chars[i + 1..end].iter().collect()), starts_on));
                i = after;
            }
            '\'' if at(i + 1) == Some('\\') => {
                // A character written with an escape: to its closing `'`.
                i += 3;
                while at(i).is_some_and(|c| c != '\'') {
                    i += 1;
                }
                i += 1;
                read.push((Token::Text(String::new()), starts_on));
            }
            '\'' if at(i + 2) == Some('\'') => {
                read.push((Token::Text(String::new()), starts_on));
                i += 3;
            }
            c if word_start(Some(c)) => {
                while in_word(at(i)) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let raw = matches!(word.as_str(), "r" | "br" | "cr");
                let hashes = (i..).take_while(|k| at(*k) == Some('#')).count();
                if raw && at(i + hashes) == Some('"') {
                    let (end, after) = string_end(i + hashes + 1, Some(hashes));
                    let text = chars[i + hashes + 1..end].iter().collect();
                    read.push((Token::Text(text), starts_on));
                    i = after;
                } else if matches!(word.as_str(), "b" | "c") && at(i) == Some('"') {
                    let (end, after) = string_end(i + 1, None);
                    read.push((Token::Text(chars[i + 1..end].iter().collect()), starts_on));
                    i = after;
                } else if word == "b" && at(i) == Some('\'') {
                    // A byte, as a character is read.
                    i += 1;
                    if at(i) == Some('\\') {
                        i += 1;
                    }
                    i += 1;
                    while at(i).is_some_and(|c| c != '\'') {
                        i += 1;
                    }
                    i += 1;
                    read.push((Token::Text(String::new()), starts_on));
                } else if word == "r" && at(i) == Some('#') && word_start(at(i + 1)) {
                    // A raw name, `r#name`: the name.
                    let from = i + 1;
                    i = from;
                    while in_word(at(i)) {
                        i += 1;
                    }
                    read.push((Token::Word(chars[from..i].iter().collect()), starts_on));
                } else {
                    read.push((Token::Word(word), starts_on));
                }
            }
            c if c.is_ascii_digit() => {
                while in_word(at(i)) {
                    i += 1;
                }
                read.push((Token::Number, starts_on));
            }
            c => {
                if !c.is_whitespace() {
                    read.push((Token::Mark(c), starts_on));
                }
                i += 1;
            }
        }
        line += chars[start..i.min(chars.len())]
            .iter()
            .filter(|c| **c == '\n')
            .count();
    }
    read
}

/// One part of a path, with the line it is on.
type Part = (String, usize);

/// Each path of the `use` tree that starts at `at`, after `use`, with
/// `prefix` before it: `a::{b, c::{d, e as f}}` is `a::b`, `a::c::d` and
/// `a::c::e`. `at` is left after the tree.
fn use_tree(read: &[(Token, usize)], at: &mut usize, prefix: &[Part], paths: &mut Vec<Vec<Part>>) {
    let mut path = prefix.to_vec();
    loop {
        match read.get(*at) {
            Some((Token::Mark(':'), _)) => *at += 1,
            Some((Token::Word(word), _)) if word == "as" => {
                *at += 2;
                break;
            }
            Some((Token::Word(word), line)) => {
                path.push((word.clone(), *line));
                *at += 1;
            }
            Some((Token::Mark('{'), _)) => {
                *at += 1;
                loop {
                    match read.get(*at) {
                        Some((Token::Mark('}'), _)) => {
                            *at += 1;
                            return;
                        }
                        Some((Token::Mark(','), _)) => *at += 1,
                        None => return,
                        Some(_) => {
                            let before = *at;
                            use_tree(read, at, &path, paths);
                            if *at == before {
                                *at += 1;
                            }
                        }
                    }
                }
            }
            Some((Token::Mark('*'), _)) => {
                *at += 1;
                break;
            }
            _ => break,
        }
    }
    paths.push(path);
}

/// The names of the `cfg`s `source` emits of its own, as a build script
/// does with `cargo:rustc-cfg=<name>` or `cargo::rustc-cfg=<name>`, read
/// from its strings: each name a `cfg` of the workspace may then ask for.
fn cfgs_emitted(source: &str) -> Vec<String> {
    let mut emitted = Vec::new();
    for (token, _) in tokens(source) {
        let Token::Text(text) = token else { continue };
        for (at, _) in text.match_indices("rustc-cfg=") {
            let name: String = text[at + "rustc-cfg=".len()..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                emitted.push(name);
            }
        }
    }
    emitted
}

/// The lines of `source`, the file `file` from the workspace's root, that
/// name a system: a `cfg`, `cfg_attr` or `cfg!` that asks for one, or for
/// a `cfg` of `emitted`, those a build script of the workspace emits, read
/// to its closing bracket over as many lines as it takes; `target_os` and
/// the other names of a system's parts wherever they are written, as in a
/// build script's `cfg_aliases!`; a path, written out, from `::` or not,
/// or reached through a grouped `use`, that names what only one system
/// has; a signal's name; one of the standard library's answers that differ
/// by system; and a string a build script reads the system by. A comment
/// and any other string name nothing.
fn lines_naming_a_system(file: &str, source: &str, emitted: &[String]) -> Vec<usize> {
    let read = tokens(source);
    let word = |i: usize| match read.get(i) {
        Some((Token::Word(word), _)) => Some(word.as_str()),
        _ => None,
    };
    let mark = |i: usize, c: char| matches!(read.get(i), Some((Token::Mark(m), _)) if *m == c);
    let before = |i: usize, back: usize, c: char| i.checked_sub(back).is_some_and(|k| mark(k, c));
    // Whether the word at `i` goes on a path written before it: it follows
    // `::`, and that follows a part, a name or `>` closing a generic
    // (`Vec::<u8>::new`) or `)`. A `::` after a keyword, a lifetime, `->`,
    // `=>`, any other mark, or nothing, starts a path: `::nix::x`.
    let goes_on = |i: usize| {
        i >= 3
            && mark(i - 1, ':')
            && mark(i - 2, ':')
            && match read.get(i - 3) {
                Some((Token::Word(part), _)) => {
                    !KEYWORDS.contains(&part.as_str()) && !before(i, 4, '\'')
                }
                Some((Token::Mark('>'), _)) => !before(i, 4, '-') && !before(i, 4, '='),
                Some((Token::Mark(')'), _)) => true,
                _ => false,
            }
    };
    // Whether the word at `k` asks for a system: a name a `cfg` asks by,
    // but `target_arch = "wasm32"` in `stol-worker`.
    let asks = |k: usize| {
        word(k).is_some_and(|asked| {
            ASKS_FOR_A_SYSTEM.contains(&asked)
                && !(asked == "target_arch"
                    && file.starts_with("crates/worker/")
                    && mark(k + 1, '=')
                    && matches!(read.get(k + 2), Some((Token::Text(text), _)) if text == "wasm32"))
        })
    };
    let mut named = Vec::new();
    let mut paths: Vec<(Vec<Part>, bool)> = Vec::new();
    // The last token of the `cfg` read last: one within it is said on the
    // `cfg`'s first line.
    let mut in_cfg_to = None;
    for (i, (token, line)) in read.iter().enumerate() {
        if let Token::Text(text) = token
            && READS_THE_SYSTEM.iter().any(|asked| text.contains(asked))
        {
            named.push(*line);
        }
        let Token::Word(name) = token else { continue };
        let in_cfg = in_cfg_to.is_some_and(|to| i <= to);
        if name.starts_with("target_") && asks(i) && !in_cfg {
            named.push(*line);
        }
        if ANSWERS_OF_A_SYSTEM.contains(&name.as_str()) {
            named.push(*line);
        }
        if name == "cfg" || name == "cfg_attr" {
            let open = if name == "cfg" && mark(i + 1, '!') {
                i + 2
            } else {
                i + 1
            };
            if mark(open, '(') {
                let mut depth = 0;
                let mut k = open;
                while k < read.len() {
                    if mark(k, '(') {
                        depth += 1;
                    } else if mark(k, ')') {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    } else if asks(k)
                        || word(k).is_some_and(|asked| emitted.iter().any(|own| own == asked))
                    {
                        named.push(*line);
                    }
                    k += 1;
                }
                in_cfg_to = Some(k);
            }
        }
        if SIGNALS.contains(&name.as_str()) {
            named.push(*line);
        }
        if name == "use" {
            let mut at = i + 1;
            let mut used = Vec::new();
            use_tree(&read, &mut at, &[], &mut used);
            paths.extend(used.into_iter().map(|path| (path, true)));
        }
        if name == "crate"
            && i > 0
            && word(i - 1) == Some("extern")
            && let Some(named_crate) = word(i + 1)
        {
            let line = read.get(i + 1).map_or(*line, |(_, line)| *line);
            paths.push((vec![(named_crate.to_string(), line)], true));
        }
        // A path written out, from its first part.
        if !goes_on(i) {
            let mut path = vec![(name.clone(), *line)];
            let mut k = i + 1;
            while mark(k, ':') && mark(k + 1, ':') {
                match read.get(k + 2) {
                    Some((Token::Word(part), line)) => path.push((part.clone(), *line)),
                    _ => break,
                }
                k += 3;
            }
            paths.push((path, false));
        }
    }
    for (path, used) in &paths {
        if let Some((first, line)) = path.first() {
            let one_systems = CRATES_OF_A_SYSTEM.contains(&first.as_str()) || first == "unix";
            if one_systems && (path.len() > 1 || *used) {
                named.push(*line);
            }
        }
        for pair in path.windows(2) {
            if let [(before, _), (after, line)] = pair
                && PARTS_OF_A_SYSTEM.contains(&(before.as_str(), after.as_str()))
            {
                named.push(*line);
            }
        }
    }
    named.sort_unstable();
    named.dedup();
    named
}

/// Each line of the Rust under `root`, a workspace, that names a system
/// where no line may ([`may_name_a_system`], [`lines_naming_a_system`]):
/// `<file>:<line>: <the line>`, the file from `root`, with `/`, in the
/// order of the files' names and then of their lines.
fn named_outside_the_seam(root: &Path) -> std::io::Result<Vec<String>> {
    let mut files = Vec::new();
    let mut folders = vec![root.join("crates")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                if path.file_name().is_none_or(|name| name != "target") {
                    folders.push(path);
                }
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                let from_root = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                files.push((from_root, path));
            }
        }
    }
    files.sort();
    files.retain(|(from_root, _)| !may_name_a_system(from_root));
    let mut sources = Vec::new();
    for (from_root, file) in files {
        sources.push((from_root, std::fs::read_to_string(&file)?));
    }
    let emitted: Vec<String> = sources
        .iter()
        .flat_map(|(_, source)| cfgs_emitted(source))
        .collect();
    let mut named = Vec::new();
    for (from_root, source) in &sources {
        let lines: Vec<&str> = source.lines().collect();
        for number in lines_naming_a_system(from_root, source, &emitted) {
            let line = lines.get(number - 1).map_or("", |line| line.trim());
            named.push(format!("{from_root}:{number}: {line}"));
        }
    }
    Ok(named)
}

/// **Decision 0054, points 1 and 7.** No source of this workspace names a
/// system outside `crates/server/src/system`, but the two test files that
/// hold what only one system means: each line that does is said, with its
/// file and its line.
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
/// a workspace made here, each way Rust names a system is said with its
/// file and line, in a crate's source and in its tests alike: a `cfg`, a
/// `cfg_attr` and a `cfg!`, one written over several lines; a grouped
/// `use`; a system's module of `std` or of `tokio::signal` with no `cfg`;
/// a path that starts with `::`, after a mark, a keyword, a lifetime, `->`
/// or `=>`; the crates of one system; anything of `std::env::consts`, and
/// the standard library's answers by system by their own names, read as a
/// value or to branch; a signal's name; a build script that reads the
/// system it builds for, or names a part of one in `cfg_aliases!`, and a
/// `cfg` a build script emits, wherever it is asked for. One named in the
/// seam, in the two test files that may, in a comment or a string, a path
/// that goes on after `>` or `crate`, or the wasm of `stol-worker`, is not.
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
        "use process_wrap::tokio::JobObject;\nconst S: i32 = SIGKILL;\n",
    )?;
    write(
        "crates/server/tests/system.rs",
        "#[cfg(windows)]\nmod windows {}\n",
    )?;
    write(
        "crates/server/tests/support/program.rs",
        "use std::os::unix::fs::PermissionsExt;\n",
    )?;
    write(
        "crates/worker/src/lib.rs",
        "#[cfg(target_arch = \"wasm32\")]\nmod object;\n",
    )?;
    write("crates/server/tests/kill.rs", "use nix::unistd::Pid;\n")?;
    write(
        "crates/server/src/main/tests.rs",
        "#[cfg(windows)]\nfn f() {}\n",
    )?;
    write(
        "crates/server/src/command.rs",
        concat!(
            "// `std::os::unix` is not used here, nor SIGTERM.\n",
            "/* a comment: cfg(unix), /* within: nix::unistd */ libc::kill */\n",
            "const SAID: &str = \"signal: 9 (SIGKILL) cfg(windows) std::os::unix\";\n",
            "const RAW: &str = r#\"tokio::signal::unix and \"cfg(unix)\"\"#;\n",
            "const QUOTE: char = '\"';\n",
            "const DESIGN_LOOP: &str = \"x\";\n",
            "fn f<'a>(x: &'a str) -> &'a str { x }\n",
            "#[cfg(test)]\n",
            "fn g() {}\n",
            "#[cfg_attr(unix, path = \"u.rs\")]\n",
            "mod h;\n",
            "#[cfg(any(\n",
            "    target_os = \"linux\",\n",
            "    target_os = \"macos\"\n",
            "))]\n",
            "fn i() {}\n",
            "const ESCAPED: &str = \"a \\\" cfg(unix) \\\\\";\n",
            "const BYTES: &[u8] = b\"nix::\";\n",
            "const C: char = '\\'';\n",
            "#[cfg(not(windows))]\n",
            "fn j() {}\n",
        ),
    )?;
    write(
        "crates/server/src/main.rs",
        concat!(
            "use std::{\n",
            "    io,\n",
            "    os::unix::process::CommandExt,\n",
            "};\n",
            "use tokio::signal::{self, unix::SignalKind};\n",
            "async fn stop() {\n",
            "    let _terminate = tokio::signal::unix::signal(SignalKind::terminate());\n",
            "    let _ = tokio::signal::windows::ctrl_break();\n",
            "    let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM);\n",
            "}\n",
        ),
    )?;
    write(
        "crates/host/src/lib.rs",
        concat!(
            "extern crate libc;\n",
            "fn a() { unsafe { libc::getpid() }; }\n",
            "fn b() { windows_sys::Win32::Foundation::CloseHandle(0); }\n",
            "fn c() { winapi::um::processthreadsapi::GetCurrentProcess(); }\n",
            "fn d() -> u8 { let s = SIGKILL; s }\n",
            "fn e() -> bool { cfg!(windows) }\n",
            "fn f() -> &'static str { std::env::consts::OS }\n",
            "use process_wrap::tokio::JobObject;\n",
            "fn g() { let unix = 1; let windows = unix; }\n",
            "#[cfg(target_arch = \"x86_64\")]\n",
            "fn h() {}\n",
        ),
    )?;
    write(
        "crates/core/src/lib.rs",
        "use std::{\n    os::windows::process::CommandExt,\n};\n",
    )?;
    // A path that starts with `::`, after whatever may stand before one.
    write(
        "crates/tools/src/lib.rs",
        concat!(
            "fn a() { ::std::os::unix::fs::symlink(\"a\", \"b\"); }\n",
            "fn b() { ::nix::sys::signal::killpg(p, s); }\n",
            "async fn c() { let _ = ::tokio::signal::unix::signal(k); }\n",
            "fn d() -> Vec<::libc::c_int> { Vec::new() }\n",
            "fn e() -> ::rustix::fd::RawFd { 0 }\n",
            "fn f(x: &'static ::nix::Pid) {}\n",
            "fn g<'a>(x: &'a ::nix::Pid) {}\n",
            "fn h() { return ::ctrlc::set_handler(f); }\n",
            "fn i(x: u8) { match x { 0 => ::libc::exit(0), _ => {} } }\n",
            "fn j() { let v = Vec::<u8>::new(); let w = crate::os::unix_like(); }\n",
            "fn k() { let a = <T as ::core::default::Default>::default(); }\n",
        ),
    )?;
    // The crates of one system the list first missed.
    write(
        "crates/engine/src/lib.rs",
        concat!(
            "use rustix::process::getpid;\n",
            "fn a() { signal_hook::flag::register(1, f); }\n",
            "fn b() { ctrlc::set_handler(f); }\n",
            "windows_targets::link!(\"kernel32.dll\" \"system\" fn GetTickCount() -> u32);\n",
            "fn c() { windows_link::link!(\"kernel32.dll\" \"system\" fn Sleep(ms: u32)); }\n",
        ),
    )?;
    // The standard library's answers by system, as values and to branch.
    write(
        "crates/server/src/stol.rs",
        concat!(
            "fn a() -> bool { EXE_SUFFIX == \".exe\" }\n",
            "fn b(n: &str) -> String { format!(\"{n}{}\", std::env::consts::EXE_SUFFIX) }\n",
            "fn c() -> &'static str { std::env::consts::ARCH }\n",
            "fn d() -> char { std::path::MAIN_SEPARATOR }\n",
            "fn e(s: &str) -> bool { s.contains(std::path::is_separator) }\n",
            "use std::env::consts::*;\n",
            "fn f() -> &'static str { DLL_PREFIX }\n",
            "fn g() { let _ = (EXE_EXTENSION, DLL_SUFFIX, DLL_EXTENSION, MAIN_SEPARATOR_STR); }\n",
            "fn h() -> &'static str { \"EXE_SUFFIX in a string\" }\n",
        ),
    )?;
    // A build script that reads the system and emits a `cfg` of its own,
    // and the code that asks for that `cfg`.
    write(
        "crates/server/build.rs",
        concat!(
            "fn main() {\n",
            "    let os = std::env::var(\"CARGO_CFG_TARGET_OS\").unwrap_or_default();\n",
            "    let family = std::env::var(\"CARGO_CFG_TARGET_FAMILY\");\n",
            "    let unix = std::env::var_os(\"CARGO_CFG_UNIX\").is_some();\n",
            "    if os == \"windows\" { println!(\"cargo:rustc-cfg=on_win\"); }\n",
            "    println!(\"cargo::rustc-cfg=family_like=\\\"x\\\"\");\n",
            "    cfg_aliases::cfg_aliases! { apple: { target_vendor = \"apple\" } }\n",
            "}\n",
        ),
    )?;
    write(
        "crates/server/src/http.rs",
        concat!(
            "#[cfg(on_win)]\n",
            "fn a() {}\n",
            "#[cfg(not(family_like = \"x\"))]\n",
            "fn b() {}\n",
            "#[cfg(test)]\n",
            "fn c() -> bool { cfg!(on_win) }\n",
            "fn d() -> &'static str { \"on_win\" }\n",
        ),
    )?;

    let named = named_outside_the_seam(&scratch.0)?;

    assert_eq!(
        named,
        [
            "crates/core/src/lib.rs:2: os::windows::process::CommandExt,",
            "crates/engine/src/lib.rs:1: use rustix::process::getpid;",
            "crates/engine/src/lib.rs:2: fn a() { signal_hook::flag::register(1, f); }",
            "crates/engine/src/lib.rs:3: fn b() { ctrlc::set_handler(f); }",
            "crates/engine/src/lib.rs:4: windows_targets::link!(\"kernel32.dll\" \"system\" fn GetTickCount() -> u32);",
            "crates/engine/src/lib.rs:5: fn c() { windows_link::link!(\"kernel32.dll\" \"system\" fn Sleep(ms: u32)); }",
            "crates/host/src/lib.rs:1: extern crate libc;",
            "crates/host/src/lib.rs:2: fn a() { unsafe { libc::getpid() }; }",
            "crates/host/src/lib.rs:3: fn b() { windows_sys::Win32::Foundation::CloseHandle(0); }",
            "crates/host/src/lib.rs:4: fn c() { winapi::um::processthreadsapi::GetCurrentProcess(); }",
            "crates/host/src/lib.rs:5: fn d() -> u8 { let s = SIGKILL; s }",
            "crates/host/src/lib.rs:6: fn e() -> bool { cfg!(windows) }",
            "crates/host/src/lib.rs:7: fn f() -> &'static str { std::env::consts::OS }",
            "crates/host/src/lib.rs:8: use process_wrap::tokio::JobObject;",
            "crates/host/src/lib.rs:10: #[cfg(target_arch = \"x86_64\")]",
            "crates/server/build.rs:2: let os = std::env::var(\"CARGO_CFG_TARGET_OS\").unwrap_or_default();",
            "crates/server/build.rs:3: let family = std::env::var(\"CARGO_CFG_TARGET_FAMILY\");",
            "crates/server/build.rs:4: let unix = std::env::var_os(\"CARGO_CFG_UNIX\").is_some();",
            "crates/server/build.rs:7: cfg_aliases::cfg_aliases! { apple: { target_vendor = \"apple\" } }",
            "crates/server/src/command.rs:10: #[cfg_attr(unix, path = \"u.rs\")]",
            "crates/server/src/command.rs:12: #[cfg(any(",
            "crates/server/src/command.rs:20: #[cfg(not(windows))]",
            "crates/server/src/http.rs:1: #[cfg(on_win)]",
            "crates/server/src/http.rs:3: #[cfg(not(family_like = \"x\"))]",
            "crates/server/src/http.rs:6: fn c() -> bool { cfg!(on_win) }",
            "crates/server/src/main.rs:3: os::unix::process::CommandExt,",
            "crates/server/src/main.rs:5: use tokio::signal::{self, unix::SignalKind};",
            "crates/server/src/main.rs:7: let _terminate = tokio::signal::unix::signal(SignalKind::terminate());",
            "crates/server/src/main.rs:8: let _ = tokio::signal::windows::ctrl_break();",
            "crates/server/src/main.rs:9: let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM);",
            "crates/server/src/main/tests.rs:1: #[cfg(windows)]",
            "crates/server/src/stol.rs:1: fn a() -> bool { EXE_SUFFIX == \".exe\" }",
            "crates/server/src/stol.rs:2: fn b(n: &str) -> String { format!(\"{n}{}\", std::env::consts::EXE_SUFFIX) }",
            "crates/server/src/stol.rs:3: fn c() -> &'static str { std::env::consts::ARCH }",
            "crates/server/src/stol.rs:4: fn d() -> char { std::path::MAIN_SEPARATOR }",
            "crates/server/src/stol.rs:5: fn e(s: &str) -> bool { s.contains(std::path::is_separator) }",
            "crates/server/src/stol.rs:6: use std::env::consts::*;",
            "crates/server/src/stol.rs:7: fn f() -> &'static str { DLL_PREFIX }",
            "crates/server/src/stol.rs:8: fn g() { let _ = (EXE_EXTENSION, DLL_SUFFIX, DLL_EXTENSION, MAIN_SEPARATOR_STR); }",
            "crates/server/tests/kill.rs:1: use nix::unistd::Pid;",
            "crates/tools/src/lib.rs:1: fn a() { ::std::os::unix::fs::symlink(\"a\", \"b\"); }",
            "crates/tools/src/lib.rs:2: fn b() { ::nix::sys::signal::killpg(p, s); }",
            "crates/tools/src/lib.rs:3: async fn c() { let _ = ::tokio::signal::unix::signal(k); }",
            "crates/tools/src/lib.rs:4: fn d() -> Vec<::libc::c_int> { Vec::new() }",
            "crates/tools/src/lib.rs:5: fn e() -> ::rustix::fd::RawFd { 0 }",
            "crates/tools/src/lib.rs:6: fn f(x: &'static ::nix::Pid) {}",
            "crates/tools/src/lib.rs:7: fn g<'a>(x: &'a ::nix::Pid) {}",
            "crates/tools/src/lib.rs:8: fn h() { return ::ctrlc::set_handler(f); }",
            "crates/tools/src/lib.rs:9: fn i(x: u8) { match x { 0 => ::libc::exit(0), _ => {} } }",
        ]
    );
    Ok(())
}

/// What only Unix means.
#[cfg(unix)]
mod unix {
    use std::ffi::OsStr;
    use std::os::unix::fs::PermissionsExt;

    use serde_json::json;
    use stol_core::Exited;
    use stol_host::host::End;

    use super::{
        Leaves, Line, PATIENCE, Scratch, TestResult, asked_of_a_closed_port, checker, checking,
        killed, refusal_of, threading, unfound,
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

    /// What `stol check --host <threading>` says: `Ok` when it finds no
    /// fault, else what it printed.
    fn checked(threading: &std::path::Path) -> Result<Result<(), String>, super::Failure> {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_stol"))
            .args(["check", "--host"])
            .arg(threading)
            .output()?;
        let said = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        match output.status.code() {
            Some(0) => Ok(Ok(())),
            Some(1) => Ok(Err(said)),
            _ => Err(format!("{}: {said}", output.status).into()),
        }
    }

    /// **`STOL-command`**; decision 0029, points 1 and 2, as decision 0055
    /// records it. On Unix a leaf file with no execute bit starts a stol
    /// whose threading names an `image`, since the image's build sets the
    /// mode of its copy and this machine does not run it; without an image
    /// the same leaf refuses the start, as before. `stol check --host`
    /// answers each as the start does. Both are the built binary, started
    /// as a user starts it.
    #[tokio::test]
    async fn decision_0055_with_an_image_a_leaf_with_no_execute_bit_starts() -> TestResult {
        let scratch = Scratch::new("image-no-bit")?;
        std::fs::create_dir_all(scratch.at("leaves"))?;
        let leaf = scratch.at("leaves").join("check");
        std::fs::write(&leaf, "#!/bin/sh\nexit 0\n")?;
        std::fs::set_permissions(&leaf, std::fs::Permissions::from_mode(0o644))?;
        let weave = checker(&scratch.0, &json!("check"))?;
        let why = format!(
            "command \"check\": {}: it cannot be run: it is not executable",
            leaf.display()
        );

        let inside = threading(&scratch.0, &weave, Some("stol-test:local"))?;
        let with_image = super::refusal(&[OsStr::new("--host"), inside.as_os_str()], None).await?;
        let checked_with_image = checked(&inside)?;
        let bare = threading(&scratch.0, &weave, None)?;
        let without = super::refusal(&[OsStr::new("--host"), bare.as_os_str()], None).await?;
        let checked_without = checked(&bare)?;

        assert_eq!(with_image, None);
        assert_eq!(checked_with_image, Ok(()));
        let said = without.ok_or("the binary started without an image")?;
        assert!(said.contains(&why), "{said}");
        let checked_without = checked_without.err().unwrap_or_default();
        assert!(checked_without.contains(&why), "{checked_without}");
        Ok(())
    }

    /// **`STOL-command`**; decision 0054, point 5, and decision 0055. On
    /// Unix a file can be run on this machine when it has an execute bit:
    /// one with none is refused at the start, with why. Run inside the
    /// weave's image it is not refused: the image's build sets its mode.
    #[test]
    fn decision_0054_point_5_a_file_with_no_execute_bit_is_refused() -> TestResult {
        let scratch = Scratch::new("no-bit")?;
        std::fs::create_dir_all(scratch.at("leaves"))?;
        let leaf = scratch.at("leaves").join("check");
        std::fs::write(&leaf, "exit 0\n")?;
        std::fs::set_permissions(&leaf, std::fs::Permissions::from_mode(0o644))?;
        let commands = [checking(Line::String("check".to_string()))];

        let here = unfound(&Leaves::none(), &commands, &scratch.0, false);
        let inside = unfound(&Leaves::none(), &commands, &scratch.0, true);

        let why: Vec<&str> = here.iter().map(|missing| missing.why).collect();
        assert_eq!(why, ["it cannot be run: it is not executable"]);
        assert_eq!(inside, []);
        Ok(())
    }

    /// **`STOL-command`**; finding 167. On Unix a file's name may hold
    /// `\`, yet a line that holds one is not a name, as on every system:
    /// `a\b`, beside a file `leaves/a\b` with no execute bit, is a command
    /// line, not looked up in the leaves folder, so that file refuses
    /// nothing. Looked up, it would be refused as not executable.
    #[test]
    fn stol_command_a_line_holding_a_backslash_is_not_looked_up_as_a_name() -> TestResult {
        let scratch = Scratch::new("backslash-name")?;
        std::fs::create_dir_all(scratch.at("leaves"))?;
        let leaf = scratch.at("leaves").join(r"a\b");
        std::fs::write(&leaf, "exit 0\n")?;
        std::fs::set_permissions(&leaf, std::fs::Permissions::from_mode(0o644))?;
        let commands = [checking(Line::String(r"a\b".to_string()))];

        let here = unfound(&Leaves::none(), &commands, &scratch.0, false);

        assert_eq!(here, []);
        Ok(())
    }

    /// **`STOL-writer`**; decision 0057, point 6. On Unix a second stol
    /// given a symbolic link to the journal another stol keeps finds the
    /// same lock, as the lock file is found from the journal's path with
    /// its links resolved, and does not start; it names the file as it was
    /// given. Written by reading, on a desk with no Unix: not yet run.
    #[tokio::test]
    async fn decision_0057_a_symbolic_link_to_the_journal_does_not_start_a_second_stol()
    -> TestResult {
        let scratch = Scratch::new("journal-symlink")?;
        let data = scratch.at("kept.journal");
        let link = scratch.at("linked.journal");
        std::fs::write(&data, "")?;
        std::os::unix::fs::symlink(&data, &link)?;

        let said = super::second_stol_over(&scratch, &data, &link).await?;

        let said = said.ok_or("a second stol started through a symbolic link to the journal")?;
        let why = format!(
            "stol: another stol is running with its records in {}",
            link.display()
        );
        assert!(said.contains(&why), "{said}");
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
    use std::process::Stdio;
    use std::time::Duration;

    use serde_json::{Value, json};
    use stol_core::Exited;
    use stol_host::host::End;
    use stol_server::command::run_list;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

    use super::{
        BACKSLASHED, Leaves, Line, PATIENCE, Scratch, TestResult, asked_of_a_closed_port, checker,
        checking, killed, refusal_of, unfound,
    };

    /// **`STOL-command`**; finding 167. On Windows `\` divides a path's
    /// folders: without an image a list whose first item is a path written
    /// with `\` is that file on this machine, never `leaves/<it>`, and the
    /// built binary, started as a user starts it, refuses it when it is not
    /// there, naming it.
    #[tokio::test]
    async fn stol_command_a_path_written_with_backslashes_is_looked_for_here() -> TestResult {
        let scratch = Scratch::new("backslash-here")?;
        std::fs::create_dir_all(scratch.at("leaves"))?;
        let commands = [checking(Line::List(vec![BACKSLASHED.to_string()]))];
        let weave = checker(&scratch.0, &json!([BACKSLASHED]))?;

        let here = unfound(&Leaves::none(), &commands, &scratch.0, false);
        let said = refusal_of(&weave, None)
            .await?
            .ok_or("the binary started")?;

        let found: Vec<_> = here
            .iter()
            .map(|missing| (missing.path.clone(), missing.why))
            .collect();
        assert_eq!(
            found,
            [(
                std::path::PathBuf::from(BACKSLASHED),
                "there is no such file"
            )]
        );
        let why = format!("command {BACKSLASHED:?}: {BACKSLASHED}: there is no such file");
        assert!(said.contains(&why), "{said}");
        Ok(())
    }

    /// **`STOL-writer`**; decision 0057, point 6. On Windows a symbolic
    /// link needs a right an account is not given by default, so the
    /// journal is reached by another path through a junction, the link
    /// Windows makes to a folder with no such right: a second stol given
    /// the journal through a junction to its folder finds the same lock, as
    /// the lock file is found from the journal's path with its links
    /// resolved, and does not start; it names the file as it was given.
    #[tokio::test]
    async fn decision_0057_the_journal_through_a_junction_does_not_start_a_second_stol()
    -> TestResult {
        let scratch = Scratch::new("journal-junction")?;
        let kept = scratch.at("kept");
        std::fs::create_dir_all(&kept)?;
        let data = kept.join("kept.journal");
        std::fs::write(&data, "")?;
        let through = scratch.at("through");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&through)
            .arg(&kept)
            .output()?;
        assert!(
            made.status.success(),
            "{}",
            String::from_utf8_lossy(&made.stderr)
        );
        let given = through.join("kept.journal");

        let said = super::second_stol_over(&scratch, &data, &given).await?;

        let said =
            said.ok_or("a second stol started through a junction to the journal's folder")?;
        let why = format!(
            "stol: another stol is running with its records in {}",
            given.display()
        );
        assert!(said.contains(&why), "{said}");
        Ok(())
    }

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
            "state \"checking\": command \"check\": {}: it cannot be run: Windows does not run \
             a file with this ending, so it is run by `sh`, and no `sh` is found on the PATH",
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

        let commands = [checking(Line::String("check".to_string()))];
        let here = unfound(&Leaves::none(), &commands, &scratch.0, false);
        let inside = unfound(&Leaves::none(), &commands, &scratch.0, true);
        let done = run_list(
            &[check.to_string_lossy().into_owned()],
            Duration::from_secs(20),
            Vec::new(),
        )
        .await;

        assert_eq!(here, []);
        assert_eq!(inside, []);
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

    /// **`STOL-command`** / **`STOL-verb`**; decision 0054, point 5. On
    /// Windows a list whose program is one Windows finds by its name,
    /// `cmd`, is started as it is, not by `sh`, each item after it one
    /// argument: `cmd /c "echo hi"` prints `hi`.
    #[tokio::test]
    async fn decision_0054_point_5_a_program_windows_finds_is_started_as_it_is() -> TestResult {
        let list = ["cmd", "/c", "echo hi"].map(str::to_string);

        let done = run_list(&list, Duration::from_secs(20), Vec::new()).await;

        assert_eq!(done.exited(), Exited::Completed, "{}", done.said());
        assert_eq!(String::from_utf8_lossy(&done.stdout), "hi\r\n");
        Ok(())
    }

    /// **`STOL-command`**; decision 0054, point 4. On Windows a stol whose
    /// own `PATH` holds no `sh` starts a weave whose command is a line, and
    /// says so when the line is first run: the command could not be
    /// started, the record takes its failed way, and the stol says what
    /// is run by `sh` and where Git for Windows keeps one.
    #[tokio::test]
    async fn decision_0054_point_4_a_line_with_no_sh_says_so() -> TestResult {
        let scratch = Scratch::new("line-no-sh")?;
        let no_sh = scratch.at("empty");
        std::fs::create_dir_all(&no_sh)?;
        let weave = json!({
            "weavecode": 0.1,
            "start": "checking",
            "state": {
                "checking": { "run": "echo hi", "move": [{ "completed": "done" }, { "failed": "broken" }] },
                "done": {}, "broken": {}
            }
        });
        let file = scratch.at("weave.json");
        std::fs::write(&file, weave.to_string())?;
        let mut stol = tokio::process::Command::new(env!("CARGO_BIN_EXE_stol"))
            .arg(&file)
            .args(["--port", "0"])
            .env("PATH", &no_sh)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let stdout = stol.stdout.take().ok_or("the stol has no stdout")?;
        let mut stderr = stol.stderr.take().ok_or("the stol has no stderr")?;
        let mut lines = BufReader::new(stdout).lines();
        let base = loop {
            let line = lines.next_line().await?.ok_or("the stol never listened")?;
            if let Some((_, url)) = line.split_once(" listening on ") {
                break url.to_string();
            }
        };
        let records = format!("{base}/records");
        let client = reqwest::Client::new();
        client.post(&records).json(&json!({})).send().await?;
        let mut state = String::new();
        for _ in 0..2_000 {
            let held: Value = client.get(&records).send().await?.json().await?;
            state = held[0]["state"].as_str().unwrap_or_default().to_string();
            if !["", "checking"].contains(&state.as_str()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        stol.kill().await?;
        let mut said = String::new();
        stderr.read_to_string(&mut said).await?;

        assert_eq!(state, "broken");
        let why = "no `sh` is found on the PATH: a line, a list that names `sh`, and a file \
                   whose name does not end as Windows runs one (`.exe`, `.com`, `.cmd`, `.bat`) \
                   are each run by `sh`; Git for Windows has one in its `usr\\bin` folder";
        assert!(said.contains(why), "{said}");
        Ok(())
    }
}
