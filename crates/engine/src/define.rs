//! Weave — a stol written by state, as its diagram is drawn.
//!
//! Decision 0007: a weave names a state, then each way out of it with
//! its condition. Decision 0008: the ways out of one state are a ladder, read
//! top to bottom as `if … else if … else` is, and the first that is open is
//! taken. The order in which the states are written means nothing.
//!
//! ```
//! use stol_engine::define::{Weave, minutes};
//!
//! let weave = Weave::new()
//!     .start("queued")
//!     .state("queued")
//!         .go("leased")
//!     .state("leased")
//!         .after(minutes(1)).go("lost")
//!         .otherwise("running")
//!     .state("running")
//!         .after(minutes(1)).go("lost")
//!     .state("returned")
//!         .go("candidate");
//! # let _ = weave;
//! ```
//!
//! A condition is a [`stol_core::Expr`]. `when(e)` is `e`; a way out with no
//! condition has no guard, and
//! `otherwise(state)` is exactly that, written so the last rung reads as
//! one. A way out written after an unconditioned one could never be taken,
//! so it is a [`ConstructionError`].
//!
//! A state's command and the ways out after it are written as the document
//! writes them, one call for each key (**`STOL-verb`**, **`STOL-exit`**):
//!
//! ```
//! use stol_engine::define::{Weave, minutes};
//! use stol_core::Expr;
//!
//! let weave = Weave::new()
//!     .start("checking")
//!     .state("checking")
//!         .run("./check")
//!         .completed("landing").when(Expr::field("green"))
//!         .completed("queued")
//!         .failed("queued")
//!         .after(minutes(30)).go("queued");
//! # let _ = weave;
//! ```
//!
//! Decision 0011: a timeout is one more way out. `after(d)` is the condition
//! that the record has been in the state for `d`, counted from the time of
//! entry the engine keeps for it, and not an expression: an expression reads
//! no time (decision 0019). It is a rung like any other, tried where
//! it is written, and no state has to have one: a record in a state with no
//! timeout waits there until something else moves it.
//!
//! A weave names its start with `start` (decision 0018, point 2): the
//! state a record that comes in is placed in, and the only state a
//! weave must have (**`STOL-start`**). It names no upstream and no
//! sender, and no other state a record may come in at: a sender may name
//! any state the stol has (decision 0020, point 8), and a record sent to none
//! is placed at the start. So one weave runs unchanged wherever its
//! records come from (**`STOL-entry`**).
//!
//! [`Weave::parts`] yields what [`Stol::new`](crate::construct::Stol::new) validates, or every reason
//! the weave cannot be a stol (**`STOL-construct`**).
//!
//! A weave has no name (decision 0020): nothing in it refers to one.
//! The stol is named where it is started, and [`Weave::parts`] is
//! handed that name.
//!
//! # A weave is data
//!
//! Decision 0003: the builder above and one JSON document are two spellings
//! of one thing. [`Weave::to_json`] writes the document and
//! [`Weave::from_json`] reads it; a weave read is the weave
//! that was built, and goes through the same [`Weave::parts`] and
//! [`Stol::new`](crate::construct::Stol::new), with the same errors. The document is written by state,
//! in the builder's words:
//!
//! ```json
//! {
//!   "weavecode": 0.1,
//!   "start": "queued",
//!   "state": {
//!     "queued": { "move": [{ "go": "leased" }] },
//!     "leased": {
//!       "move": [
//!         { "after": "1m", "go": "lost" },
//!         { "otherwise": "running" }
//!       ]
//!     },
//!     "running": { "move": [{ "after": "1m", "go": "lost" }] },
//!     "returned": { "move": [{ "when": { "field": "green" }, "go": "candidate" }] }
//!   }
//! }
//! ```
//!
//! - `weavecode` says the weavecode version the weave is written in,
//!   `0.1`, at the top (decision 0025, point 12; decision 0039, point 17).
//!   A weave without it is an error that says to write it, and so is any
//!   version but `0.1`, `1` included. A weave is written with it.
//! - `state` names each state (decision 0020). A state is one object, and
//!   its ways out are one list under `move`, top rung first; a state with
//!   none is written `{}`. A way out has `go`, the state it goes to, and at
//!   most one of `when` and `after`, or else it is `otherwise`, which holds
//!   the state it goes to in place of `go` (decision 0021). `when` holds an
//!   expression, written as [`stol_core::Expr`] documents. A way out with no
//!   condition is the same as `otherwise`.
//! - A state may have one command, a key of the state beside `move`:
//!   `run`, `take` or `query` (decision 0020, points 4 and 7). It holds a
//!   string, the line to run, or a list, the program and each argument:
//!   `"run": ["./check", "--strict"]`. The ways out after it are `completed`
//!   and `failed`, each holding the state it goes to in place of `go`
//!   (decision 0021), and each may have `when` beside it; beside them only
//!   `after` may stand. `"completed": true`, and `go` beside `completed` or
//!   `failed`, are errors that say what is written in their place. So is
//!   `passed`, the word for `completed` before decision 0023. A state
//!   with two commands, or a command that is not a string or a list of
//!   strings, is an error that names the state. The command is written
//!   first:
//!
//!   ```json
//!   "checking": {
//!     "run": "./check",
//!     "move": [
//!       { "completed": "landing", "when": { "eq": ["size", 3] } },
//!       { "completed": "queued" },
//!       { "failed": "queued" },
//!       { "after": "30m", "go": "queued" }
//!     ]
//!   }
//!   ```
//! - A way out runs nothing: `run` written on a way out is an error that
//!   says so, and that a state has a command (decision 0018).
//! - `says` at the top defines each name the weave may say, and the fields
//!   of the record it is said with: `{ "answered": ["model"] }`. `trace`
//!   among them names the fields every one of the six carries. A way out's
//!   `say` names one, said when the way out is taken (decision 0046). A
//!   name is not empty and holds no `.`; a way out does not say `trace`,
//!   which the stol says itself; `event`, at the top or on a way out, is
//!   an error that says to write `says` or `say`. A `say` of a name `says`
//!   does not define is a [`ConstructionError`]. [`Weave::says`],
//!   [`State::say`] and [`Exit::say`] write them.
//! - A length of time is a whole number and a unit: `ms`, `s`, `m`, `h` or
//!   `d`.
//! - `start` names the start, at the top of the document (decision 0020,
//!   point 2). There is one, and no list of other states a record may come
//!   in at. A document names no upstream: the host binds each source and
//!   record type to a state, or leaves it to the start.
//! - `why`, at the top and on a state, is one sentence that says what the
//!   weave or the state is for (decision 0048): a string that is not
//!   empty, is at most 500 bytes and holds no control character, and any
//!   other is an error that says which. It is read and kept, and decides
//!   nothing. [`Weave::why`] and [`Weave::why_of`] read them; no Rust call
//!   writes one.
//! - `rests`, on a state, says that a record held in the state has come to
//!   rest there, and which kind of rest it is (decision 0048): one of
//!   `finished`, `failed`, `returned` and `forwarded`, a [`Rests`], and any
//!   other word is an error that lists the four. It is read and kept, and
//!   decides nothing. [`Weave::rests_of`] reads it; no Rust call writes
//!   one.
//! - The document names no stol: the host names it.
//! - A key the document does not know is an error, as is a way out with two
//!   conditions. Everything else that can be wrong with a weave is a
//!   [`ConstructionError`] when it is built.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use stol_core::{Exited, Expr, Guard, StolManifest, Times, Transition};

