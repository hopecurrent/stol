//! A program a test can run, made from a script's text; whether a process a
//! script started is still there; and a running program asked to stop.
//!
//! **Decision 0054, points 5 and 7.** This file and the seam's own tests
//! (`crates/server/tests/system.rs`) are the only test code that names a
//! system. Every other test makes a program here, and writes no `#!` and
//! no mode of its own.
//!
//! - **A program** ([`program`]) is the script's text after a first line
//!   `#!/bin/sh`, in a file, given an execute bit, which Unix runs it by
//!   and Windows does not ask for. On Unix it is run as it is. On Windows a
//!   file can be run when it is a file, and
//!   one whose name does not end `.exe`, `.com`, `.cmd` or `.bat` is started with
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
//! - **A script a person runs by its name** from a `sh`, as
//!   `adapters/clickhouse/setup` ([`by_name`]), is run so: the program its
//!   `#!` names reads it, on every system. A test never starts `bash` by
//!   that name itself: Windows looks for a program in its own folder,
//!   `System32`, before the `PATH`, and the `bash` there runs Linux in WSL.
//! - **A process a script started** is named by the ID the script's `sh`
//!   gave it (`$!`, `$$`), and [`alive`] asks a `sh` whether it is still
//!   there: the IDs a `sh` gives are the ones a `sh` knows, on every
//!   system.
//! - **A program asked to stop** ([`stoppable`], [`ask_to_stop`]) is told
//!   the way a person tells it: on Unix a request to terminate, `SIGTERM`;
//!   on Windows Ctrl-Break, sent to the program's own process group,
//!   which it was started in for that.
//! - **A folder this account cannot make a file in** ([`unwritable`]) is
//!   made so as a person's own folder is, and given back when dropped: on
//!   Unix its write bits are taken away; on Windows the account is denied,
//!   on that folder alone, the rights to add a file and a folder to it,
//!   with Windows' own `icacls`. What the folder holds is left as it was.
//!
//! - **A program is made once, whole, and never written while it runs**
//!   ([`made`]): a `sh` started for it writes it beside its place, gives it
//!   an execute bit and moves it there. On Linux a file that a process has
//!   open to write cannot be run ("Text file busy"), and every process a
//!   test process starts holds, until it runs its own program, whatever
//!   that test process had open at that moment: so this process never
//!   opens a program to write, and a program running is replaced, never
//!   written.
//!
//! Each test file includes this one by its path, as `support/contract.rs`
//! is included.

// Each test file uses its own part of this.
#![allow(dead_code)]

use std::env::consts::EXE_SUFFIX;
use std::ffi::OsStr;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::{Child, Command};

/// Write `script` to the file `path` as a program a test can run: started
/// by a stol, as a leaf file is, or by `sh`, by its path or as a name on
/// the `PATH`. The script is read by `sh` on every system.
pub fn program(path: impl AsRef<Path>, script: &str) -> io::Result<()> {
    let text = format!("#!/bin/sh\n{script}\n");
    made(path.as_ref(), Stdio::piped(), Some(text.as_bytes()))
}

/// Make the program `path` from what a `sh` started for it reads on its
/// standard input, `from`, with `text` written there when it is given:
/// written as `<path>.new`, given an execute bit, and moved to `path`. This
/// process never has the program open to write (see the top of this file),
/// and a program already at `path` is replaced, not written.
fn made(path: &Path, from: Stdio, text: Option<&[u8]>) -> io::Result<()> {
    let mut maker = std::process::Command::new("sh")
        .args([
            "-c",
            r#"cat >"$MADE.new" && chmod 755 "$MADE.new" && mv -f "$MADE.new" "$MADE""#,
        ])
        .env("MADE", path)
        .stdin(from)
        .spawn()?;
    if let Some(mut stdin) = maker.stdin.take() {
        stdin.write_all(text.unwrap_or_default())?;
    }
    let status = maker.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{} could not be made: {status}",
            path.display()
        )))
    }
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
    // The script first, so nothing runs the program before its script is
    // there.
    std::fs::write(script_of(&found), format!("{arguments}{script}\n"))?;
    copied(stand_in, &found)?;
    Ok(found)
}

