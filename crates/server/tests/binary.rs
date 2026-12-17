//! The `stol` binary, run as a process: `stol --host <file>`, and
//! `stol <weave.json>`.
//!
//! **`STOL-host`.** One threading tells the binary everything. The
//! process here is the real one, started with that flag and nothing else,
//! serving a stol that exists only as a weave file; it is talked to
//! over HTTP and stopped as a process is stopped, by a request to terminate.

#[path = "support/program.rs"]
mod program;

use std::error::Error;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde_json::json;
use stol_host::AsItStands;
use stol_server::http::RECORDS_PATH;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

/// A file in the temporary directory, removed when dropped, with the lock
/// file a stol given it as its `--data` makes beside it (decision 0057).
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let file = format!("stol-binary-{}-{name}", std::process::id());
        let path = std::env::temp_dir().join(file);
        let _ = std::fs::remove_file(&path);
        Self(path)
    }

    fn holding(name: &str, text: &str) -> std::io::Result<Self> {
        let scratch = Self::new(name);
        std::fs::write(&scratch.0, text)?;
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(lock_of(&self.0));
    }
}

/// The lock file of the journal `data`: its name with `.lock` added, in
/// the same folder (decision 0057, point 1).
fn lock_of(data: &Path) -> PathBuf {
    let mut name = data.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

/// A folder of its own in the temporary directory, removed with all it
/// holds when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("stol-binary-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// The path of `name` here.
    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// A weave here whose record goes from `new` to `done` at once: its
    /// path.
    fn weave(&self) -> std::io::Result<PathBuf> {
        let path = self.at("weave.json");
        std::fs::write(
            &path,
            r#"{ "weavecode": 0.1, "start": "new", "state": { "new": { "move": [{ "go": "done" }] }, "done": {} } }"#,
        )?;
        Ok(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// **`STOL-host`.** `stol --host <file>` runs what the document says: it
/// serves the stol the document's weave file defines, on the port the
/// system picked, and runs the command of the state a record enters with
/// the document's leaf. Told to terminate, it stops, exits with success,
/// and kills the command it was running: nothing the host started outlives
/// it.
#[tokio::test]
async fn stol_host_binary_runs_a_threading_and_stops_when_told() -> TestResult {
    let weave = Scratch::holding(
        "desk.json",
        r#"{
            "weavecode": 0.1,
            "start": "new",
            "state": {
                "new": { "move": [{ "go": "asked" }] },
                "asked": { "run": "ask", "move": [{ "completed": "answered" }] }
            }
        }"#,
    )?;
    let ids = Scratch::new("ids");
    // The command starts a sleep and waits for it, for longer than any test.
    let command = format!("sleep 60 & echo $! >>{}; wait", program::word(&ids.0));
    let document = json!({
        "weave": weave.0,
        "port": 0,
        "leaves": { "ask": { "command": command, "limit": "5m" } }
    });
    let document = Scratch::holding("host.json", &document.to_string())?;

    let mut process = program::stoppable(env!("CARGO_BIN_EXE_stol"))
        .arg("--host")
        .arg(&document.0)
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = process.stdout.take().ok_or("the process has no stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    let mut said = Vec::new();
    let base = loop {
        let line = lines.next_line().await?.ok_or("the stol never listened")?;
        if let Some((_, url)) = line.split_once(" listening on ") {
            break url.to_string();
        }
        said.push(line);
    };
    assert!(said.contains(&format!("stol: {}", weave.0.display())));
    assert!(
        said.iter()
            .any(|line| line.starts_with("leaf ask runs, for 5m at most: sleep 60")),
        "{said:?}"
    );
    // **`STOL-host`.** Told no address, the binary listens on loopback.
    assert!(
        said.iter()
            .any(|line| line.starts_with("bound to 127.0.0.1:")),
        "{said:?}"
    );

    let client = reqwest::Client::new();
    let question = json!({ "text": "what next?" });
    let posted = client
        .post(format!("{base}{RECORDS_PATH}"))
        .json(&question)
        .send()
        .await?;
    assert_eq!(posted.status().as_u16(), 201);
    let held: Vec<AsItStands> = client
        .get(format!("{base}{RECORDS_PATH}"))
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(held[0].state, "asked");
    assert_eq!(held[0].record["text"], "what next?");

    // The command is running: it has written the ID of the sleep it started.
    let sleeping = written(&ids.0).await.ok_or("the command never started")?;
    assert!(program::alive(&sleeping));

    program::ask_to_stop(&process).await?;
    let status = tokio::time::timeout(Duration::from_secs(20), process.wait()).await??;

    assert!(status.success(), "{status}");
    assert!(
        program::gone(&sleeping).await,
        "process {sleeping} outlived the host"
    );
    Ok(())
}

/// The first line the file `file` holds, once it holds one, for a bounded
/// time: the ID a command's `sh` wrote there.
async fn written(file: &std::path::Path) -> Option<String> {
    for _ in 0..2_000 {
        let written = std::fs::read_to_string(file).unwrap_or_default();
        if written.ends_with('\n') {
            return written.lines().next().map(str::to_string);
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    None
}

/// **`STOL-host`.** A threading the binary cannot run ends the process
/// with failure, and what it says on stderr names the file and the key it
/// does not know. Nothing is served.
#[tokio::test]
async fn stol_host_binary_refuses_a_document_with_an_unknown_key() -> TestResult {
    let document = Scratch::holding("wrong.json", r#"{ "weave": "dev", "leafs": {} }"#)?;

    let output = Command::new(env!("CARGO_BIN_EXE_stol"))
        .arg("--host")
        .arg(&document.0)
        .output()
        .await?;

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("stol: threading"), "{stderr}");
    assert!(stderr.contains("wrong.json"), "{stderr}");
    assert!(stderr.contains("unknown field `leafs`"), "{stderr}");
    Ok(())
}

/// **`STOL-host`** / **`STOL-command`.** `stol <weave.json>` runs a
/// stol that is a weave and a folder of commands, and nothing else:
/// no threading. What is posted is placed at the start. The command
/// for `check` is `leaves/check` beside the weave: it passed, and the
/// change is `green`, or failed, and it is `red`. Run as a user would run
/// it, as a process.
#[tokio::test]
async fn stol_host_binary_runs_a_weave_and_its_leaves_folder() -> TestResult {
    let folder = std::env::temp_dir().join(format!("stol-binary-{}-alone", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("leaves"))?;
    let weave = folder.join("check.json");
    std::fs::write(
        &weave,
        json!({
            "weavecode": 0.1,
            "start": "checking",
            "state": {
                "checking": {
                    "run": "check",
                    "move": [{ "completed": "green" }, { "failed": "red" }]
                },
                "green": {}, "red": {}
            }
        })
        .to_string(),
    )?;
    program::program(folder.join("leaves").join("check"), "grep -q '\"ok\":true'")?;

    let mut process = Command::new(env!("CARGO_BIN_EXE_stol"))
        .arg(&weave)
        .args(["--port", "0"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = process.stdout.take().ok_or("the process has no stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    let base = loop {
        let line = lines.next_line().await?.ok_or("the stol never listened")?;
        if let Some((_, url)) = line.split_once(" listening on ") {
            break url.to_string();
        }
    };

    let client = reqwest::Client::new();
    for ok in [true, false] {
        let change = json!({ "ok": ok });
        let posted = client
            .post(format!("{base}{RECORDS_PATH}"))
            .json(&change)
            .send()
            .await?;
        assert_eq!(posted.status().as_u16(), 201);
    }
    let mut states = Vec::new();
    for _ in 0..2_000 {
        let held: Vec<AsItStands> = client
            .get(format!("{base}{RECORDS_PATH}"))
            .send()
            .await?
            .json()
            .await?;
        states = held.iter().map(|one| one.state.clone()).collect();
        if states.iter().all(|state| state != "checking") && states.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let _ = std::fs::remove_dir_all(&folder);

    assert_eq!(states, ["green", "red"]);
    Ok(())
}

/// The real binary run with `args`, and the address it says it listens on.
async fn listening(
    args: &[&std::ffi::OsStr],
) -> Result<(Child, String), Box<dyn Error + Send + Sync>> {
    let mut process = Command::new(env!("CARGO_BIN_EXE_stol"))
        .args(args)
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = process.stdout.take().ok_or("the process has no stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    loop {
        let line = lines.next_line().await?.ok_or("the stol never listened")?;
        if let Some((_, url)) = line.split_once(" listening on ") {
            return Ok((process, url.to_string()));
        }
    }
}

/// The start of what a stol says when another holds its journal's lock
/// (`STOL-writer`, decision 0057).
const ANOTHER_RUNS: &str = "stol: another stol is running with its records in ";

/// The real binary run with `args`, as [`listening`] runs it, over a
/// journal whose stol was just killed, and the address it says it listens
/// on. The system lets a killed process's lock go a moment after the
/// process has ended, later the busier the machine is: while the start is
/// refused because another stol is running, and for nothing else, it is
/// tried again, for a bounded time. Any other end fails at once, and so
/// does that one when the time is up.
async fn listening_after_a_kill(
    args: &[&std::ffi::OsStr],
) -> Result<(Child, String), Box<dyn Error + Send + Sync>> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let mut process = Command::new(env!("CARGO_BIN_EXE_stol"))
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let stdout = process.stdout.take().ok_or("the process has no stdout")?;
        let mut stderr = process.stderr.take().ok_or("the process has no stderr")?;
        // Read all along, so a stol that serves never waits on its stderr.
        let said = tokio::spawn(async move {
            let mut said = String::new();
            let _ = stderr.read_to_string(&mut said).await;
            said
        });
        let mut lines = BufReader::new(stdout).lines();
        while let Some(line) = lines.next_line().await? {
            if let Some((_, url)) = line.split_once(" listening on ") {
                return Ok((process, url.to_string()));
            }
        }
        let status = process.wait().await?;
        let said = said.await?;
        // The refusal is the last thing it said, after what any start says
        // first, as that no token is set.
        let busy = said
            .lines()
            .rfind(|line| !line.trim().is_empty())
            .is_some_and(|last| last.starts_with(ANOTHER_RUNS));
        if status.success() || !busy || Instant::now() >= until {
            return Err(format!("the stol did not start: {status}: {said}").into());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// **`STOL-restart`.** Decision 0053. A stol killed while a command ran,
/// and started again over the same file, runs the command no second time
/// and says it failed: the record takes its `failed` way out, its log says
/// so, and a patch is taken again.
#[tokio::test]
async fn stol_restart_a_command_running_when_the_stol_was_killed_has_failed() -> TestResult {
    let ran = Scratch::new("restart-ran");
    let data = Scratch::new("restart-data");
    let weave = Scratch::holding(
        "restart-weave.json",
        &json!({
            "weavecode": 0.1,
            "start": "asked",
            "state": {
                "asked": {
                    "run": format!("echo ran >>{}; sleep 2", program::word(&ran.0)),
                    "move": [{ "completed": "answered" }, { "failed": "broken" }]
                },
                "answered": {}, "broken": {}
            }
        })
        .to_string(),
    )?;
    let args = [
        weave.0.as_os_str(),
        "--port".as_ref(),
        "0".as_ref(),
        "--data".as_ref(),
        data.0.as_os_str(),
    ];
    let client = reqwest::Client::new();

    let (mut process, base) = listening(&args).await?;
    let records = format!("{base}{RECORDS_PATH}");
    client.post(&records).json(&json!({})).send().await?;
    for _ in 0..2_000 {
        if ran.0.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    process.kill().await?;

    let (_process, base) = listening_after_a_kill(&args).await?;
    let record = format!("{base}{RECORDS_PATH}/1");
    let mut held = serde_json::Value::Null;
    for _ in 0..400 {
        held = client.get(&record).send().await?.json().await?;
        if held["state"] != "asked" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(held["state"], "broken", "{held}");
    assert_eq!(held["log"][1]["reason"], "Failed", "{held}");
    let patched = client
        .patch(&record)
        .json(&json!({ "seen": true }))
        .send()
        .await?;
    assert_eq!(patched.status().as_u16(), 200);
    assert_eq!(std::fs::read_to_string(&ran.0)?, "ran\n");
    Ok(())
}

/// **`STOL-stop-with-stdin`.** A stol is started with `--stop-with-stdin`
/// and a pipe to it, and the program that holds the pipe's other end is
/// killed outright, so it can send no signal: the stol ends all the same,
/// and so does the command it was running. Without the flag a stol
/// outlives the end of its standard input: every other test here runs one
/// so.
#[tokio::test]
async fn stol_stop_with_stdin_ends_with_the_program_that_started_it() -> TestResult {
    let ids = Scratch::new("parent-ids");
    let holder = Scratch::new("parent-holder");
    let weave = Scratch::holding(
        "parent-weave.json",
        &json!({
            "weavecode": 0.1,
            "start": "asked",
            "state": {
                "asked": {
                    "run": format!("sleep 60 & echo $! >>{}; wait", program::word(&ids.0)),
                    "move": [{ "completed": "answered" }]
                },
                "answered": {}
            }
        })
        .to_string(),
    )?;
    // A shell starts the stol with a pipe to its stdin, and says its
    // process ID. The pipe's other end is held by a program of its own,
    // which writes its process ID to a file and waits.
    let script = r#"sh -c 'echo $$ >>"$1"; exec sleep 600' sh "$3" |
            "$1" "$2" --port 0 --stop-with-stdin &
        echo "process $!"
        wait"#;
    let mut parent = Command::new("sh")
        .args(["-c", script, "sh", env!("CARGO_BIN_EXE_stol")])
        .args([&weave.0, &holder.0])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = parent.stdout.take().ok_or("the process has no stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    let (mut stol, mut base) = (None, None);
    while stol.is_none() || base.is_none() {
        let line = lines.next_line().await?.ok_or("the stol never listened")?;
        if let Some(id) = line.strip_prefix("process ") {
            stol = Some(id.to_string());
        } else if let Some((_, url)) = line.split_once(" listening on ") {
            base = Some(url.to_string());
        }
    }
    let (stol, base) = (stol.ok_or("no process")?, base.ok_or("no address")?);

    reqwest::Client::new()
        .post(format!("{base}{RECORDS_PATH}"))
        .json(&json!({}))
        .send()
        .await?;
    let sleeping = written(&ids.0).await.ok_or("the command never started")?;
    let holding = written(&holder.0).await.ok_or("nothing holds the pipe")?;
    assert!(program::alive(&stol) && program::alive(&sleeping));

    program::end(&holding);

    if program::gone(&stol).await && program::gone(&sleeping).await {
        return Ok(());
    }
    let left = (program::alive(&stol), program::alive(&sleeping));
    for id in [&stol, &sleeping, &holding] {
        program::end(id);
    }
    Err(format!("outlived the program that started it (stol, command): {left:?}").into())
}

/// **`STOL-writer`.** A second stol started over the file another keeps its
/// records in does not start, and says why in words, naming the file; the
/// first serves on. Once the first has ended, killed with no chance to
/// tidy up, a stol starts over the file: the first's journal still opens.
#[tokio::test]
async fn stol_writer_a_second_stol_over_one_file_does_not_start() -> TestResult {
    let data = Scratch::new("shared-data");
    let weave = Scratch::holding(
        "shared-weave.json",
        r#"{ "weavecode": 0.1, "start": "new", "state": { "new": { "move": [{ "go": "done" }] }, "done": {} } }"#,
    )?;
    let args = [
        weave.0.as_os_str(),
        "--port".as_ref(),
        "0".as_ref(),
        "--data".as_ref(),
        data.0.as_os_str(),
    ];
    let (mut first, base) = listening(&args).await?;

    let second = Command::new(env!("CARGO_BIN_EXE_stol"))
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let second = tokio::time::timeout(Duration::from_secs(20), second)
        .await
        .map_err(|_| "the second stol started over the first's file")??;
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(!second.status.success(), "{stderr}");
    let why = format!("{ANOTHER_RUNS}{}", data.0.display());
    assert!(stderr.contains(&why), "{stderr}");

    let posted = reqwest::Client::new()
        .post(format!("{base}{RECORDS_PATH}"))
        .json(&json!({}))
        .send()
        .await?;
    assert_eq!(posted.status().as_u16(), 201);
    first.kill().await?;
    let (mut third, base) = listening_after_a_kill(&args).await?;
    let held = reqwest::get(format!("{base}{RECORDS_PATH}")).await?;
    assert_eq!(held.status().as_u16(), 200);
    third.kill().await?;
    Ok(())
}

/// The arguments that start a stol on `weave`, on a free port, keeping
/// its records in `data`.
fn with_data<'a>(weave: &'a Path, data: &'a Path) -> [&'a OsStr; 5] {
    [
        weave.as_os_str(),
        "--port".as_ref(),
        "0".as_ref(),
        "--data".as_ref(),
        data.as_os_str(),
    ]
}

/// The real binary run with `args` in the folder `folder`, which must not
/// start: what it said on its standard error as it ended with failure.
async fn refused(args: &[&OsStr], folder: &Path) -> Result<String, Box<dyn Error + Send + Sync>> {
    let output = Command::new(env!("CARGO_BIN_EXE_stol"))
        .args(args)
        .current_dir(folder)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(Duration::from_secs(20), output)
        .await
        .map_err(|_| "the stol started")??;
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if output.status.success() {
        return Err(format!("the stol ended with success: {stderr}").into());
    }
    Ok(stderr)
}

/// Post one record to the stol at `base`, and wait, for a bounded time,
/// until it is `done`: what the stol writes of it is then written.
async fn one_done(base: &str) -> TestResult {
    let client = reqwest::Client::new();
    let posted = client
        .post(format!("{base}{RECORDS_PATH}"))
        .json(&json!({ "kept": "in the journal" }))
        .send()
        .await?;
    assert_eq!(posted.status().as_u16(), 201);
    for _ in 0..2_000 {
        let held: Vec<AsItStands> = client
            .get(format!("{base}{RECORDS_PATH}"))
            .send()
            .await?
            .json()
            .await?;
        if held.iter().any(|one| one.state == "done") {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    Err("the record never reached done".into())
}

/// **`STOL-writer`**; decision 0057, point 2. While a stol runs with
/// `--data`, another program reads its journal and copies it, on every
/// system: the journal is not locked. What it reads, and the copy, are
/// what the stol wrote: the bytes the file holds once the stol has ended.
#[tokio::test]
async fn decision_0057_the_journal_is_read_and_copied_while_a_stol_runs() -> TestResult {
    let folder = Folder::new("read-while-running")?;
    let weave = folder.weave()?;
    let data = folder.at("kept.journal");
    let copy = folder.at("copy.journal");
    let (mut stol, base) = listening(&with_data(&weave, &data)).await?;
    one_done(&base).await?;

    let read = std::fs::read(&data);
    let copied = std::fs::copy(&data, &copy);
    stol.kill().await?;
    let written = std::fs::read(&data)?;

    assert!(!written.is_empty());
    assert_eq!(read?, written);
    copied?;
    assert_eq!(std::fs::read(&copy)?, written);
    Ok(())
}

/// **`STOL-writer`**; decision 0057, points 1, 3 and 4. A stol started
/// with `--data` makes the lock file beside the journal, the journal's
/// name with `.lock` added, and it holds nothing; killed, with no chance to
/// tidy up, the stol leaves it there, still empty.
#[tokio::test]
async fn decision_0057_the_lock_file_is_beside_the_journal_empty_and_stays() -> TestResult {
    let folder = Folder::new("lock-file")?;
    let weave = folder.weave()?;
    let data = folder.at("kept.journal");
    let lock = folder.at("kept.journal.lock");
    let (mut stol, base) = listening(&with_data(&weave, &data)).await?;
    one_done(&base).await?;

    let running = std::fs::metadata(&lock).map(|found| (found.is_file(), found.len()));
    stol.kill().await?;
    let killed = std::fs::metadata(&lock).map(|found| (found.is_file(), found.len()));

    assert_eq!(running?, (true, 0));
    assert_eq!(killed?, (true, 0));
    Ok(())
}

/// **`STOL-writer`**; decision 0057, point 3. A lock file stops no one by
/// being there: one made before any stol ran, holding words of its own,
/// does not stop a stol's start, nor does the one a killed stol left.
#[tokio::test]
async fn decision_0057_a_lock_file_left_behind_does_not_stop_a_start() -> TestResult {
    let folder = Folder::new("left-lock")?;
    let weave = folder.weave()?;
    let data = folder.at("kept.journal");
    let lock = folder.at("kept.journal.lock");
    std::fs::write(&lock, "made by hand, before any stol")?;
    let args = with_data(&weave, &data);

    let (mut first, base) = listening(&args).await?;
    one_done(&base).await?;
    first.kill().await?;
    let left = lock.is_file();
    let (mut second, base) = listening_after_a_kill(&args).await?;
    let held: Vec<AsItStands> = reqwest::get(format!("{base}{RECORDS_PATH}"))
        .await?
        .json()
        .await?;
    second.kill().await?;

    assert!(left);
    assert_eq!(held.len(), 1);
    Ok(())
}

/// **`STOL-writer`**; decision 0057, point 6. A second stol given another
/// spelling of the path of the journal another stol keeps, relative to
/// its own folder or with `..` in it, finds the same lock and does not
/// start; it names the file as it was given. The first serves on.
#[tokio::test]
async fn decision_0057_another_spelling_of_the_journal_does_not_start_a_second_stol() -> TestResult
{
    let folder = Folder::new("spelled")?;
    std::fs::create_dir_all(folder.at("sub"))?;
    let weave = folder.weave()?;
    let data = folder.at("kept.journal");
    let (mut first, base) = listening(&with_data(&weave, &data)).await?;

    let spellings = [
        PathBuf::from("kept.journal"),
        Path::new("sub").join("..").join("kept.journal"),
        folder.at("sub").join("..").join("kept.journal"),
    ];
    let mut said = Vec::new();
    for spelled in &spellings {
        said.push(refused(&with_data(&weave, spelled), &folder.0).await);
    }
    let served = one_done(&base).await;
    first.kill().await?;

    for (spelled, said) in spellings.iter().zip(said) {
        let said = said?;
        let why = format!("{ANOTHER_RUNS}{}", spelled.display());
        assert!(said.contains(&why), "{}: {said}", spelled.display());
    }
    served
}

/// **`STOL-writer`**; decision 0057, consequences. A stol whose journal is
/// in a folder this account cannot make a file in does not start, though
/// the journal there can be written: the lock file cannot be made. It says
/// so, naming the journal and its lock file. The folder is made so as a
/// person's own folder is (`program::unwritable`), and given back after.
#[tokio::test]
async fn decision_0057_a_journal_in_a_folder_that_cannot_be_written_does_not_start() -> TestResult {
    let folder = Folder::new("unwritable")?;
    let weave = folder.weave()?;
    let kept = folder.at("kept");
    std::fs::create_dir_all(&kept)?;
    let data = kept.join("kept.journal");
    std::fs::write(&data, "")?;

    let unwritable = program::unwritable(&kept)?;
    let said = refused(&with_data(&weave, &data), &folder.0).await;
    let writable = std::fs::OpenOptions::new()
        .append(true)
        .open(&data)
        .map(drop);
    let lock_made = lock_of(&data).exists();
    drop(unwritable);

    let said = said?;
    writable?;
    assert!(!lock_made);
    let of = format!("stol: the lock file of {}, ", data.display());
    assert!(said.contains(&of), "{said}");
    assert!(
        said.contains("kept.journal.lock, cannot be made or locked: "),
        "{said}"
    );
    Ok(())
}
