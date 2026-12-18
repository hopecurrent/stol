//! `stol check`: print every fault the host would refuse a weave for
//! (decision 0026, point 2), then each warning: what the host starts but
//! is likely a slip. Given a threading, it checks the weave the threading
//! names, each model it reaches that the threading does not bind, and each
//! command the host would not find. Last it prints what the weave reaches
//! (decision 0058, point 20): with a threading, each model's address and
//! its key's variable, so whoever takes a weave in reads it before it runs.
//!
//! The faults are found by [`stol_tools::check`], in this process; this
//! file reads the files and says what was found, as lines or as one JSON
//! object, and the status `stol check` exits with.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use stol_engine::Verb;
use stol_engine::define::Weave;
use stol_host::ask::{Model, Service};
use stol_host::threading::{Adapter, Heard, UrlValue};
use stol_tools::check::Fault;

use crate::command;
use crate::threading::{self, Threading};

/// `stol check <weave>`: read the weave, from `stdin` when it is `-`, and
/// print each fault [`stol_tools::check::check`] finds to `out`, the file
/// first, then each of its [`stol_tools::check::warnings`], after
/// `warning: `, then each model the weave reaches, a line each,
/// `<weave>: reaches "<model>"` (`STOL-reaches`, decision 0058, point 20).
/// The status is 0 with no fault and 1 with any, the warnings
/// aside; a weave that
/// cannot be read is 2, with the reason on `err`: "has faults" and "could
/// not be checked" are not the same answer. With `json`, one object is
/// printed to `out` whatever is found, the reason included, and, when the
/// weave writes `reaches`, `reaches`: an object for each model, `{ "model" }`.
pub fn check(
    weave: &str,
    json: bool,
    stdin: impl Read,
    out: &mut impl Write,
    err: &mut impl Write,
) -> u8 {
    let text = if weave == "-" {
        std::io::read_to_string(stdin)
    } else {
        std::fs::read_to_string(weave)
    };
    let text = match text {
        Ok(text) => text,
        Err(error) if json => {
            let unread = serde_json::json!({ "weave": weave, "error": error.to_string() });
            // A reader that has gone is not a fault of the weave.
            let _ = writeln!(out, "{unread}");
            return 2;
        }
        Err(error) => {
            // Nowhere is left to say that stderr could not be written.
            let _ = writeln!(err, "stol: {weave}: {error}");
            return 2;
        }
    };
    let faults = stol_tools::check::check(&text);
    let warnings = stol_tools::check::warnings(&text);
    let reaches = reaches_of(&text, None);
    if json {
        let mut checked =
            serde_json::json!({ "weave": weave, "faults": faults, "warnings": warnings });
        if let Some(reaches) = &reaches {
            checked["reaches"] = serde_json::json!(reaches);
        }
        let _ = writeln!(out, "{checked}");
        return u8::from(!faults.is_empty());
    }
    print_said(out, weave, &faults, &warnings);
    print_reached(out, weave, reaches.as_deref().unwrap_or_default());
    u8::from(!faults.is_empty())
}

/// **`STOL-reaches`** (decision 0058, point 20). What the weave `text`
/// reaches, a model each, in the order `reaches.models` lists them: none
/// when it writes no `reaches`, or cannot be read. With `bound`, a
/// threading's `models`, each says where it is sent: its address up to its
/// query, or `$NAME` for one a variable holds; its key's variable, `$NAME`,
/// never the key; and its `service`. A model not bound says so.
fn reaches_of(
    text: &str,
    bound: Option<&BTreeMap<String, Model>>,
) -> Option<Vec<serde_json::Value>> {
    let weave = Weave::from_json(text).ok()?;
    let models = weave.reached()?;
    let reached = models.iter().map(|name| {
        let Some(bound) = bound else {
            return serde_json::json!({ "model": name });
        };
        let Some(model) = bound.get(name) else {
            return serde_json::json!({ "model": name, "bound": false });
        };
        let url = match &model.url {
            UrlValue::Text(url) => stol_host::event::label(url),
            UrlValue::Env(from) => format!("${}", from.env),
        };
        serde_json::json!({
            "model": name,
            "bound": true,
            "url": url,
            "key": model.key.as_ref().map(|from| format!("${}", from.env)),
            "service": model.service.map(Service::word),
        })
    });
    Some(reached.collect())
}