/// Make the program `to` a copy of the program `from`, as [`made`] makes
/// one: this process never has it open to write.
pub fn copied(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    made(to.as_ref(), Stdio::from(std::fs::File::open(from)?), None)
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

/// The command that runs the script `path` as a person runs it from a
/// `sh`, by its name: the program its first line `#!` names reads it, as
/// `bash` reads a script written for `bash`, on every system. The arguments
/// added to the command are the script's.
pub fn by_name(path: impl AsRef<Path>) -> std::process::Command {
    let mut command = std::process::Command::new("sh");
    command.args(["-c", r#"exec "$0" "$@""#]).arg(path.as_ref());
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

/// Which of the processes `ids`, as a script's `sh` gave them, are still
/// there: one `sh` asks of them all, as [`alive`] asks of one, so the
/// answer takes one `sh`'s start however many there are.
pub fn living(ids: &[String]) -> Vec<String> {
    let output = std::process::Command::new("sh")
        .args([
            "-c",
            r#"for id; do kill -0 "$id" 2>/dev/null && echo "$id"; done; exit 0"#,
            "sh",
        ])
        .args(ids.iter().map(|id| id.trim()))
        .output();
    output.map_or_else(
        |_| Vec::new(),
        |output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_string)
                .collect()
        },
    )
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

/// A folder this account cannot make a file or a folder in, made so by
/// [`unwritable`], until this is dropped.
pub struct Unwritable {
    /// The folder.
    folder: PathBuf,
    /// The account denied, as Windows names it: its security identifier.
    #[cfg(windows)]
    account: String,
}

/// Make `folder` one this account cannot make a file or a folder in, as a
/// person's own folder can be, until what is returned is dropped: on Unix
/// its write bits are taken away. The files it holds can still be written.
///
/// # Errors
///
/// When the folder cannot be made so, or this account can still make a
/// file in it afterwards, as `root` can in every folder.
#[cfg(unix)]
pub fn unwritable(folder: impl AsRef<Path>) -> io::Result<Unwritable> {
    use std::os::unix::fs::PermissionsExt;
    let folder = folder.as_ref().to_path_buf();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555))?;
    Unwritable { folder }.checked()
}

/// Make `folder` one this account cannot make a file or a folder in, as a
/// person's own folder can be, until what is returned is dropped: on
/// Windows the account is denied, on that folder alone and not on what it
/// holds, the rights to add a file (`WD`) and a folder (`AD`) to it, by
/// Windows' own `icacls`. The files it holds can still be written, and the
/// folder can still be deleted: the right to delete what it holds is not
/// denied.
///
/// # Errors
///
/// When this account's identifier cannot be read, `icacls` fails, or this
/// account can still make a file in the folder afterwards.
#[cfg(windows)]
pub fn unwritable(folder: impl AsRef<Path>) -> io::Result<Unwritable> {
    // `whoami /user /fo csv /nh` prints `"<domain>\<name>","<SID>"`.
    let output = std::process::Command::new(windows_program("whoami"))
        .args(["/user", "/fo", "csv", "/nh"])
        .output()?;
    let said = String::from_utf8_lossy(&output.stdout);
    let account = said
        .trim()
        .rsplit(',')
        .next()
        .map(|field| field.trim_matches('"').to_string())
        .filter(|field| field.starts_with("S-"))
        .ok_or_else(|| io::Error::other(format!("whoami named no account: {said}")))?;
    let folder = folder.as_ref().to_path_buf();
    icacls(&folder, &["/deny", &format!("*{account}:(WD,AD)")])?;
    Unwritable { folder, account }.checked()
}

/// The program `name` in Windows' own folder, `System32`, so that a
/// program of the same name on the `PATH`, as Git's, is not the one run.
#[cfg(windows)]
fn windows_program(name: &str) -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(
        || PathBuf::from(name),
        |root| {
            Path::new(&root)
                .join("System32")
                .join(format!("{name}.exe"))
        },
    )
}

/// Run Windows' `icacls` on `folder` with `arguments`.
#[cfg(windows)]
fn icacls(folder: &Path, arguments: &[&str]) -> io::Result<()> {
    let output = std::process::Command::new(windows_program("icacls"))
        .arg(folder)
        .args(arguments)
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "icacls {} {arguments:?}: {}",
            folder.display(),
            String::from_utf8_lossy(&output.stdout)
        )))
    }
}

impl Unwritable {
    /// This, when no file can be made in the folder; else the folder given
    /// back and an error.
    fn checked(self) -> io::Result<Self> {
        let probe = self.folder.join("stol-test-probe");
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(made) => {
                drop(made);
                let _ = std::fs::remove_file(&probe);
                Err(io::Error::other(format!(
                    "{} could not be made a folder this account cannot write in",
                    self.folder.display()
                )))
            }
            Err(_) => Ok(self),
        }
    }
}

impl Drop for Unwritable {
    /// The folder given back: on Unix its write bit, for its owner.
    #[cfg(unix)]
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.folder, std::fs::Permissions::from_mode(0o755));
    }

    /// The folder given back: on Windows the denial removed.
    #[cfg(windows)]
    fn drop(&mut self) {
        let _ = icacls(&self.folder, &["/remove:d", &format!("*{}", self.account)]);
    }
}
