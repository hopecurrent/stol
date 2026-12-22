//! `stol new`: write the scaffold a new weave starts from.
//!
//! A weave begun by hand passes its own checks from the first commit: this
//! writes a weave `stol check` accepts with no fault, one case `stol test`
//! runs and passes with no command run and no wait, and the folders a
//! weave grows into (decision 0061, **`STOL-new`**). The scaffold arrives
//! with the weave, so the testing scaffold is there before the first line
//! of a real weave is written.
//!
//! It writes nothing that is already there: a folder or a file it would
//! write over is refused, and what it found is said. A generator that eats
//! a person's weave is worse than no generator.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The folders a weave grows into, empty and present, and what each is
/// for: the leaves a state's calls run, what they share, the guidelines a
/// weave's checks read, and the prompts a state asks a model with.
const EMPTY: [&str; 4] = ["leaves", "lib", "guidelines", "prompts"];

/// The case `stol new` writes, by its name under `cases/`: one record
/// posted to the weave, and where it goes.
const CASE: &str = "a-record-is-taken-in.json";

/// `stol new <name>`: write the scaffold in the folder `name`, and return
/// the status.
///
/// The name is the folder to write in, and the weave's name is that
/// folder's last part: `stol new club` writes `club/club.stol.json`, and
/// `stol new weaves/club` writes `weaves/club/club.stol.json`. Each path
/// written is printed to `out`, one a line, the folder first.
///
/// The status is 0 when the scaffold was written, 1 when the folder, or a
/// file where it would go, is already there and nothing was written, and 2
/// when the name is not one a folder may have or a file could not be
/// written, with the reason on `err`.
pub fn write(name: &str, out: &mut impl Write, err: &mut impl Write) -> u8 {
    let folder = Path::new(name);
    let Some(weave) = name_of(folder) else {
        // A reader that has gone is not a fault of the name.
        let _ = writeln!(err, "stol: {name}: not a name a folder may have");
        return 2;
    };
    if folder.exists() {
        let found = if folder.is_dir() {
            "a folder"
        } else {
            "a file"
        };
        let _ = writeln!(
            err,
            "stol: {name}: {found} is already here; nothing was written"
        );
        return 1;
    }
    let written = match scaffold(folder, &weave) {
        Ok(written) => written,
        Err(error) => {
            let _ = writeln!(err, "stol: {name}: {error}");
            return 2;
        }
    };
    for path in &written {
        let _ = writeln!(out, "{}", path.display());
    }
    0
}

/// The name of the folder `path`: its last part, once the path is made
/// whole. None for a path that names no folder, as `.`, `..` or the empty
/// path.
fn name_of(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().into_owned())
}

/// Write the scaffold in `folder`, named `weave`, and return each path
/// written: the folder, the weave, its case, its README, then the empty
/// folders.
fn scaffold(folder: &Path, weave: &str) -> std::io::Result<Vec<PathBuf>> {
    let file = folder.join(format!("{weave}.stol.json"));
    let case = folder.join("cases").join(CASE);
    let readme = folder.join("README.md");
    let empty = EMPTY.map(|name| folder.join(name));

    std::fs::create_dir_all(folder.join("cases"))?;
    for at in &empty {
        std::fs::create_dir_all(at)?;
    }
    std::fs::write(&file, weave_text(weave))?;
    std::fs::write(&case, case_text(weave))?;
    std::fs::write(&readme, readme_text(weave))?;

    let mut written = vec![folder.to_path_buf(), file, case, readme];
    written.extend(empty);
    Ok(written)
}

/// The weave `stol new` writes: the least that is still a whole weave, one
/// state and one way out, with the fields the real weaves use — a `why` on
/// the weave and on each state, and `rests` on the state a record comes to
/// rest in. A record posted to it goes from `new` to `done`.
///
/// The prose is the scaffold's: each `why` says what its part is for, in
/// plain words, so a person or an agent reads the weave and knows it. A
/// way out has no `why` of its own in weavecode (finding 177), so the
/// state's `why` says where its way out sends a record, as the design
/// loop's states do.
fn weave_text(weave: &str) -> String {
    let weave = json(weave);
    format!(
        r#"{{
  "$schema": "https://raw.githubusercontent.com/hopecurrent/stol/main/schema/weavecode.schema.json",
  "weavecode": 0.1,
  "why": "{weave} takes a record in and lets it rest: the least weave that runs, to grow into the weave you mean.",
  "start": "new",
  "state": {{
    "new": {{
      "why": "A record that was just posted, and nothing has been done with it yet; its one way out sends it on to done, where it rests.",
      "move": [{{ "go": "done" }}]
    }},
    "done": {{
      "why": "The record has been taken in, and the weave has nothing more to do with it.",
      "rests": "finished"
    }}
  }}
}}
"#
    )
}

/// The one case `stol new` writes: a record posted to the weave, and the
/// trace it makes, in the shape `stol test` reads. It names its weave from
/// its own folder, as the real cases do.
fn case_text(weave: &str) -> String {
    let weave = json(weave);
    format!(
        r#"{{ "weave": "../{weave}.stol.json",
  "why": "A record posted to the weave goes from its start to where it rests.",
  "post": [ {{"id": "r1"}} ],
  "expect": {{ "r1": {{"trace": ["new", "done"], "rests": "finished"}} }} }}
"#
    )
}

/// The README `stol new` writes: what the weave is, the layout, and how to
/// check and run it. It says which folders are empty, since git carries no
/// empty folder.
fn readme_text(weave: &str) -> String {
    format!(
        r#"# {weave}

`{weave}` is a weave: one file of weavecode a stol reads, holds records
for, and moves as the file says. This is the scaffold `stol new` wrote,
and the least weave that runs: a record posted to it goes from `new` to
`done`, where it rests `finished`. Grow it.

## What is here

| path | what it is |
|---|---|
| `{weave}.stol.json` | the weave |
| `cases/` | the cases `stol test` runs: one JSON file a case |
| `leaves/` | the command of each call the weave names, one file a call (empty) |
| `lib/` | what the leaves share, a script or a library (empty) |
| `guidelines/` | the guidelines a weave's checks read (empty) |
| `prompts/` | the prompt of each state that asks a model (empty) |

`leaves/`, `lib/`, `guidelines/` and `prompts/` are empty. Git carries no
empty folder, so they are here for you to fill, and this table says what
each is for.

## Check it, and run it

```sh
stol check {weave}.stol.json
stol test cases
stol {weave}.stol.json
```

`stol check` prints every fault and exits 0 when there is none. `stol
test` runs each case with no command run and no wait. `stol
{weave}.stol.json` serves the weave on 127.0.0.1:3000: post a record to
it, and read what it holds.

```sh
curl -X POST localhost:3000/records -H 'content-type: application/json' -d '{{"id":"r1"}}'
curl localhost:3000/records
```

## The language

A weave is written in weavecode. [The guide](https://github.com/hopecurrent/stol/blob/main/guides/weavecode.md)
says the language, and the `$schema` at the top of the weave gives an
editor completion. A weave's file ends in `.stol.json`.
"#
    )
}

/// `weave` as it is written inside a JSON string: `\` and `"` escaped, so
/// a name with either in it still writes a weave and a case that parse.
fn json(weave: &str) -> String {
    weave.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
#[path = "new/tests.rs"]
mod tests;
