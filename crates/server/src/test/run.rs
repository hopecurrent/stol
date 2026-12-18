//! One case, run: the place `stol test` is to the host of `stol-host`
//! (decision 0042, points 5 to 9).
//!
//! The host is handed each post at the time of a clock that moves only when
//! nothing else is left to do. A command the host says to start is not
//! started: it is ended at once as the case's next answer for it says. When
//! no command waits and the host asked to be woken, the clock is set to
//! that time and the host is woken. Nothing here chooses a way out: every
//! move is the engine's. An ask the host says to make is not made: it ends
//! at once as the case's next answer for its model says
//! (`STOL-ask-stand-in`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Map, Value};
use stol_core::Exited;
use stol_engine::define::{Weave, write_duration};
use stol_engine::record::Held;
use stol_engine::step::Reason;
use stol_engine::store::MemoryStore;
use stol_engine::{Asked, Line, Rests, Started};
use stol_host::ask::{Ending, Failed};
use stol_host::event::{Kind, LOG_KEEP};
use stol_host::host::{End, Host, Told, placed, reasons};
use stol_host::request::Request;
use stol_host::serve::{Served, WeaveId};
use stol_host::threading::{Adapter, AdapterTo, Heard};

use super::ask;
use super::case::{self, Answer, Case, Expect, Unexited, listed};

/// How many times a case's stol is told something, a command's ending or
/// a wake, before the case is said not to settle: a weave may go round by
/// `after` for ever.
pub(super) const STEPS: usize = 1000;

/// The status a command with no answer left ends with.
const NO_ANSWER: i32 = 9;

/// Where the stol of a case says it is served. Nothing listens there.
const ENDPOINT: &str = "http://stol.test";

/// One way out of a weave, as a move's log can tell it: the state, how it
/// opened and the target. Two ways out of one state to one target that
/// open the same way, apart only in their `when`, are one here.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) struct Way {
    /// The state it leaves.
    from: String,
    /// The state it goes to.
    to: String,
    /// How it opens: `completed`, `failed`, `after`, `when` or `otherwise`.
    on: &'static str,
}

impl fmt::Display for Way {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} → {} ({})", self.from, self.to, self.on)
    }
}

/// Every way out `weave` writes, each once, in the order written.
pub(super) fn ways(weave: &Weave) -> Vec<Way> {
    let mut ways: Vec<Way> = Vec::new();
    for state in weave.states() {
        for way in weave.ways_out(state) {
            let on = match (way.exited(), way.after(), way.when()) {
                (Some(Exited::Completed), _, _) => "completed",
                (Some(Exited::Failed), _, _) => "failed",
                (None, Some(_), _) => "after",
                (None, None, Some(_)) => "when",
                (None, None, None) => "otherwise",
            };
            let way = Way {
                from: state.to_string(),
                to: way.to().to_string(),
                on,
            };
            if !ways.contains(&way) {
                ways.push(way);
            }
        }
    }
    ways
}

/// How the way out of a move with `reason` opened; none for being placed.
const fn on(reason: Reason) -> Option<&'static str> {
    match reason {
        Reason::Completed => Some("completed"),
        Reason::Failed | Reason::TimedOut => Some("failed"),
        Reason::After => Some("after"),
        Reason::When => Some("when"),
        Reason::Otherwise => Some("otherwise"),
        Reason::Posted | Reason::Refused | Reason::Gone | Reason::Patched | Reason::Deleted => None,
    }
}

/// Where a case says a record must go, said beside where it went.
#[derive(Debug, Serialize)]
pub(super) struct Wanted {
    /// The states it must have entered.
    trace: Vec<String>,
    /// The fields it must hold at the end.
    #[serde(skip_serializing_if = "Option::is_none")]
    record: Option<Map<String, Value>>,
    /// The names that must have been said for it, in order.
    #[serde(skip_serializing_if = "Option::is_none")]
    said: Option<Vec<String>>,
    /// How it must rest: one of the four words.
    #[serde(skip_serializing_if = "Option::is_none")]
    rests: Option<&'static str>,
}