use std::collections::BTreeMap;

use crate::carry::{Carry, Say};
use crate::construct::{
    Ask, Command, ConstructionError, Line, Question, Retry, StolParts, Timeout, Verb,
    check_table_and_commands,
};

mod document;

pub use document::{read_duration, write_duration};

/// The weavecode version: the one a weave says under `weavecode`, the only
/// one this stol reads, and the one `GET /health` replies as `version`
/// (decision 0039, points 5 and 17). Serde writes it as `0.1`.
pub const WEAVECODE_VERSION: f64 = 0.1;

/// The name the stol's own six are said under: `says` may define the fields
/// they carry under it, and no way out may say it (decision 0046, points 7
/// and 9).
pub const TRACE: &str = "trace";

/// `n` minutes, for [`State::after`]: `.after(minutes(1)).go("lost")`.
#[must_use]
pub const fn minutes(n: u64) -> Duration {
    Duration::from_secs(n.saturating_mul(60))
}

/// `n` days, for [`State::after`]: `.after(days(7)).go("counting")`.
#[must_use]
pub const fn days(n: u64) -> Duration {
    Duration::from_secs(n.saturating_mul(86_400))
}

/// The condition of one way out, as it was written.
#[derive(Debug, Clone, PartialEq)]
enum Condition {
    /// No condition, or `otherwise(state)`: the way out is always open.
    Always,
    /// `when(e)`: open when `e` holds.
    When(Expr),
    /// `after(d)`: open once the record has been in the state for `d`.
    After(Duration),
    /// **`STOL-exit`.** `completed` or `failed`: open once the state's command
    /// ended so, and, with a guard, when the guard holds too (R1).
    Exit(Exited, Option<Expr>),
}

impl Condition {
    /// The guard that says when the way out is open; `None` when it has no
    /// condition, so its row has no guard. `after` is open by the record's
    /// time of entry, which the guard is handed; every other condition is
    /// its expression.
    fn open_when<R: Serialize + 'static, P: 'static>(&self) -> Option<Guard<R, P>> {
        match self {
            Self::Always => None,
            Self::When(expr) | Self::Exit(_, Some(expr)) => Some(expr.clone().into_guard()),
            Self::Exit(_, None) => None,
            Self::After(duration) => {
                let after = millis(*duration);
                Some(Box::new(
                    move |_: &R, _: Option<&serde_json::Value>, _: &P, at: Times| {
                        (at.in_state() < after)
                            .then(|| format!("in the state for {}ms of {after}ms", at.in_state()))
                    },
                ))
            }
        }
    }

