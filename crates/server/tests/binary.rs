//! The `stol` binary, run as a process: `stol --host <file>`, and
//! `stol <weave.json>`.
//!
//! **`STOL-host`.** One threading tells the binary everything. The
//! process here is the real one, started with that flag and nothing else,
//! serving a stol that exists only as a weave file; it is talked to
//! over HTTP and stopped as a process is stopped, by a request to terminate.

use std::error::Error;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use serde_json::json;
use stol_host::AsItStands;
use stol_server::http::RECORDS_PATH;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

/// A file in the temporary directory, removed when dropped.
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
    }
}

/// Whether the process `id` is still there.
fn alive(id: i32) -> bool {
    kill(Pid::from_raw(id), None).is_ok()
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
    let command = format!("sleep 60 & echo $! >>{}; wait", ids.0.display());
    let document = json!({
        "weave": weave.0,
        "port": 0,
        "leaves": { "ask": { "command": command, "limit": "5m" } }
    });
    let document = Scratch::holding("host.json", &document.to_string())?;

    let mut process = Command::new(env!("CARGO_BIN_EXE_stol"))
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
    let mut sleeping = None;
    for _ in 0..2_000 {
        let written = std::fs::read_to_string(&ids.0).unwrap_or_default();
        if written.ends_with('\n') {
            sleeping = written.trim().parse::<i32>().ok();
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let sleeping = sleeping.ok_or("the command never started")?;
    assert!(alive(sleeping));

    let id = process.id().ok_or("the process has no ID")?;
    kill(Pid::from_raw(i32::try_from(id)?), Signal::SIGTERM)?;
    let status = tokio::time::timeout(Duration::from_secs(20), process.wait()).await??;

    assert!(status.success(), "{status}");
    let mut gone = false;
    for _ in 0..2_000 {
        gone = !alive(sleeping);
        if gone {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(gone, "process {sleeping} outlived the host");
    Ok(())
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
    use std::os::unix::fs::PermissionsExt;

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
    let check = folder.join("leaves").join("check");
    std::fs::write(&check, "#!/bin/sh\ngrep -q '\"ok\":true'\n")?;
    std::fs::set_permissions(&check, std::fs::Permissions::from_mode(0o755))?;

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
                    "run": format!("echo ran >>'{}'; sleep 2", ran.0.display()),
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

    let (_process, base) = listening(&args).await?;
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

/// **`STOL-stop-with-stdin`.** A program starts a stol with
/// `--stop-with-stdin` and a pipe to it, and is killed outright, so it can
/// send no signal: the stol ends all the same, and so does the command it
/// was running. Without the flag a stol outlives the end of its standard
/// input: every other test here runs one so.
#[tokio::test]
async fn stol_stop_with_stdin_ends_with_the_program_that_started_it() -> TestResult {
    let ids = Scratch::new("parent-ids");
    let pipe = Scratch::new("parent-pipe");
    let weave = Scratch::holding(
        "parent-weave.json",
        &json!({
            "weavecode": 0.1,
            "start": "asked",
            "state": {
                "asked": {
                    "run": format!("sleep 60 & echo $! >>'{}'; wait", ids.0.display()),
                    "move": [{ "completed": "answered" }]
                },
                "answered": {}
            }
        })
        .to_string(),
    )?;
    // The program that starts the stol: a shell that holds the pipe's other
    // end, says the stol's process ID and waits.
    let script = r#"mkfifo "$2"
        "$1" "$3" --port 0 --stop-with-stdin <"$2" &
        exec 3>"$2"
        echo "process $!"
        wait"#;
    let mut parent = Command::new("sh")
        .args(["-c", script, "sh", env!("CARGO_BIN_EXE_stol")])
        .args([&pipe.0, &weave.0])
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
            stol = Some(id.parse::<i32>()?);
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
    let mut sleeping = None;
    for _ in 0..2_000 {
        let written = std::fs::read_to_string(&ids.0).unwrap_or_default();
        if written.ends_with('\n') {
            sleeping = written.trim().parse::<i32>().ok();
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let sleeping = sleeping.ok_or("the command never started")?;
    assert!(alive(stol) && alive(sleeping));

    parent.kill().await?;

    for _ in 0..2_000 {
        if !alive(stol) && !alive(sleeping) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let left = (alive(stol), alive(sleeping));
    for id in [stol, sleeping] {
        let _ = kill(Pid::from_raw(id), Signal::SIGKILL);
    }
    Err(format!("outlived the program that started it (stol, command): {left:?}").into())
}

/// **`STOL-writer`.** A second stol started over the file another keeps its
/// records in does not start, and says why in words; the first serves on.
/// Once the first has ended, by a kill too, a stol starts over the file.
#[tokio::test]
async fn stol_writer_a_second_stol_over_one_file_does_not_start() -> TestResult {
    let data = Scratch::new("shared-data");
    let weave = Scratch::holding(
        "shared-weave.json",
        r#"{ "weavecode": 0.1, "start": "held", "state": { "held": {} } }"#,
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
        .kill_on_drop(true)
        .output();
    let second = tokio::time::timeout(Duration::from_secs(20), second).await??;
    assert!(!second.status.success());
    let stderr = String::from_utf8_lossy(&second.stderr);
    let why = format!(
        "stol: another stol is running with its records in {}",
        data.0.display()
    );
    assert!(stderr.contains(&why), "{stderr}");

    let posted = reqwest::Client::new()
        .post(format!("{base}{RECORDS_PATH}"))
        .json(&json!({}))
        .send()
        .await?;
    assert_eq!(posted.status().as_u16(), 201);
    first.kill().await?;
    listening(&args).await?;
    Ok(())
}