impl Wanted {
    /// As one line: the trace, then the fields, then what was said, then
    /// how it must rest.
    pub fn shown(&self) -> String {
        let mut shown = self.trace.join(" > ");
        if let Some(record) = &self.record {
            shown.push_str(&format!("  holding {}", Value::Object(record.clone())));
        }
        if let Some(said) = &self.said {
            shown.push_str(&saying(said));
        }
        if let Some(rests) = self.rests {
            shown.push_str(&resting(rests));
        }
        shown
    }
}

/// How a record rests, as a line shows it after its trace and what was
/// said: `  rests returned`.
fn resting(rests: &str) -> String {
    format!("  rests {rests}")
}

/// What was said for a record, as a line shows it after its trace:
/// `  said a, b`, or `  said nothing`.
fn saying(said: &[String]) -> String {
    if said.is_empty() {
        return "  said nothing".to_string();
    }
    format!("  said {}", said.join(", "))
}

/// One record a case expects, as it ended.
#[derive(Debug, Serialize)]
pub(super) struct Record {
    /// Its trace: the states it entered, in order. Empty when it was
    /// never held.
    trace: Vec<String>,
    /// For each state of the trace, how long the record waited before it
    /// entered: set where it entered by `after`.
    #[serde(skip_serializing_if = "nothing_waited")]
    waited: Vec<Option<String>>,
    /// Whether it is gone: its command ended with no way out open.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    gone: bool,
    /// The record as it stands, or as it was last held.
    record: Value,
    /// The names said for it, in order (decision 0046, point 15).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    said: Vec<String>,
    /// How it rests: the `rests` of the state its trace ends in, when
    /// that state says one (decision 0048, point 14).
    #[serde(skip_serializing_if = "Option::is_none")]
    rests: Option<&'static str>,
    /// What the case wanted, when that is not what happened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wanted: Option<Wanted>,
}

/// Whether no state of a trace was entered by `after`.
fn nothing_waited(waited: &[Option<String>]) -> bool {
    waited.iter().all(Option::is_none)
}

impl Record {
    /// Its trace as one line, `a > b > c`: `+1h` where that long passed
    /// before the next state, and `(gone)` after the last when it is gone;
    /// then what was said for it, and how it rests when its last state
    /// says.
    pub fn shown(&self) -> String {
        if self.trace.is_empty() {
            return "(never held)".to_string();
        }
        let mut shown = Vec::new();
        for (state, waited) in self.trace.iter().zip(&self.waited) {
            shown.extend(waited.as_ref().map(|waited| format!("+{waited}")));
            shown.push(state.clone());
        }
        let gone = if self.gone { " (gone)" } else { "" };
        let said = if self.said.is_empty() {
            String::new()
        } else {
            saying(&self.said)
        };
        let rests = self.rests.map(resting).unwrap_or_default();
        format!("{}{gone}{said}{rests}", shown.join(" > "))
    }

    /// Why the record `id` does not rest as `expect` says, in words: what
    /// the case wants, and what the state its trace ends in says, or that
    /// it says none. None when the case names no `rests`, or the record
    /// rests so.
    fn rests_otherwise(&self, id: &str, expect: &Expect) -> Option<String> {
        let wanted = expect.rests?.word();
        let says = match (self.trace.last(), self.rests) {
            (_, Some(rests)) if rests == wanted => return None,
            (Some(state), Some(rests)) => format!("the state `{state}` says `{rests}`"),
            (Some(state), None) => format!("the state `{state}` says no `rests`"),
            (None, _) => "it was never held".to_string(),
        };
        Some(format!(
            "the case wants the record {id} to rest `{wanted}`, and {says}"
        ))
    }