    /// How the state's command ended, for a way out after it; `None` for
    /// every other.
    const fn exited(&self) -> Option<Exited> {
        match self {
            Self::Exit(exited, _) => Some(*exited),
            _ => None,
        }
    }
}

/// `duration` in whole milliseconds. One too long to count is the longest
/// that can be.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// One way out of a state, as the weave writes it. [`Weave::ways_out`]
/// reads them.
#[derive(Debug, Clone, PartialEq)]
pub struct WayOut {
    from: String,
    condition: Condition,
    to: String,
    say: Option<String>,
}

impl WayOut {
    /// The state it goes to.
    #[must_use]
    pub fn to(&self) -> &str {
        &self.to
    }

    /// The name it says when it is taken, when it says one (decision 0046,
    /// point 5).
    #[must_use]
    pub fn say(&self) -> Option<&str> {
        self.say.as_deref()
    }

    /// **`STOL-exit`.** How the state's command ended, for `completed` or
    /// `failed`; `None` for every other way out.
    #[must_use]
    pub const fn exited(&self) -> Option<Exited> {
        self.condition.exited()
    }

    /// **`STOL-timeout`.** How long a record is in the state before it
    /// opens, for `after`; `None` for every other way out.
    #[must_use]
    pub const fn after(&self) -> Option<Duration> {
        match self.condition {
            Condition::After(duration) => Some(duration),
            _ => None,
        }
    }

    /// **`STOL-guard`.** The condition it tests: its `when`, alone or
    /// beside `completed` or `failed`; `None` for one with no `when`.
    #[must_use]
    pub const fn when(&self) -> Option<&Expr> {
        match &self.condition {
            Condition::When(expr) | Condition::Exit(_, Some(expr)) => Some(expr),
            Condition::Always | Condition::After(_) | Condition::Exit(_, None) => None,
        }
    }

    /// The row's name, which the build gives: `from->to`.
    fn row_name(&self) -> String {
        format!("{}->{}", self.from, self.to)
    }
}

/// **`STOL-rests`.** How a record held in a state rests there, as the
/// state's `rests` says: one of four kinds, and no other (decision 0048,
/// point 6). It decides nothing: a record moves as the ways out say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rests {
    /// The weave did what it is for.
    Finished,
    /// Something went wrong, and the weave could not.
    Failed,
    /// The record is back with whoever sent it, who is asked for more; not
    /// an error.
    Returned,
    /// The record is not this weave's to do, and belongs elsewhere.
    Forwarded,
}

impl Rests {
    /// The four kinds, in the order decision 0048 lists them.
    pub const ALL: [Self; 4] = [
        Self::Finished,
        Self::Failed,
        Self::Returned,
        Self::Forwarded,
    ];

    /// The word a weave writes this kind as, under `rests`.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::Returned => "returned",
            Self::Forwarded => "forwarded",
        }
    }
}

/// A stol's weave, being written: its start, its states and the ways
/// out of each.
///
/// Nothing is checked while it is written. [`Weave::parts`] checks it
/// and yields the parts [`Stol::new`](crate::construct::Stol::new) validates.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(try_from = "document::Document", into = "document::Document")]
pub struct Weave {
    /// **`STOL-start`.** The start; empty until it is named.
    start: String,
    states: Vec<String>,
    ways: Vec<WayOut>,
    /// **`STOL-verb`.** Each state's command, in the order written.
    commands: Vec<Command>,
    /// **`STOL-ask`.** Each state's ask, in the order written.
    asks: Vec<Ask>,
    /// **`STOL-reaches`.** The models the weave reaches, by name, as
    /// `reaches.models` at its top lists them; `None` when it writes no
    /// `reaches` (decision 0058, point 17).
    reaches: Option<Vec<String>>,
    /// Each name the weave may say and the fields it is said with, as
    /// `says` at its top defines them; `trace` the fields of the six
    /// (decision 0046).
    says: BTreeMap<String, Vec<String>>,
    /// **`STOL-why`.** What the weave is for, as `why` at its top says
    /// (decision 0048, point 9).
    why: Option<String>,
    /// **`STOL-why`.** What each state that says a `why` is for, by the
    /// state's name (decision 0048, point 5).
    whys: BTreeMap<String, String>,
    /// **`STOL-rests`.** How a record held in each state that says `rests`
    /// rests there, by the state's name (decision 0048, point 5).
    rests: BTreeMap<String, Rests>,
    /// **`STOL-retry`.** Each state's retry of its call, in the order
    /// written: when the call ends `limited` or `timeout`, a record waits
    /// the written time and the call is run once more (decision 0023,
    /// point 8).
    retries: Vec<Retry>,
}

