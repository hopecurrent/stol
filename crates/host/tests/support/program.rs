//! A program a test can run, made from a script's text; whether a process a
//! script started is still there; and a running program asked to stop.
//!
//! **Decision 0054, points 5 and 7.** This file and the seam's own tests
//! (`crates/server/tests/system.rs`) are the only test code that names a
//! system. Every other test makes a program here, and writes no `#!` and
//! no mode of its own.
//!
//! - **A program** ([`program`]) is the script's text after a first line
//!   `#!/bin/sh`, in a file. On Unix the file is given an execute bit, and
//!   is run as it is. On Windows a file can be run when it is a file, and
//!   one whose name does not end `.exe`, `.cmd` or `.bat` is started with
//!   `sh` (decision 0054, point 5): the file is left as it is written, so
//!   a test that runs it runs that rule, the one a stol runs a leaf file
//!   by. A `sh` that runs it by its name reads the `#!` on either system.
//! - **A program found by its name on the `PATH`** by a program that is
//!   not `sh`, as stol finds `docker` ([`on_path`]), is the stand-in
//!   (`stand-in.rs`, beside this file), copied under that name with the
//!   ending this system gives a program, `.exe` on Windows and none on
//!   Unix, beside the script it runs. The system finds it by the rule it
//!   finds the real program by: Windows finds a name on the `PATH` only
//!   as an `.exe`, so a script there is never found. A program found by
//!   `sh` is made with [`program`]: `sh` finds a script by its name on
//!   every system.
//! - **A process a script started** is named by the ID the script's `sh`
//!   gave it (`$!`, `$$`), and [`alive`] asks a `sh` whether it is still
//!   there: the IDs a `sh` gives are the ones a `sh` knows, on every
//!   system.
//! - **A program asked to stop** ([`stoppable`], [`ask_to_stop`]) is told
//!   the way a person tells it: on Unix a request to terminate, `SIGTERM`;
//!   on Windows Ctrl-Break, sent to the program's own process group,
//!   which it was started in for that.
//!
//! Each test file includes this one by its path, as `support/contract.rs`
//! is included.

// Each test file uses its own part of this.
#![allow(dead_code)]

use std::env::consts::EXE_SUFFIX;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use tokio::process::{Child, Command};

/// Write `script` to the file `path` as a program a test can run: started
/// by a stol, as a leaf file is, or by `sh`, by its path or as a name on
/// the `PATH`. The script is read by `sh` on every system.
pub fn program(path: impl AsRef<Path>, script: &str) -> io::Result<()> {
    let path = path.as_ref();
    std::fs::write(path, format!("#!/bin/sh\n{script}\n"))?;
    runnable(path)
}

/// The variable that says how many arguments the stand-in was handed.
pub const ARGUMENTS: &str = "STAND_IN_ARGUMENTS";

/// The start of the name of the variable that holds each argument the
/// stand-in was handed, followed by its place, the first `0`.
pub const ARGUMENT: &str = "STAND_IN_ARGUMENT_";

/// Make `name` a program in `folder` that is found by that name on a
/// `PATH` that holds `folder`, as the program it stands in for is: a copy
/// of `stand_in`, the stand-in cargo builds for the tests
/// (`env!("CARGO_BIN_EXE_stand-in")`), named `name` with this system's
/// ending for a program. Run, it runs `script` with `sh`, handed its
/// arguments as `"$@"` and nothing else of its own, on its standard input,
/// output and error, and ends as the script ends. Its path is returned: a
/// list that names it starts it as it is, a program of this system.
pub fn on_path(
    stand_in: impl AsRef<Path>,
    folder: impl AsRef<Path>,
    name: &str,
    script: &str,
) -> io::Result<PathBuf> {
    let found = folder.as_ref().join(format!("{name}{EXE_SUFFIX}"));
    std::fs::copy(stand_in, &found)?;
    // Each argument is set into `"$@"` from its variable, which is then
    // unset, so the script and what it runs see only what they were
    // handed.
    let arguments = format!(
        "set --\n\
         at=0\n\
         while [ \"$at\" -lt \"${{{ARGUMENTS}:-0}}\" ]; do\n\
         eval \"set -- \\\"\\$@\\\" \\\"\\${{{ARGUMENT}$at}}\\\"\"\n\
         unset \"{ARGUMENT}$at\"\n\
         at=$((at + 1))\n\
         done\n\
         unset {ARGUMENTS} at\n"
    );
    std::fs::write(script_of(&found), format!("{arguments}{script}\n"))?;
    Ok(found)
}

/// The script the stand-in at `program` runs: `<its name>.sh` beside it,
/// its name without this system's ending for a program.
pub fn script_of(program: &Path) -> PathBuf {
    let name = program
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = name.strip_suffix(EXE_SUFFIX).unwrap_or(&name);
    program.with_file_name(format!("{name}.sh"))
}

/// Give the file at `path` an execute bit: a file Unix runs.
#[cfg(unix)]
fn runnable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