    /// `held` as it ended in `weave`, with the names `said` for it, beside
    /// what `expect` says of it.
    fn of(
        weave: &Weave,
        held: Option<(&Held<Value>, bool)>,
        said: Vec<String>,
        expect: &Expect,
    ) -> Self {
        let log = held.map_or(&[][..], |(held, _)| &held.log);
        let before = std::iter::once(None).chain(log.iter().map(Some));
        let waited = log.iter().zip(before).map(|(entry, before)| {
            let since = before.filter(|_| entry.reason == Reason::After)?.at;
            let passed = Duration::from_millis(entry.at.saturating_sub(since));
            Some(write_duration(passed))
        });
        let last = log.last().and_then(|entry| weave.rests_of(&entry.to));
        let mut record = Self {
            rests: last.map(Rests::word),
            trace: log.iter().map(|entry| entry.to.clone()).collect(),
            waited: waited.collect(),
            gone: held.is_some_and(|(_, gone)| gone),
            record: held.map_or(Value::Null, |(held, _)| held.record.clone()),
            said,
            wanted: None,
        };
        let holds = expect.record.as_ref().is_none_or(|wanted| {
            wanted.iter().all(|(field, wanted)| {
                record
                    .record
                    .get(field)
                    .is_some_and(|has| holds(has, wanted))
            })
        });
        let said = expect.said.as_ref().is_none_or(|said| *said == record.said);
        let wanted = expect.rests.map(Rests::word);
        let rests = wanted.is_none_or(|wanted| record.rests == Some(wanted));
        if record.trace != expect.trace || !holds || !said || !rests {
            record.wanted = Some(Wanted {
                trace: expect.trace.clone(),
                record: expect.record.clone(),
                said: expect.said.clone(),
                rests: wanted,
            });
        }
        record
    }
}

/// Whether `has` holds what is `wanted`: an object holds each field wanted
/// of it, by this same rule; anything else is equal.
fn holds(has: &Value, wanted: &Value) -> bool {
    match (has, wanted) {
        (Value::Object(has), Value::Object(wanted)) => wanted
            .iter()
            .all(|(field, wanted)| has.get(field).is_some_and(|has| holds(has, wanted))),
        _ => has == wanted,
    }
}

/// What one case showed.
pub(super) struct Ran {
    /// Each record the case expects, by its `id`.
    pub records: BTreeMap<String, Record>,
    /// What failed beside a trace.
    pub failures: Vec<String>,
    /// Each way out a record took.
    pub taken: BTreeSet<Way>,
}

/// The place: the host over a store in memory, and what the case has left
/// to say.
struct Place<'a> {
    host: Host<Value, MemoryStore<Value>>,
    case: &'a Case,
    /// The case's folder, which a recorded reply is named from.
    folder: &'a Path,
    /// The time, in Unix milliseconds: it moves only when the host is
    /// woken.
    now: u64,
    /// When the host asked to be woken.
    wake: Option<u64>,
    /// Each command the host said to start, not yet ended.
    waiting: VecDeque<Started>,
    /// Each ask the host said to make, not yet ended.
    asking: VecDeque<Asked>,
    /// How many times each command was called, and each model asked, for
    /// each record's `id`.
    calls: BTreeMap<(String, String), usize>,
    /// Every record held, as the store last showed it.
    held: Vec<Held<Value>>,
    /// Every record that is gone, as it was last held.
    gone: Vec<Held<Value>>,
    /// The names said for each record, by the ID it is held under, in
    /// order (decision 0046).
    said: BTreeMap<String, Vec<String>>,
    failures: Vec<String>,
}

impl<'a> Place<'a> {
    /// Post `record`, with its `id` as the post's key: a record posted a
    /// second time is held once. The key is the `id` in hexadecimal, as a
    /// key holds only printable ASCII.
    fn post(&mut self, record: &Value) {
        let key = case::id(record).map(|id| {
            let hex: String = id.bytes().map(|byte| format!("{byte:02x}")).collect();
            format!("\"{hex}\"")
        });
        let request = Request {
            method: "POST".to_string(),
            path: "/records".to_string(),
            query: None,
            content_type: Some("application/json".to_string()),
            authorization: None,
            idempotency_key: key,
            body: record.to_string().into_bytes(),
        };
        let (response, wake) = self.host.fetch(&request, self.now);
        if response.status >= 300 {
            let (status, why) = (response.status, response.body.trim());
            self.failures
                .push(format!("a post was refused, {status}: {why}"));
        }
        self.heard(wake);
    }

    /// Take what the host said since it was last told something: the
    /// commands to start, and a time to wake it that is sooner.
    fn heard(&mut self, sooner: Option<u64>) {
        self.wake = sooner.or(self.wake);
        self.waiting.extend(self.host.commands());
        self.asking.extend(self.host.asks());
        // The log is the place's own: a case reads the record's.
        let _ = self.host.log();
        // The events are the stand-in's, which is told them and never run:
        // a case reads what was said.
        for delivery in self.host.deliveries() {
            if let (Kind::Said, Some(name)) = (delivery.event.kind, delivery.event.data.say) {
                let subject = delivery.event.subject;
                self.said.entry(subject).or_default().push(name);
            }
        }
        // The store in memory cannot fail.
        let held = self.host.store().every_held().unwrap_or_default();
        let before = std::mem::replace(&mut self.held, held);
        let gone = before
            .into_iter()
            .filter(|before| self.held.iter().all(|now| now.id != before.id));
        self.gone.extend(gone);
    }

