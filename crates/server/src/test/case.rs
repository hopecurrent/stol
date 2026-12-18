//! A case: one JSON file that says everything that comes to a weave from
//! outside, and where each record must go (decision 0042, points 2 to 4).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value};
use stol_engine::Rests;
use stol_host::ask::Failed;

/// One case, as its file writes it. A key it does not know is refused.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Case {
    /// The weave's file, from the case's folder; [`weave_of`] finds it
    /// when the case names none.
    pub weave: Option<String>,
    /// One sentence: what the case shows.
    pub why: String,
    /// The records posted, in order. Each has an `id`.
    pub post: Vec<Value>,
    /// How each command and each ask ends: `answers.<command>.<record's
    /// id>` is a list, one answer for each call of that command for that
    /// record; `answers.<model>.<record's id>`, for each ask of that model,
    /// by the name the weave asks (`STOL-ask-stand-in`).
    #[serde(default)]
    pub answers: BTreeMap<String, BTreeMap<String, Vec<Answer>>>,
    /// For each record's `id`, where it must go.
    pub expect: BTreeMap<String, Expect>,
}

/// How one call of a command ends, every key left out or one of the
/// first four; or how one ask ends, with `reply`, `ended` or `recorded`
/// (decision 0058, point 24; decision 0059, point 18).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Answer {
    /// Fields laid over the record, which is then what the command prints.
    pub set: Option<Map<String, Value>>,
    /// Records posted to the same stol before the command ends.
    pub post: Option<Vec<Value>>,
    /// What the command writes on its standard error.
    pub stderr: Option<String>,
    /// The status the command exits with; 0 when left out.
    pub exit: Option<i32>,
    /// The reply's text: the ask completed.
    pub reply: Option<String>,
    /// The reply's `usage`, beside `reply`.
    pub usage: Option<Value>,
    /// How the ask failed: one of the nine words. **`STOL-ended`.** Or how
    /// the command ended without an exit, in place of `exit`: `timeout`,
    /// `unstarted` or `restarted` (decision 0060, point 6).
    pub ended: Option<String>,
    /// The answer's status, beside `ended`.
    pub status: Option<u16>,
    /// How many seconds the service said to wait, beside `ended`.
    pub wait: Option<u64>,
    /// A recorded reply, by its path from the case's folder, read through
    /// the host's own reading.
    pub recorded: Option<String>,
}

impl Answer {
    /// The keys of a command's answer it writes, in the order a case writes
    /// them.
    pub fn command_keys(&self) -> Vec<&'static str> {
        let written = [
            ("set", self.set.is_some()),
            ("post", self.post.is_some()),
            ("stderr", self.stderr.is_some()),
            ("exit", self.exit.is_some()),
        ];
        keys(&written)
    }

    /// The keys of an ask's answer it writes, in the order a case writes
    /// them.
    pub fn ask_keys(&self) -> Vec<&'static str> {
        let written = [
            ("reply", self.reply.is_some()),
            ("usage", self.usage.is_some()),
            ("ended", self.ended.is_some()),
            ("status", self.status.is_some()),
            ("wait", self.wait.is_some()),
            ("recorded", self.recorded.is_some()),
        ];
        keys(&written)
    }

    /// Why this answer is not one, as an answer for an ask: none when it
    /// is one of `reply` with `usage`, `ended` with `status` and `wait`,
    /// or `recorded` alone, with `ended` one of the nine words.
    fn not_an_ask(&self) -> Option<String> {
        let ask = self.ask_keys();
        if ask.is_empty() {
            return None;
        }
        let command = self.command_keys();
        if ask == ["ended"] && !command.is_empty() {
            // **`STOL-ended`.** A command's `ended` may have its `stderr`.
            let with: Vec<&str> = command
                .iter()
                .copied()
                .filter(|key| *key != "stderr")
                .collect();
            let unexited = self.ended.as_deref().and_then(Unexited::of).is_some();
            if with.is_empty() && unexited {
                return None;
            }
            let with = if with.is_empty() { &command } else { &with };
            return Some(format!(
                "an answer says `ended` or {}, not both",
                listed(with)
            ));
        }
        if !command.is_empty() {
            return Some(format!(
                "an answer writes {} of an ask's answer and {} of a command's: it says how one                  ends",
                listed(&ask),
                listed(&command)
            ));
        }
        let heads = [&self.reply, &self.ended, &self.recorded];
        if heads.iter().filter(|head| head.is_some()).count() != 1 {
            return Some(format!(
                "an answer for an ask writes one of `reply`, `ended` and `recorded`, and this                  one writes {}",
                listed(&ask)
            ));
        }
        let beside = |head: &str, with: &[&str]| {
            let stray: Vec<&str> = ask
                .iter()
                .copied()
                .filter(|key| *key != head && !with.contains(key))
                .collect();
            (!stray.is_empty())
                .then(|| format!("{} is not written beside `{head}`", listed(&stray)))
        };
        if self.reply.is_some() {
            return beside("reply", &["usage"]);
        }
        if let Some(word) = &self.ended {
            let command = Unexited::of(word).is_some();
            if !command && !Failed::ALL.iter().any(|failed| failed.word() == word) {
                let words: Vec<&str> = Failed::ALL.iter().map(|failed| failed.word()).collect();
                return Some(format!(
                    "`ended` is `{word}`, not one of the nine words: {}; nor `unstarted` or \
                     `restarted`, a command's",
                    listed(&words)
                ));
            }
            return beside("ended", &["status", "wait"]);
        }
        beside("recorded", &[])
    }
}

