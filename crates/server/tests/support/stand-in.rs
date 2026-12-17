//! The stand-in: a program a test puts on a `PATH` in place of another,
//! found by that program's name the way the system finds it
//! (`program::on_path`, beside this file).
//!
//! Run, it runs the script `<its name>.sh` beside it with `sh`, on the
//! standard input, output and error it was given, and ends with the
//! script's status. Its arguments reach the script as `"$@"`, through the
//! environment (`program::ARGUMENTS`), not the command line: on Windows
//! Git's `sh` reads its command line again, and an argument with no space
//! loses its single quotes and has its wildcards expanded (finding 158). A
//! stand-in hands on exactly what it was handed.
//!
//! It is a binary target of `stol-server`, so its tests reach it as
//! `env!("CARGO_BIN_EXE_stand-in")`. It is never released: a release, the
//! host image and the README each build `--bin stol` alone.

#[path = "program.rs"]
mod program;

/// Run the script, and end as it ended; a script that could not be started
/// ends this with status 127, as `sh` ends for a command it cannot find.
fn main() {
    let code = match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("stand-in: the script could not be run: {error}");
            127
        }
    };
    std::process::exit(code);
}

/// Run the script beside this program with `sh`, handed this program's
/// arguments: its exit status.
fn run() -> std::io::Result<i32> {
    let script = program::script_of(&std::env::current_exe()?);
    let mut command = std::process::Command::new("sh");
    command.arg(&script);
    let mut count = 0;
    for (place, argument) in std::env::args_os().skip(1).enumerate() {
        command.env(format!("{}{place}", program::ARGUMENT), argument);
        count = place + 1;
    }
    command.env(program::ARGUMENTS, count.to_string());
    let status = command.status()?;
    // A script ended by a signal has no status: it failed.
    Ok(status.code().unwrap_or(1))
}
