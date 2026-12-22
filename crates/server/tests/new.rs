//! `stol new`, run as a process, and the weave and case it writes, run by
//! `stol check` and `stol test` (decision 0061, **`STOL-new`**).
//!
//! A weave begun by hand passes its own checks from the first commit: the
//! scaffold `stol new` writes is checked and tested at once, with no
//! command run and no wait, and a second `stol new` over it refuses and
//! says what it found.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type TestResult = Result<(), Box<dyn Error>>;

/// A folder of its own in the temporary directory, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn named(name: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("stol-new-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `stol <args>`, run in `folder`.
fn stol(folder: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_stol"))
        .args(args)
        .current_dir(folder)
        .output()
}

/// What stol printed, each `\` of a path written `/`.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace('\\', "/")
}

/// **`STOL-new`.** `stol new <name>` writes a weave `stol check` accepts
/// with no fault, one case `stol test` runs and passes, and the folders a
/// weave grows into; a second `stol new` over it refuses, says what it
/// found, and writes nothing.
#[test]
fn new_writes_a_weave_that_checks_and_tests_at_once() -> TestResult {
    let folder = Folder::named("scaffold")?;

    let made = stol(&folder.0, &["new", "club"])?;
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stderr));
    assert_eq!(text(&made.stderr), "");
    for at in [
        "club/club.stol.json",
        "club/cases/a-record-is-taken-in.json",
        "club/README.md",
        "club/leaves",
        "club/lib",
        "club/guidelines",
        "club/prompts",
    ] {
        assert!(folder.0.join(at).exists(), "{at} was not written");
        assert!(text(&made.stdout).contains(at), "{at} was not said");
    }

    let checked = stol(&folder.0, &["check", "club/club.stol.json"])?;
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stdout));
    assert_eq!(text(&checked.stdout), "");
    assert_eq!(text(&checked.stderr), "");

    let tested = stol(&folder.0, &["test", "club/cases"])?;
    assert_eq!(tested.status.code(), Some(0), "{}", text(&tested.stdout));
    let said = text(&tested.stdout);
    assert!(
        said.contains("ok      cases/a-record-is-taken-in: "),
        "{said}"
    );
    assert!(said.contains("r1: new > done  rests finished"), "{said}");
    assert!(said.ends_with("1 passed, 0 failed\n"), "{said}");

    let again = stol(&folder.0, &["new", "club"])?;
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(text(&again.stdout), "");
    assert!(
        text(&again.stderr).contains("club: a folder is already here; nothing was written"),
        "{}",
        text(&again.stderr)
    );
    Ok(())
}

/// **`STOL-new`.** A file where the folder would go is refused too, and
/// what was found is said: the status is 1 and nothing is written.
#[test]
fn new_refuses_a_file_where_the_folder_would_go() -> TestResult {
    let folder = Folder::named("a-file")?;
    std::fs::write(folder.0.join("club"), "")?;

    let refused = stol(&folder.0, &["new", "club"])?;

    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(text(&refused.stdout), "");
    assert!(
        text(&refused.stderr).contains("club: a file is already here; nothing was written"),
        "{}",
        text(&refused.stderr)
    );
    Ok(())
}

/// **`STOL-new`.** `stol new` takes one name, and `--help` says what it
/// does and exits 0: a name missing is refused before anything is written.
#[test]
fn new_takes_one_name_and_says_what_it_does() -> TestResult {
    let folder = Folder::named("usage")?;

    let helped = stol(&folder.0, &["new", "--help"])?;
    assert_eq!(helped.status.code(), Some(0));
    assert!(
        text(&helped.stdout).contains("new <NAME>"),
        "{}",
        text(&helped.stdout)
    );

    let nameless = stol(&folder.0, &["new"])?;
    assert_eq!(nameless.status.code(), Some(2));
    assert_eq!(std::fs::read_dir(&folder.0)?.count(), 0);
    Ok(())
}
