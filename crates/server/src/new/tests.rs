//! `stol new` called in this process, handed its writers.

use super::*;

/// A folder of its own in the temporary directory, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn named(name: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("stol-new-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Ok(Self(path))
    }

    /// The name `stol new` is given for this folder: its path.
    fn name(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What `write` printed to stdout and stderr, and the status it returned.
/// Each `\` of a path on stdout is written `/`, as a test writes a path.
fn written(name: &str) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = write(name, &mut out, &mut err);
    let out = String::from_utf8_lossy(&out).replace('\\', "/");
    let err = String::from_utf8_lossy(&err).into_owned();
    (status, out, err)
}

/// **`STOL-new`.** The weave `stol new` writes is one `stol check`
/// accepts: no fault, and no warning either.
#[test]
fn new_the_written_weave_has_no_fault() {
    let text = weave_text("club");

    assert!(stol_tools::check::check(&text).is_empty(), "{text}");
    assert!(stol_tools::check::warnings(&text).is_empty(), "{text}");
}

/// **`STOL-new`.** The weave's name is the folder's last part, whatever
/// the path above it; a path that names no folder has none.
#[test]
fn new_the_name_is_the_folders_last_part() {
    assert_eq!(name_of(Path::new("club")).as_deref(), Some("club"));
    assert_eq!(name_of(Path::new("weaves/club")).as_deref(), Some("club"));
    assert_eq!(name_of(Path::new("club/")).as_deref(), Some("club"));
    assert_eq!(name_of(Path::new(".")), None);
    assert_eq!(name_of(Path::new("..")), None);
    assert_eq!(name_of(Path::new("")), None);
}

/// **`STOL-new`.** A name with a `"` or a `\` still writes a weave and a
/// case that parse: each is escaped where it is written.
#[test]
fn new_escapes_a_name_in_a_json_string() {
    assert_eq!(json(r#"a"b"#), r#"a\"b"#);
    assert_eq!(json(r"a\b"), r"a\\b");
    assert!(serde_json::from_str::<serde_json::Value>(&weave_text(r#"a"b"#)).is_ok());
    assert!(serde_json::from_str::<serde_json::Value>(&case_text(r#"a"b"#)).is_ok());
}

/// **`STOL-new`.** The scaffold is written: the weave, its case, the
/// README, and the folders a weave grows into, each path said on stdout,
/// and the status is 0.
#[test]
fn new_writes_the_scaffold() -> std::io::Result<()> {
    let folder = Folder::named("written")?;
    let weave = folder.0.file_name().unwrap_or_default().to_string_lossy();
    let file = format!("{weave}.stol.json");

    let (status, out, err) = written(&folder.name());

    assert_eq!((status, err.as_str()), (0, ""));
    for at in [
        file.as_str(),
        "cases/a-record-is-taken-in.json",
        "README.md",
        "leaves",
        "lib",
        "guidelines",
        "prompts",
    ] {
        assert!(folder.0.join(at).exists(), "{at} was not written");
        assert!(out.contains(at), "{at} was not said in {out}");
    }
    Ok(())
}

/// **`STOL-new`.** A folder that is already there is refused, what was
/// found is said, and nothing is written: the status is 1.
#[test]
fn new_refuses_a_folder_that_is_already_here() -> std::io::Result<()> {
    let folder = Folder::named("here")?;
    std::fs::create_dir_all(&folder.0)?;

    let (status, out, err) = written(&folder.name());

    assert_eq!((status, out.as_str()), (1, ""));
    assert!(err.contains("a folder is already here"), "{err}");
    assert!(!folder.0.join("README.md").exists());
    Ok(())
}

/// **`STOL-new`.** A file where the folder would go is refused too, and
/// what was found is said.
#[test]
fn new_refuses_a_file_that_is_already_here() -> std::io::Result<()> {
    let folder = Folder::named("a-file")?;
    std::fs::create_dir_all(&folder.0)?;
    let file = folder.0.join("club");
    std::fs::write(&file, "")?;

    let (status, out, err) = written(&file.to_string_lossy());

    assert_eq!((status, out.as_str()), (1, ""));
    assert!(err.contains("a file is already here"), "{err}");
    Ok(())
}

/// **`STOL-new`.** A path that names no folder is refused, and the status
/// is 2.
#[test]
fn new_refuses_a_path_that_names_no_folder() {
    let (status, out, err) = written(".");

    assert_eq!((status, out.as_str()), (2, ""));
    assert!(err.contains("not a name a folder may have"), "{err}");
}

/// **`STOL-new`.** A folder that cannot be made — here, under a file — is
/// refused, and the status is 2.
#[test]
fn new_a_folder_that_cannot_be_made_is_refused() -> std::io::Result<()> {
    let folder = Folder::named("under-a-file")?;
    std::fs::create_dir_all(&folder.0)?;
    let file = folder.0.join("a-file");
    std::fs::write(&file, "")?;
    let name = file.join("club").to_string_lossy().into_owned();

    let (status, out, err) = written(&name);

    assert_eq!((status, out.as_str()), (2, ""));
    assert!(err.starts_with(&format!("stol: {name}: ")), "{err}");
    Ok(())
}