impl Weave {
    /// Begin a weave. It has no name: the stol is named where it is
    /// started, and [`Weave::parts`] is handed the name.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The weave the JSON document `json` writes; see the
    /// [module](self) for the document.
    ///
    /// Reading checks only that the document is one. Whether the weave
    /// is a stol is for [`Weave::parts`] and [`Stol::new`](crate::construct::Stol::new) to say, as
    /// it is for a weave built in Rust.
    ///
    /// # Errors
    ///
    /// What is wrong with the document and where: JSON that does not parse,
    /// no `"weavecode": 0.1`, a key the document does not know, a way out with
    /// two conditions, a state with two commands or two calls, an ask that
    /// is not one, a `reaches` with a key other than `models`, a command that is not a
    /// string or a list of strings, a length of time that is not one.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// The weave as its JSON document, indented as serde_json indents.
    #[must_use]
    pub fn to_json(&self) -> String {
        // The document holds strings, lists and JSON values: it is written.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// **`STOL-start`.** `"start": state`: where a record that comes in is
    /// placed when nothing places it elsewhere. A weave has one start:
    /// said twice, the last one stands. Which source and record type is
    /// placed in another state is the host's to say, not the weave's.
    #[must_use]
    pub fn start(mut self, state: impl Into<String>) -> Self {
        self.start = state.into();
        self
    }

    /// `"says": { name: fields }` at the top: the weave may say `name`,
    /// with these fields of the record; `trace` names those every one of
    /// the six carries (decision 0046). Said twice of one name, the last
    /// stands.
    #[must_use]
    pub fn says<F: Into<String>>(
        mut self,
        name: impl Into<String>,
        fields: impl IntoIterator<Item = F>,
    ) -> Self {
        let fields = fields.into_iter().map(Into::into).collect();
        self.says.insert(name.into(), fields);
        self
    }

    /// **`STOL-reaches`.** `"reaches": { "models": models }` at the top:
    /// the models the weave asks, by the names the threading binds
    /// (decision 0058, point 17). Said twice, the last stands.
    #[must_use]
    pub fn reaches<M: Into<String>>(mut self, models: impl IntoIterator<Item = M>) -> Self {
        self.reaches = Some(models.into_iter().map(Into::into).collect());
        self
    }

    /// **`STOL-reaches`.** The models the weave reaches, as
    /// `reaches.models` lists them; `None` when it writes no `reaches`.
    #[must_use]
    pub fn reached(&self) -> Option<&[String]> {
        self.reaches.as_deref()
    }

    /// Each name the weave may say, and the fields it is said with, as
    /// `says` defines them.
    #[must_use]
    pub const fn said(&self) -> &BTreeMap<String, Vec<String>> {
        &self.says
    }

    /// **`STOL-why`.** What the weave is for, as `why` at its top says;
    /// `None` when it says none. Kept to be read: no way out is chosen by
    /// it, and nothing a stol says carries it (decision 0048, point 7).
    #[must_use]
    pub fn why(&self) -> Option<&str> {
        self.why.as_deref()
    }

    /// **`STOL-why`.** What `state` is for, as its `why` says; `None` when
    /// it says none. Kept to be read, as [`Weave::why`] is.
    #[must_use]
    pub fn why_of(&self, state: &str) -> Option<&str> {
        self.whys.get(state).map(String::as_str)
    }

    /// **`STOL-rests`.** How a record held in `state` rests there, as the
    /// state's `rests` says; `None` when it says none. Kept to be read, as
    /// [`Weave::why`] is: no way out is chosen by it.
    #[must_use]
    pub fn rests_of(&self, state: &str) -> Option<Rests> {
        self.rests.get(state).copied()
    }

    /// The way out written last says `name` when it is taken.
    fn say_last(&mut self, name: &str) {
        if let Some(way) = self.ways.last_mut() {
            way.say = Some(name.to_string());
        }
    }

    /// Open the state `name`: the ways out written next leave it.
    ///
    /// A state with no way out need not be opened. A state opened twice has
    /// the ways out of both.
    #[must_use]
    pub fn state(mut self, name: impl Into<String>) -> State<false> {
        let name = name.into();
        self.states.push(name.clone());
        State { weave: self, name }
    }

    /// **`STOL-construct`.** The parts [`Stol::new`](crate::construct::Stol::new) validates, for the stol
    /// called `name` whose record is `R`.
    ///
    /// The table has one row for each way out, in the order written. Every
    /// `when` is its expression (**`STOL-guard`**), `after` the time in the
    /// state compared to the duration in milliseconds, and a way out with no
    /// condition, `otherwise` included, a row with no guard. A way out after
    /// a command, `completed` or `failed`, is a row with `exited` set, and its
    /// `when`, if it has one, is its guard (**`STOL-exit`**). Each row is
    /// named `from->to`.
    ///
    /// The manifest is derived: its `name` and `id` are `name`, the name the
    /// stol is started with. Its `endpoint` is empty:
    /// where a stol runs is not part of what it is, and the caller fills it
    /// in. Each `after` is also one of
    /// the parts' timeouts (**`STOL-timeout`**). Each state's command is one of the parts' commands (**`STOL-verb`**).
    ///
    /// # Errors
    ///
    /// Every fault in the weave, not only the first: no start;
    /// then each way out written after an unconditioned one of its state,
    /// in the order written, ways out after a command aside; then each way
    /// out that says a name `says` does not define; then each state that
    /// says `rests` beside a call (**`STOL-rests`**); then each ask of a
    /// model `reaches` does not list (**`STOL-reaches`**); then a start
    /// that is not a state the weave opens or a way out goes to. When
    /// there is any of these, the faults of the table and the commands
    /// follow them, as [`Stol::new`](crate::construct::Stol::new) says them,
    /// a dead way out not said again as a dead row. When there is none,
    /// those are [`Stol::new`](crate::construct::Stol::new)'s to say.
    pub fn parts<R, P>(self, name: &str) -> Result<StolParts<R, P>, Vec<ConstructionError>>
    where
        R: Serialize + 'static,
        P: 'static,
    {
        let table: Vec<Transition<R, P>> = self
            .ways
            .iter()
            .map(|way| Transition {
                from: way.from.clone(),
                event: way.row_name(),
                guard: way.condition.open_when(),
                to: way.to.clone(),
                exited: way.condition.exited(),
                timeout: matches!(way.condition, Condition::After(_)),
            })
            .collect();

        // **`STOL-timeout`.** Each `after` is also said as data, so a step
        // can result when the way out opens without evaluating its guard.
        let timeouts: Vec<Timeout> = self
            .ways
            .iter()
            .filter_map(|way| match way.condition {
                Condition::After(duration) => Some(Timeout {
                    state: way.from.clone(),
                    after: millis(duration),
                }),
                _ => None,
            })
            .collect();

        let states: Vec<String> = self.states().into_iter().map(str::to_string).collect();

        // **`STOL-construct`.** A weave with faults of its own still has its
        // table and its commands checked, by the code `Stol::new` runs, so
        // every fault is said at once: its own first. A dead way out is not
        // said again as a dead row: one fault, one place.
        let mut errors = self.faults();
        if self.start.is_empty() {
            errors.insert(0, ConstructionError::NoStart);
        }
        if !errors.is_empty() {
            let dead: Vec<usize> = errors
                .iter()
                .filter_map(|error| match error {
                    ConstructionError::DeadWayOut { row, .. } => Some(*row),
                    _ => None,
                })
                .collect();
            // **`STOL-retry`.** Each `retry` is also said as data, so a step
            // can wait and run the call once more without reading the weave.
            let rows = check_table_and_commands(
                &table,
                &self.commands,
                &self.asks,
                &timeouts,
                &self.retries,
            );
            errors.extend(rows.into_iter().filter(|error| {
                !matches!(error, ConstructionError::DeadRow { row, .. } if dead.contains(row))
            }));
            return Err(errors);
        }

        Ok(StolParts {
            manifest: StolManifest {
                name: name.to_string(),
                id: name.to_string(),
                endpoint: String::new(),
            },
            table,
            start: self.start,
            states,
            timeouts,
            commands: self.commands,
            asks: self.asks,
            retries: self.retries,
            carry: Carry {
                fields: self.says.get(TRACE).cloned().unwrap_or_default(),
                ways: self
                    .ways
                    .into_iter()
                    .map(|way| {
                        let name = way.say?;
                        let fields = self.says.get(&name)?.clone();
                        Some(Say { name, fields })
                    })
                    .collect(),
            },
        })
    }

    /// Each way out whose state it goes to is not a key under `state`, as
    /// `(row, from, to)`, in the order written: its row as
    /// [`Weave::parts`] numbers them, the state it leaves and the state
    /// it goes to. The start is no exception. Such a state is made a state
    /// with no way out, which the host does not refuse: `check` warns of it.
    /// A way out to no state, `""`, is not listed: that is a fault already.
    pub fn unwritten(&self) -> Vec<(usize, &str, &str)> {
        self.ways
            .iter()
            .enumerate()
            .filter(|(_, way)| !way.to.is_empty() && !self.states.contains(&way.to))
            .map(|(row, way)| (row, way.from.as_str(), way.to.as_str()))
            .collect()
    }

    /// Each state written under `state` that is not the start and that no
    /// way out of another state goes to, in the order written. A way out of
    /// a state to itself does not bring a record in, so it does not count.
    /// Only a post that names such a state places a record there
    /// (`STOL-side-channel`): `check` warns of it, for it may be meant.
    pub fn reached_only_by_a_post(&self) -> Vec<&str> {
        self.states
            .iter()
            .filter(|state| **state != self.start)
            .filter(|state| {
                !self
                    .ways
                    .iter()
                    .any(|way| way.to == **state && way.from != **state)
            })
            .map(String::as_str)
            .collect()
    }

    /// Every state the stol built from this weave has, each once: the start
    /// first, then each state written under `state` in the order written,
    /// then each state only a way out goes to, in the order written. These
    /// are the states [`Weave::parts`] gives, in its order; the drawing
    /// reads them (decision 0034, point 4).
    #[must_use]
    pub fn states(&self) -> Vec<&str> {
        let mut states: Vec<&str> = Vec::new();
        let named = std::iter::once(&self.start).chain(&self.states);
        for state in named.chain(self.ways.iter().map(|way| &way.to)) {
            if !states.contains(&state.as_str()) {
                states.push(state);
            }
        }
        states
    }

    /// Each way out of `state`, in the order written: the ladder, top rung
    /// first (decision 0008). `otherwise` and a way out with no condition
    /// are one thing, read with no `when`, no `after` and no `exited`. The
    /// drawing reads them (item 24.17).
    pub fn ways_out<'a>(&'a self, state: &'a str) -> impl Iterator<Item = &'a WayOut> {
        self.ways.iter().filter(move |way| way.from == state)
    }

    /// **`STOL-verb`.** The command of `state`, when the weave writes one:
    /// the first, when it writes two, which [`Weave::parts`] refuses.
    #[must_use]
    pub fn command(&self, state: &str) -> Option<&Command> {
        self.commands.iter().find(|command| command.state == state)
    }

    /// **`STOL-ask`.** The ask of `state`, when the weave writes one: the
    /// first, when it writes two.
    #[must_use]
    pub fn ask(&self, state: &str) -> Option<&Ask> {
        self.asks.iter().find(|ask| ask.state == state)
    }

    /// Every fault but having no start, in the order
    /// [`Weave::parts`] documents.
    fn faults(&self) -> Vec<ConstructionError> {
        let mut errors = Vec::new();

        // The states that already have a way out with no condition: nothing
        // written after it in that state is ever reached. Which way out
        // after a command is never reached is `Stol::new`'s to say.
        let mut closed: Vec<&str> = Vec::new();
        for (row, way) in self
            .ways
            .iter()
            .enumerate()
            .filter(|(_, way)| way.condition.exited().is_none())
        {
            if closed.contains(&way.from.as_str()) {
                errors.push(ConstructionError::DeadWayOut {
                    row,
                    state: way.from.clone(),
                    to: way.to.clone(),
                });
            } else if way.condition == Condition::Always {
                closed.push(&way.from);
            }
        }

        // **`STOL-say`.** A way out says only a name `says` defines, and
        // never `trace`, which the stol says itself.
        for (row, way) in self.ways.iter().enumerate() {
            if let Some(say) = &way.say
                && (say == TRACE || !self.says.contains_key(say))
            {
                errors.push(ConstructionError::UnknownSay {
                    row,
                    state: way.from.clone(),
                    to: way.to.clone(),
                    say: say.clone(),
                });
            }
        }

        // **`STOL-rests`.** A state with a call, a command or an ask
        // (`STOL-ask`), says no `rests`: a record there is not at rest. Said
        // once for a state, in the order the calls are written, the
        // commands first.
        let called: Vec<&String> = self
            .commands
            .iter()
            .map(|command| &command.state)
            .chain(self.asks.iter().map(|ask| &ask.state))
            .collect();
        for (index, state) in called.iter().enumerate() {
            let said_before = called[..index].contains(state);
            if let Some(rests) = self.rests_of(state)
                && !said_before
            {
                errors.push(ConstructionError::RestsBesideCall {
                    state: (*state).clone(),
                    rests,
                });
            }
        }

        // **`STOL-reaches`.** An ask names only a model `reaches.models`
        // lists (decision 0058, point 18).
        let reached = self.reaches.as_deref().unwrap_or_default();
        for ask in &self.asks {
            if !reached.contains(&ask.model) {
                errors.push(ConstructionError::AskNotReached {
                    state: ask.state.clone(),
                    model: ask.model.clone(),
                });
            }
        }

        let start = &self.start;
        let mentioned = self.states.contains(start) || self.ways.iter().any(|way| way.to == *start);
        if !start.is_empty() && !mentioned {
            errors.push(ConstructionError::UnknownStart {
                state: start.clone(),
            });
        }

        errors
    }
}

/// A state of a [`Weave`], open: each way out written here leaves it.
///
/// `WRITTEN` says whether a way out has been written, after which the
/// state's command can no longer be. Everything a [`Weave`] offers is
/// offered here too, and closes the state.
#[derive(Debug, Clone, PartialEq)]
pub struct State<const WRITTEN: bool> {
    weave: Weave,
    name: String,
}

impl<const WRITTEN: bool> State<WRITTEN> {
    /// The next way out is open when `condition` holds.
    #[must_use]
    pub fn when(self, condition: Expr) -> Conditioned {
        self.conditioned(Condition::When(condition))
    }

