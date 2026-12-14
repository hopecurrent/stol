//! `stol --version`, run as a process.
//!
//! **`STOL-version`.** The binary says which build it is: `stol`, a space
//! and the build, on one line, and exits 0. The build is the workspace's
//! version and, when the build was told its commit, `+` and twelve
//! characters of it: what the health reply says in `releaseId`.

use std::error::Error;
use std::process::Command;

use stol_host::serve::release_id;

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

/// **`STOL-version`.** `stol --version` and `stol -V` each print `stol
/// <build>` on standard output, nothing on standard error, and exit 0. The
/// build starts with the workspace's version, and is the health reply's
/// `releaseId`.
#[test]
fn stol_version_prints_the_name_and_the_build_and_exits_0() -> TestResult {
    for flag in ["--version", "-V"] {
        let output = Command::new(env!("CARGO_BIN_EXE_stol"))
            .arg(flag)
            .output()?;

        assert_eq!(output.status.code(), Some(0), "{flag}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("stol {}\n", release_id()),
            "{flag}"
        );
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{flag}");
    }
    assert!(release_id().starts_with(env!("CARGO_PKG_VERSION")));
    Ok(())
}