/// Windows runs any file that is a file (decision 0054, point 5): there is
/// nothing to give it.
#[cfg(windows)]
fn runnable(path: &Path) -> io::Result<()> {
    if path.is_file() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{} is not a file",
            path.display()
        )))
    }
}

/// The command that starts the program file `path`, a script with a
/// first line `#!`, as a stol starts a leaf file: on Unix as it is.
#[cfg(unix)]
pub fn started(path: impl AsRef<Path>) -> std::process::Command {
    std::process::Command::new(path.as_ref())
}

/// The command that starts the program file `path`, a script with a
/// first line `#!`, as a stol starts a leaf file: on Windows, whose own
/// way to start a file reads no `#!`, by `sh` (decision 0054, point 5).
#[cfg(windows)]
pub fn started(path: impl AsRef<Path>) -> std::process::Command {
    let mut command = std::process::Command::new("sh");
    command.arg(path.as_ref());
    command
}

/// `path` as one word of a `sh` line, quoted so that nothing in it is
/// read by `sh`: a path on Windows holds `\`, which `sh` reads unquoted.
pub fn word(path: impl AsRef<Path>) -> String {
    let path = path.as_ref().to_string_lossy();
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// Whether the process `id`, as a script's `sh` gave it, is still there: a
/// `sh` is asked, with `kill -0`, which sends nothing.
pub fn alive(id: &str) -> bool {
    let id = id.trim();
    !id.is_empty()
        && std::process::Command::new("sh")
            .args(["-c", r#"kill -0 "$1" 2>/dev/null"#, "sh", id])
            .status()
            .is_ok_and(|status| status.success())
}

/// End the process `id`, as a script's `sh` gave it, at once: what a test
/// leaves behind when it fails.
pub fn end(id: &str) {
    let _ = std::process::Command::new("sh")
        .args(["-c", r#"kill -KILL "$1" 2>/dev/null"#, "sh", id.trim()])
        .status();
}

/// Wait, for a bounded time, until the process `id`, as a script's `sh`
/// gave it, is gone.
pub async fn gone(id: &str) -> bool {
    for _ in 0..1_000 {
        if !alive(id) {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    false
}

/// The command that starts `program` so that [`ask_to_stop`] can reach
/// it: on Unix as it is.
#[cfg(unix)]
pub fn stoppable(program: impl AsRef<OsStr>) -> Command {
    Command::new(program)
}

/// The command that starts `program` so that [`ask_to_stop`] can reach
/// it: on Windows in a process group of its own, which Ctrl-Break is sent
/// to, and with a console of its own, with no window, which the sender
/// attaches to. A program with no console hears no Ctrl-Break.
#[cfg(windows)]
pub fn stoppable(program: impl AsRef<OsStr>) -> Command {
    /// `CREATE_NEW_PROCESS_GROUP`.
    const OWN_GROUP: u32 = 0x0000_0200;
    /// `CREATE_NO_WINDOW`: a console of its own, not shown.
    const OWN_CONSOLE: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command.creation_flags(OWN_GROUP | OWN_CONSOLE);
    command
}

/// Ask the running program `child`, started by [`stoppable`], to stop, as
/// a person would: on Unix a request to terminate.
#[cfg(unix)]
pub async fn ask_to_stop(child: &Child) -> io::Result<()> {
    let id = child
        .id()
        .ok_or_else(|| io::Error::other("the program has ended"))?;
    let status = Command::new("kill")
        .args(["-TERM", &id.to_string()])
        .status()
        .await?;
    sent(status.success())
}

/// Ask the running program `child`, started by [`stoppable`], to stop, as
/// a person would: on Windows Ctrl-Break, sent to the program's process
/// group on its console. No safe call of this workspace sends one, so
/// PowerShell, which every Windows has, sends it with Windows' own calls.
#[cfg(windows)]
pub async fn ask_to_stop(child: &Child) -> io::Result<()> {
    /// The sender: it leaves its own console, attaches to the program's,
    /// ignores Ctrl-C there, and sends Ctrl-Break (`1`) to the program's
    /// group, whose ID is the program's.
    const SEND: &str = r#"
$id = [uint32]$args[0]
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class CtrlBreak {
    [DllImport("kernel32.dll")] public static extern bool FreeConsole();
    [DllImport("kernel32.dll")] public static extern bool AttachConsole(uint id);
    [DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool add);
    [DllImport("kernel32.dll")] public static extern bool GenerateConsoleCtrlEvent(uint ctrl, uint group);
}
'@
[void][CtrlBreak]::FreeConsole()
if (-not [CtrlBreak]::AttachConsole($id)) { exit 2 }
[void][CtrlBreak]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
if (-not [CtrlBreak]::GenerateConsoleCtrlEvent(1, $id)) { exit 3 }
"#;
    let id = child
        .id()
        .ok_or_else(|| io::Error::other("the program has ended"))?;
    let status = Command::new("powershell")
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("& {{{SEND}}} {id}"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await?;
    sent(status.success())
}

/// Whether the request was sent.
fn sent(success: bool) -> io::Result<()> {
    if success {
        Ok(())
    } else {
        Err(io::Error::other("the request to stop could not be sent"))
    }
}