/// Each model of [`reaches_of`], a line each after the weave `shown`.
fn print_reached(out: &mut impl Write, shown: &str, reached: &[serde_json::Value]) {
    for model in reached {
        let name = serde_json::to_string(&model["model"]).unwrap_or_default();
        let mut line = format!("{shown}: reaches {name}");
        match model.get("bound").and_then(serde_json::Value::as_bool) {
            None => {}
            Some(false) => line.push_str(": not bound"),
            Some(true) => {
                line.push_str(": ");
                line.push_str(model["url"].as_str().unwrap_or_default());
                match model["key"].as_str() {
                    Some(key) => line.push_str(&format!(", key {key}")),
                    None => line.push_str(", no key"),
                }
                if let Some(service) = model["service"].as_str() {
                    line.push_str(&format!(", service {service}"));
                }
            }
        }
        // A reader that has gone is not a fault of the weave.
        let _ = writeln!(out, "{line}");
    }
}

/// Decision 0059, point 12, as corrected. A warning at each model of the
/// threading `written` that the weave reaches, of `bound`, with no token
/// cap: its `body` writes neither `max_completion_tokens` nor `max_tokens`,
/// code `no-token-cap`; or, for an `ollama` model, only
/// `max_completion_tokens`, which Ollama 0.35.0 does not obey, code
/// `ollama-cap-not-obeyed`. Neither stops the start, and stol sends what
/// the threading writes.
fn uncapped(written: &str, reached: &[String], bound: &BTreeMap<String, Model>) -> Vec<Fault> {
    let mut warnings = Vec::new();
    for name in reached {
        let Some(model) = bound.get(name) else {
            continue;
        };
        let completion = model.body.contains_key("max_completion_tokens");
        let tokens = model.body.contains_key("max_tokens");
        let said = serde_json::to_string(name).unwrap_or_default();
        let (code, message) = if !completion && !tokens {
            (
                "no-token-cap",
                format!(
                    "the model {said} has no token cap: its \"body\" writes neither \"max_completion_tokens\" nor \"max_tokens\", so a reply may run as long as the service lets it"
                ),
            )
        } else if completion && !tokens && model.service == Some(Service::Ollama) {
            (
                "ollama-cap-not-obeyed",
                format!(
                    "the model {said} is an ollama model whose only token cap is \"max_completion_tokens\", which Ollama does not obey: write \"max_tokens\" in its \"body\" as well"
                ),
            )
        } else {
            continue;
        };
        let path = ["models", name.as_str()];
        warnings.push(stol_tools::check::at(written, &path, code, message));
    }
    warnings
}

/// Each fault of the weave `shown`, one a line after the file, then each
/// warning after `warning: `.
pub(crate) fn print_said(out: &mut impl Write, shown: &str, faults: &[Fault], warnings: &[Fault]) {
    for fault in faults {
        // A reader that has gone, as `head` goes, is not a fault of the weave.
        let _ = writeln!(out, "{shown}:{fault}");
    }
    for warning in warnings {
        let (line, column, message) = (warning.line, warning.column, &warning.message);
        let _ = writeln!(out, "{shown}:{line}:{column}: warning: {message}");
    }
}