    /// End the command `started` names as the case's next answer says.
    fn end(&mut self, started: &Started) {
        let command = match &started.line {
            Line::String(line) => line.clone(),
            Line::List(line) => line.join(" "),
        };
        let answer = self
            .next_answer(
                &command,
                &started.record,
                &format!("`{command}` was called"),
            )
            .and_then(|answer| {
                let mut keys = answer.ask_keys();
                // **`STOL-ended`.** A command's answer may say `ended`, one
                // of its own words, in place of `exit`.
                let ended = match answer.ended.as_deref() {
                    None => None,
                    Some(word) => {
                        keys.retain(|key| *key != "ended");
                        let words: Vec<&str> = Unexited::ALL.iter().map(|un| un.word()).collect();
                        Some(Unexited::of(word).ok_or_else(|| {
                            format!(
                                "the answer for `{command}` says `ended` is `{word}`, which only \
                                 an ask says; a command's is one of {}",
                                listed(&words)
                            )
                        })?)
                    }
                };
                if keys.is_empty() {
                    return Ok((answer, ended));
                }
                Err(format!(
                    "the answer for `{command}` writes {}, which only an answer for an ask writes",
                    listed(&keys)
                ))
            });
        let ran = match answer {
            Ok((answer, ended)) => {
                for posted in answer.post.iter().flatten() {
                    self.post(posted);
                }
                let mut printed = started.record.clone();
                if let (Some(record), Some(set)) = (printed.as_object_mut(), &answer.set) {
                    record.extend(set.clone());
                }
                let ran = stol_host::host::Ran {
                    end: End::Status(answer.exit.unwrap_or_default()),
                    stdout: printed.to_string().into_bytes(),
                    stderr: answer.stderr.clone().unwrap_or_default().into_bytes(),
                    timed_out: false,
                };
                unexited(ran, ended)
            }
            Err(why) => {
                self.failures.push(why.clone());
                stol_host::host::Ran {
                    end: End::Status(NO_ANSWER),
                    stdout: Vec::new(),
                    stderr: why.into_bytes(),
                    timed_out: false,
                }
            }
        };
        // The store in memory keeps every ending.
        let (_, wake) = self.host.command_ended(started.number, &ran, self.now);
        self.heard(wake);
    }

    /// The case's next answer of `name`, a command or a model, for
    /// `record`, counting the call; or why there is none, after `called`.
    fn next_answer(
        &mut self,
        name: &str,
        record: &Value,
        called: &str,
    ) -> Result<&'a Answer, String> {
        let case = self.case;
        let id = case::id(record).ok_or_else(|| format!("{called} for a record with no `id`"))?;
        let calls = self
            .calls
            .entry((name.to_string(), id.clone()))
            .or_default();
        *calls += 1;
        let of = case.answers.get(name).and_then(|of| of.get(&id));
        of.and_then(|answers| answers.get(*calls - 1))
            .ok_or_else(|| {
                format!("the case has no answer {calls} of `{name}` for the record {id}")
            })
    }

    /// **`STOL-ask-stand-in`.** End the ask `asked` names as the case's next
    /// answer for its model says. An ask with no answer left, or whose
    /// answer cannot be told, ends `unanswered`, and the case says why.
    fn end_ask(&mut self, asked: &Asked) {
        let model = asked.ask.model.clone();
        let folder = self.folder;
        let ending = self
            .next_answer(
                &model,
                &asked.record,
                &format!("the model `{model}` was asked"),
            )
            .and_then(|answer| {
                let keys = answer.command_keys();
                if !keys.is_empty() {
                    return Err(format!(
                        "the answer for the ask of `{model}` writes {}, which only an answer for a \
                         command writes",
                        listed(&keys)
                    ));
                }
                ask::ending(&asked.ask, answer, folder, self.now)
            });
        let ending = ending.unwrap_or_else(|why| {
            self.failures.push(why);
            Ending::Failed {
                failed: Failed::Unanswered,
                status: None,
                wait: None,
                log: Map::new(),
            }
        });
        // The store in memory keeps every ending.
        let (_, wake) = self
            .host
            .command_ended(asked.number, &ending.ran(), self.now);
        self.heard(wake);
    }

    /// Go on until no command or ask waits and the host asks for no wake;
    /// or say that the case did not settle.
    fn settle(&mut self) {
        for _ in 0..STEPS {
            if let Some(started) = self.waiting.pop_front() {
                self.end(&started);
            } else if let Some(asked) = self.asking.pop_front() {
                self.end_ask(&asked);
            } else if let Some(at) = self.wake.take() {
                self.now = self.now.max(at);
                let next = self.host.alarm(self.now);
                self.heard(next);
            } else {
                return;
            }
        }
        self.failures.push(format!(
            "the weave did not settle within {STEPS} steps: a record still moves"
        ));
    }
}