    /// **`STOL-timeout`.** The next way out is a timeout: open once the record
    /// has been in this state for `duration`, and not before.
    ///
    /// The time is counted from when the record entered the state, which the
    /// engine keeps: being placed here or moved here starts it again, and
    /// staying does not. It is a rung on the ladder like any other, so a way
    /// out written above it is tried first, and one written below it is
    /// taken while the time has not yet passed. Whole milliseconds count.
    #[must_use]
    pub fn after(self, duration: Duration) -> Conditioned {
        self.conditioned(Condition::After(duration))
    }

    /// `{ "otherwise": target }`: a way out to `target` with no condition,
    /// the last rung, taken when no way out written before it in this state
    /// is open. It reads as the `else` of the ladder and holds the state it
    /// goes to (decision 0021), so nothing may be written after it in this
    /// state.
    #[must_use]
    pub fn otherwise(self, target: impl Into<String>) -> State<true> {
        self.conditioned(Condition::Always).go(target)
    }

    /// **`STOL-exit`.** `{ "completed": target }`: a way out after the state's
    /// command, to `target`, taken when the command's exit status was 0. A
    /// [`when`](Exit::when) may follow it (R1).
    #[must_use]
    pub fn completed(self, target: impl Into<String>) -> Exit {
        self.exit(Exited::Completed, target)
    }