/// `stol check --host <threading>`: check the weave the threading names,
/// found beside the threading as a host finds it ([`threading::beside`]), as
/// [`check`] does, then each command the host's start would refuse it
/// for (`command::unfound`), as the threading's `image` says where
/// it runs, each said at its state's command key, code `missing-command`.
/// Before those, each model the weave reaches that the threading does not
/// bind, in the words the start refuses it in, at its name under
/// `reaches.models`, code `model-not-bound` (`STOL-reaches`, decision
/// 0058, point 19). A threading that does not parse, names no weave, or
/// has an adapter that hears nothing, is a fault of the threading's own
/// file; so is a name an adapter hears that no way out of the weave says,
/// placed at the name, code `never-said` (`STOL-hears`). A threading with a
/// `wrangler.jsonc` beside it is a Worker's, as `scripts/deploy` tells the
/// place: a weave with a call that is a command is then one more fault,
/// code `worker-runs-no-command`, at the top of the weave, in the words the
/// Worker refuses it in (`STOL-worker-requests`, decision 0045). The weave's
/// warnings follow, as [`check`] says them, and a warning at each way out
/// that says a name no adapter hears, code `unheard-say`. A threading or a
/// weave that cannot be read is 2, as in [`check`]. With `json`, one object
/// is printed whatever is found, as [`check`] prints, with `threading` and,
/// when the threading has faults of its own beside the weave's,
/// `threading_faults`.
///
/// Last, the threading's own warnings, at each model the weave reaches with
/// no token cap it obeys (decision 0059, point 12; `threading_warnings` in
/// JSON), and what the weave reaches, as [`check`] prints it, each model
/// with where it is sent (`STOL-reaches`, decision 0058, point 20).
pub fn check_threading(
    threading: &Path,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> u8 {
    let threading_said = threading.display().to_string();
    let found = faults_of_threading(threading);
    let mut object = serde_json::json!({ "threading": threading_said });
    let weave = match &found {
        Ok(found) => found.weave.clone(),
        Err((weave, _)) => weave.clone(),
    };
    if let Some(weave) = &weave {
        object["weave"] = serde_json::json!(weave);
    }
    let shown = weave.unwrap_or_else(|| threading_said.clone());
    match found {
        Ok(found) if json => {
            object["faults"] = serde_json::json!(found.faults);
            object["warnings"] = serde_json::json!(found.warnings);
            if !found.threading.is_empty() {
                object["threading_faults"] = serde_json::json!(found.threading);
            }
            if !found.threading_warnings.is_empty() {
                object["threading_warnings"] = serde_json::json!(found.threading_warnings);
            }
            if let Some(reaches) = &found.reaches {
                object["reaches"] = serde_json::json!(reaches);
            }
            // A reader that has gone is not a fault of the weave.
            let _ = writeln!(out, "{object}");
            found.code()
        }
        Ok(found) => {
            print_said(out, &shown, &found.faults, &[]);
            print_said(out, &threading_said, &found.threading, &[]);
            print_said(out, &shown, &[], &found.warnings);
            print_said(out, &threading_said, &[], &found.threading_warnings);
            print_reached(out, &shown, found.reaches.as_deref().unwrap_or_default());
            found.code()
        }
        Err((_, error)) if json => {
            object["error"] = serde_json::json!(error);
            let _ = writeln!(out, "{object}");
            2
        }
        Err((_, error)) => {
            // Nowhere is left to say that stderr could not be written.
            let _ = writeln!(err, "stol: {error}");
            2
        }
    }
}

/// What [`check_threading`] finds.
struct Found {
    /// The weave the faults and warnings are in: none when they are the
    /// threading's own.
    weave: Option<String>,
    faults: Vec<Fault>,
    warnings: Vec<Fault>,
    /// The faults of the threading's own file, beside a weave's.
    threading: Vec<Fault>,
    /// The warnings of the threading's own file.
    threading_warnings: Vec<Fault>,
    /// What the weave reaches, as [`reaches_of`] says it.
    reaches: Option<Vec<serde_json::Value>>,
}

impl Found {
    /// The faults of the threading's own file alone.
    fn threading(fault: Fault) -> Self {
        Self {
            weave: None,
            faults: vec![fault],
            warnings: Vec::new(),
            threading: Vec::new(),
            threading_warnings: Vec::new(),
            reaches: None,
        }
    }

    /// 1 when anything is a fault, else 0.
    fn code(&self) -> u8 {
        u8::from(!self.faults.is_empty() || !self.threading.is_empty())
    }
}

/// What [`check_threading`] finds in `threading` and the weave it names; a
/// file that cannot be read is why, with the weave when it was the weave
/// that could not be.
fn faults_of_threading(threading: &Path) -> Result<Found, (Option<String>, String)> {
    let read = |path: &Path| {
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let written = read(threading).map_err(|error| (None, error))?;
    // The weave is found beside the threading, as the host finds it.
    let document =
        Threading::from_json(&written).map(|document| threading::beside(document, threading));
    let (weave, leaves, adapters, inside, models) = match document {
        Ok(Threading {
            weave: Some(weave),
            leaves,
            adapters,
            image,
            models,
            ..
        }) => (weave, leaves, adapters, image.is_some(), models),
        Ok(_) => {
            let message = "the threading names no weave: say which with \"weave\"".to_string();
            let fault = stol_tools::check::at(&written, &[], "no-weave", message);
            return Ok(Found::threading(fault));
        }
        Err(error) => {
            let mut fault = stol_tools::check::unread(&error);
            if fault.code == "not-a-weave" {
                fault.code = "not-a-threading";
            }
            return Ok(Found::threading(fault));
        }
    };
    let text = read(Path::new(&weave)).map_err(|error| (Some(weave.clone()), error))?;
    let mut faults = stol_tools::check::check(&text);
    let mut warnings = Vec::new();
    let mut threading_faults = Vec::new();
    // A weave that does not build says only why: the host stops there too.
    let read = Weave::from_json(&text).ok();
    let reached = read
        .as_ref()
        .and_then(Weave::reached)
        .map(<[String]>::to_vec)
        .unwrap_or_default();
    let parts = read.and_then(|weave| weave.parts::<serde_json::Value, ()>("weave").ok());
    if let Some(parts) = parts {
        let unbound = stol_host::threading::models_unbound(&reached, &models);
        faults.extend(unbound.into_iter().map(|(place, why)| {
            let place = place.to_string();
            let path = ["reaches", "models", &place];
            stol_tools::check::at(&text, &path, "model-not-bound", why)
        }));
        let leaves = leaves
            .into_iter()
            .map(|(name, leaf)| (name, leaf.leaf()))
            .collect();
        let beside = threading.parent().unwrap_or(Path::new(""));
        if beside.join("wrangler.jsonc").is_file()
            && let Some(why) = stol_host::threading::commands_refused(&parts.commands)
        {
            faults.push(stol_tools::check::at(
                &text,
                &[],
                "worker-runs-no-command",
                why,
            ));
        }
        let folder = Path::new(&weave).parent().unwrap_or(Path::new(""));
        let missing = command::unfound(&leaves, &parts.commands, folder, inside);
        faults.extend(missing.into_iter().map(|missing| {
            let key = match missing.verb {
                Verb::Run => "run",
                Verb::Take => "take",
                Verb::Query => "query",
            };
            let path = ["state", &missing.state, key];
            stol_tools::check::at(&text, &path, "missing-command", missing.to_string())
        }));
        let said = parts.carry.said();
        threading_faults = never_said(&written, &adapters, &said);
        warnings = unheard_says(&text, &stol_host::threading::unhearing(&adapters, &said));
    }
    warnings.splice(0..0, stol_tools::check::warnings(&text));
    Ok(Found {
        weave: Some(weave),
        faults,
        warnings,
        threading: threading_faults,
        threading_warnings: uncapped(&written, &reached, &models),
        reaches: reaches_of(&text, Some(&models)),
    })
}

/// **`STOL-hears`.** A fault at each name an adapter of the threading
/// `written` hears that no way out says, of those in `said`: the host would
/// not start with it.
fn never_said(written: &str, adapters: &[Adapter], said: &[&str]) -> Vec<Fault> {
    let mut faults = Vec::new();
    for (index, adapter) in adapters.iter().enumerate() {
        for (place, heard) in adapter.hears.iter().enumerate() {
            let Heard::Say(name) = heard else { continue };
            if said.contains(&name.as_str()) {
                continue;
            }
            let (index, place) = (index.to_string(), place.to_string());
            let message = format!(
                "the adapter hears {name:?}, which no way out of the weave says, so it would never be told it: hear \"trace\", one of the six types, or a name a way out says; the stol would not start"
            );
            let path = ["adapters", &index, "hears", &place];
            faults.push(stol_tools::check::at(written, &path, "never-said", message));
        }
    }
    faults
}

/// **`STOL-hears`.** A warning at each way out of the weave `text` that
/// says one of `unheard`: it is said, and no adapter is told it.
fn unheard_says(text: &str, unheard: &[&str]) -> Vec<Fault> {
    let Ok(serde_json::Value::Object(tree)) = serde_json::from_str(text) else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    let states = tree.get("state").and_then(serde_json::Value::as_object);
    for (state, body) in states.into_iter().flatten() {
        let ways = body.get("move").and_then(serde_json::Value::as_array);
        for (index, way) in ways.into_iter().flatten().enumerate() {
            let Some(name) = way.get("say").and_then(serde_json::Value::as_str) else {
                continue;
            };
            if !unheard.contains(&name) {
                continue;
            }
            let index = index.to_string();
            let message = format!(
                "{name:?} is said here and no adapter of the threading hears it: an adapter hears it with \"hears\": [{name:?}]"
            );
            let path = ["state", state.as_str(), "move", &index, "say"];
            warnings.push(stol_tools::check::at(text, &path, "unheard-say", message));
        }
    }
    warnings
}

#[cfg(test)]
mod tests;