/// **`STOL-ended`.** How a command's answer in a case ends without an
/// exit: one of the words a way out reads under `ended` that `exit` and
/// `set` cannot say (decision 0060, point 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unexited {
    /// It was still running at its limit, and the host ended it.
    Timeout,
    /// It could not be started.
    Unstarted,
    /// Its host stopped while it ran, and the host started next ended it.
    Restarted,
}

impl Unexited {
    /// The three, in the order a case's words list them.
    pub const ALL: [Self; 3] = [Self::Timeout, Self::Unstarted, Self::Restarted];

    /// The word a case writes.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Unstarted => "unstarted",
            Self::Restarted => "restarted",
        }
    }

    /// The one `word` names, when it names one.
    pub fn of(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|unexited| unexited.word() == word)
    }
}

/// The names among `written` that are written.
fn keys(written: &[(&'static str, bool)]) -> Vec<&'static str> {
    written
        .iter()
        .filter(|(_, written)| *written)
        .map(|(name, _)| *name)
        .collect()
}

/// `names` as a case writes them, each in backquotes: `` `a`, `b` ``.
pub(super) fn listed(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    quoted.join(", ")
}

/// Where one record must go.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Expect {
    /// The states it entered, in order.
    pub trace: Vec<String>,
    /// Fields it must hold at the end.
    pub record: Option<Map<String, Value>>,
    /// The names said for it, in order (decision 0046, point 15); not
    /// checked when left out.
    pub said: Option<Vec<String>>,
    /// How it must rest: the `rests` of the state its trace ends in, one
    /// of the four words (decision 0048, point 14); not checked when left
    /// out. Any other word is refused as the case is read, in words that
    /// list the four.
    pub rests: Option<Rests>,
}

impl Case {
    /// The case `text` writes; or why it is not one: it is not JSON, a
    /// key is missing or not known, a record posted has no `id`, or an
    /// answer is not one ([`Answer::not_an_ask`]).
    pub fn from_json(text: &str) -> Result<Self, String> {
        let case: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let answered = || case.answers.values().flat_map(BTreeMap::values).flatten();
        if let Some(why) = answered().find_map(Answer::not_an_ask) {
            return Err(why);
        }
        let posted = case
            .post
            .iter()
            .chain(answered().flat_map(|answer| answer.post.iter().flatten()));
        for record in posted {
            if id(record).is_none() {
                return Err(format!("a record posted has no `id`: {record}"));
            }
        }
        Ok(case)
    }
}

/// The `id` of `record`, as a case names it: a string as it is, a number
/// as it is written; none when it has neither.
pub(super) fn id(record: &Value) -> Option<String> {
    match record.get("id")? {
        Value::String(id) => Some(id.clone()),
        Value::Number(id) => Some(id.to_string()),
        _ => None,
    }
}

/// The weave of a case in `folder`. A case that names one, `named`, names
/// it from its own folder. For one that names none, with `<name>` the
/// folder's name: the nearest `<name>.stol.json` or
/// `<name>/<name>.stol.json` in the case's folder or a folder above it.
pub(super) fn weave_of(folder: &Path, named: Option<&str>) -> Option<PathBuf> {
    if let Some(named) = named {
        return Some(folder.join(named));
    }
    let whole = std::fs::canonicalize(folder).ok()?;
    let name = name_of_folder(folder);
    let file = format!("{name}.stol.json");
    let mut above = Some(folder.to_path_buf());
    let mut whole = Some(whole.as_path());
    while let (Some(at), Some(real)) = (above, whole) {
        for found in [at.join(&file), at.join(&name).join(&file)] {
            if found.is_file() {
                return Some(found);
            }
        }
        // The folder above, as a person would write it: `test/cases` is
        // above `test/cases/refine`, and `..` above the folder run in.
        above = Some(match at.parent() {
            Some(parent) if at.file_name().is_some() => parent.to_path_buf(),
            _ => at.join(".."),
        });
        whole = real.parent();
    }
    None
}

/// Why a case in `folder` that names no weave has none.
pub(super) fn no_weave(folder: &Path) -> String {
    let name = name_of_folder(folder);
    format!(
        "the case names no weave, and no {name}.stol.json or {name}/{name}.stol.json is in its \
         folder or above it: say which with \"weave\""
    )
}

/// The name of `folder`: its last part, once it is made whole, as a folder
/// named `.` has its name only then. Empty for one that is not there.
pub(super) fn name_of_folder(folder: &Path) -> String {
    std::fs::canonicalize(folder)
        .ok()
        .and_then(|whole| Some(whole.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_default()
}