    /// **`STOL-exit`.** `{ "failed": target }`: a way out after the state's
    /// command, to `target`, taken when the command ended any other way. A
    /// [`when`](Exit::when) may follow it (R1).
    #[must_use]
    pub fn failed(self, target: impl Into<String>) -> Exit {
        self.exit(Exited::Failed, target)
    }

    fn exit(self, exited: Exited, target: impl Into<String>) -> Exit {
        let state = self.conditioned(Condition::Exit(exited, None)).go(target);
        Exit { state }
    }

    /// A way out to `target` with no condition: it is always open, so it is
    /// the last way out of this state.
    #[must_use]
    pub fn go(self, target: impl Into<String>) -> State<true> {
        self.conditioned(Condition::Always).go(target)
    }

    fn conditioned(self, condition: Condition) -> Conditioned {
        Conditioned {
            weave: self.weave,
            state: self.name,
            condition,
        }
    }

    /// Close this state and name the start; see [`Weave::start`].
    #[must_use]
    pub fn start(self, state: impl Into<String>) -> Weave {
        self.weave.start(state)
    }

    /// Close this state and open the state `name`; see
    /// [`Weave::state`].
    #[must_use]
    pub fn state(self, name: impl Into<String>) -> State<false> {
        self.weave.state(name)
    }