/// The adapter a case's stol is told of, hearing each name in `said`, so
/// that the host says what a weave says: it is never run, and only what it
/// is told is read.
fn stand_in(said: &[&str]) -> Adapter {
    Adapter {
        to: AdapterTo::Command("stol test".to_string()),
        hears: said
            .iter()
            .map(|name| Heard::Say((*name).to_string()))
            .collect(),
    }
}

/// Run `case`, whose file is in `folder`, on a stol of `weave`, whose name
/// is `name` and whose file says `text`; or why the weave makes no stol.
pub(super) fn run(
    weave: &Weave,
    name: &str,
    text: &str,
    case: &Case,
    folder: &Path,
) -> Result<Ran, String> {
    let parts = weave.clone().parts::<Value, ()>(name).map_err(reasons)?;
    let told = Told {
        weave: WeaveId::of(name, text.as_bytes()),
        written: Some(text.to_string()),
        token: None,
        adapters: vec![stand_in(&parts.carry.said())],
        log_keep: LOG_KEEP,
    };
    // The store in memory cannot fail.
    let Ok(host) = Host::new(placed(parts, ENDPOINT)?, MemoryStore::new(), told);
    let mut place = Place {
        host,
        case,
        folder,
        now: 0,
        wake: None,
        waiting: VecDeque::new(),
        asking: VecDeque::new(),
        calls: BTreeMap::new(),
        held: Vec::new(),
        gone: Vec::new(),
        said: BTreeMap::new(),
        failures: Vec::new(),
    };
    for record in &case.post {
        place.post(record);
    }
    place.settle();

    let ended = || {
        let held = place.held.iter().map(|held| (held, false));
        held.chain(place.gone.iter().map(|gone| (gone, true)))
    };
    let mut failures = place.failures.clone();
    let mut records = BTreeMap::new();
    for (id, expect) in &case.expect {
        let held = ended().find(|(held, _)| case::id(&held.record).as_ref() == Some(id));
        let said = held
            .and_then(|(held, _)| place.said.get(&held.id).cloned())
            .unwrap_or_default();
        let record = Record::of(weave, held, said, expect);
        failures.extend(record.rests_otherwise(id, expect));
        records.insert(id.clone(), record);
    }
    let mut taken = BTreeSet::new();
    for (held, _) in ended() {
        for entry in &held.log {
            if let (Some(from), Some(on)) = (&entry.from, on(entry.reason)) {
                taken.insert(Way {
                    from: from.clone(),
                    to: entry.to.clone(),
                    on,
                });
            }
        }
    }
    Ok(Ran {
        records,
        failures,
        taken,
    })
}

/// **`STOL-ended`.** `ran` as a case's answer that says `ended` has it end:
/// with no exit and nothing printed, as a place or the host before says it
/// (decision 0060, point 6); as it is when the answer says none.
fn unexited(ran: stol_host::host::Ran, ended: Option<Unexited>) -> stol_host::host::Ran {
    let (end, timed_out) = match ended {
        None => return ran,
        Some(Unexited::Timeout) => (End::Unwaited("it ran out of time".to_string()), true),
        Some(Unexited::Unstarted) => (End::Unwaited("it could not be started".to_string()), false),
        Some(Unexited::Restarted) => (End::Restarted, false),
    };
    stol_host::host::Ran {
        end,
        stdout: Vec::new(),
        timed_out,
        ..ran
    }
}