    /// Close this state and yield the weave's parts; see
    /// [`Weave::parts`].
    ///
    /// # Errors
    ///
    /// Every fault in the weave, as [`Weave::parts`] says.
    pub fn parts<R, P>(self, name: &str) -> Result<StolParts<R, P>, Vec<ConstructionError>>
    where
        R: Serialize + 'static,
        P: 'static,
    {
        self.weave.parts(name)
    }
}

impl State<true> {
    /// `"say": name` on the way out just written: when it is taken, the
    /// stol says `name`, which `says` defines (decision 0046).
    #[must_use]
    pub fn say(mut self, name: &str) -> Self {
        self.weave.say_last(name);
        self
    }
}

impl State<false> {
    /// **`STOL-verb`.** `"run": line`: the state's command, run with the
    /// record left as it was. `line` is a string, the line to run, or a
    /// list, the program and each argument.
    #[must_use]
    pub fn run(self, line: impl Into<Line>) -> Self {
        self.command(Verb::Run, line.into())
    }

    /// **`STOL-verb`.** `"take": line`: the state's command, whose output
    /// replaces the record when it completed (**`STOL-take`**). `line` is as
    /// for [`run`](State::run).
    #[must_use]
    pub fn take(self, line: impl Into<Line>) -> Self {
        self.command(Verb::Take, line.into())
    }

    /// **`STOL-verb`.** `"query": line`: the state's command, whose output
    /// the ways out after it may read, for one try (**`STOL-query`**).
    /// `line` is as for [`run`](State::run).
    #[must_use]
    pub fn query(self, line: impl Into<Line>) -> Self {
        self.command(Verb::Query, line.into())
    }

    fn command(mut self, verb: Verb, line: Line) -> Self {
        self.weave.commands.push(Command {
            state: self.name.clone(),
            verb,
            line,
        });
        self
    }

    /// **`STOL-ask`.** `"ask": { "model": model, ..., "into": into }`: the
    /// state asks the model the threading binds to the name `model` what
    /// `question` reads from the record, and the reply's text is laid over
    /// the record under `into` when the ask completed. It runs no program;
    /// `completed` and `failed` may follow it, as after a command.
    #[must_use]
    pub fn ask(
        mut self,
        model: impl Into<String>,
        question: Question,
        into: impl Into<String>,
    ) -> Self {
        self.weave.asks.push(Ask {
            state: self.name.clone(),
            model: model.into(),
            question,
            into: into.into(),
            usage: None,
        });
        self
    }

    /// **`STOL-ask`.** `"usage": field` in the state's ask: the reply's
    /// `usage` is laid over the record under `field` when the ask
    /// completed. Written before [`ask`](State::ask), or in a state with
    /// none, it is not kept: there is no ask to hold it.
    #[must_use]
    pub fn usage(mut self, field: impl Into<String>) -> Self {
        if let Some(ask) = self
            .weave
            .asks
            .iter_mut()
            .rev()
            .find(|ask| ask.state == self.name)
        {
            ask.usage = Some(field.into());
        }
        self
    }

    /// **`STOL-retry`.** `"retry": duration`: the call written for this
    /// state, when it ends `limited` or `timeout`, waits `duration` and is
    /// run once more. A second `limited` or `timeout` is as any other
    /// failure, tried against the failed ways out; `completed` lands as
    /// always (decision 0023, point 8). Written before the ways out, after
    /// the call, as in `.run("./check").retry(minutes(1))`.
    #[must_use]
    pub fn retry(mut self, duration: Duration) -> Self {
        self.weave.retries.push(Retry {
            state: self.name.clone(),
            after_ms: millis(duration),
        });
        self
    }
}

/// **`STOL-verb`.** A list, the program and each argument, as a command is
/// written in a document: `.run(["./check", "--strict"])`.
impl<const N: usize> From<[&str; N]> for Line {
    fn from(list: [&str; N]) -> Self {
        Self::List(list.into_iter().map(str::to_string).collect())
    }
}

impl<const WRITTEN: bool> From<State<WRITTEN>> for Weave {
    /// Close the state: the weave, with every way out written so far.
    fn from(state: State<WRITTEN>) -> Self {
        state.weave
    }
}

/// **`STOL-exit`.** A way out after the state's command, just written:
/// `completed` or `failed`, holding the state it goes to. A
/// [`when`](Exit::when) may follow it, as `when` stands beside it in the
/// document; anything else written closes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Exit {
    state: State<true>,
}

impl Exit {
    /// `"when": condition` beside `completed` or `failed`: the way out just
    /// written is open only when `condition` holds too (R1).
    #[must_use]
    pub fn when(mut self, condition: Expr) -> State<true> {
        // An `Exit` is made only by writing a way out after the command, so
        // the last way out is always one: the `else` is never taken.
        if let Some(WayOut {
            condition: Condition::Exit(_, guard),
            ..
        }) = self.state.weave.ways.last_mut()
        {
            *guard = Some(condition);
        }
        self.state
    }

    /// `"say"` on the way out just written; see [`State::say`].
    #[must_use]
    pub fn say(self, name: &str) -> Self {
        Self {
            state: self.state.say(name),
        }
    }

    /// The next way out after the command; see [`State::completed`].
    #[must_use]
    pub fn completed(self, target: impl Into<String>) -> Self {
        self.state.completed(target)
    }

    /// The next way out after the command; see [`State::failed`].
    #[must_use]
    pub fn failed(self, target: impl Into<String>) -> Self {
        self.state.failed(target)
    }

    /// The next way out is a timeout; see [`State::after`].
    #[must_use]
    pub fn after(self, duration: Duration) -> Conditioned {
        self.state.after(duration)
    }

    /// Close this state and open the state `name`; see
    /// [`Weave::state`].
    #[must_use]
    pub fn state(self, name: impl Into<String>) -> State<false> {
        self.state.state(name)
    }
}

impl From<Exit> for Weave {
    /// Close the state: the weave, with every way out written so far.
    fn from(exit: Exit) -> Self {
        exit.state.weave
    }
}

/// A condition waiting for the way out it opens: `when` or `after` has
/// been written, and [`go`](Conditioned::go) says where to.
#[derive(Debug, Clone, PartialEq)]
pub struct Conditioned {
    weave: Weave,
    state: String,
    condition: Condition,
}

impl Conditioned {
    /// The way out goes to `target`. A state no way out leaves need not be
    /// opened: going to it is enough to make it one.
    #[must_use]
    pub fn go(mut self, target: impl Into<String>) -> State<true> {
        self.weave.ways.push(WayOut {
            from: self.state.clone(),
            condition: self.condition,
            to: target.into(),
            say: None,
        });
        State {
            weave: self.weave,
            name: self.state,
        }
    }
}

#[cfg(test)]
mod tests;
