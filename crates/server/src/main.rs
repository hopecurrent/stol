//! The `stol` binary: read what the host is told, start one stol, and serve
//! it.
//!
//! The binary holds no domain knowledge. What it is told is a threading
//! ([`stol_server::threading`]): `--host <file>` reads one, and every other flag
//! says one thing a document says, so the flags build a document too, and a
//! flag given beside a file stands over the file. Nothing is polled, so
//! `--upstream` and `--poll-ms` are gone.
//!
//! A weave alone is enough to start a stol: `stol <weave.json>`.
//! Each effect's command is then the `sh` its run carries or the file
//! `leaves/<effect>` beside the weave, and a posted record is placed
//! at the weave's start (`STOL-start`).
//!
//! From there [`stol_server::threading`] reads the weave from the file the
//! document names, and the host in [`stol_server::stol`] owns the listener, the router, the
//! manifest this process serves at `/.well-known/stol.json`, and every call
//! to the stol's `step`.
//!
//! `stol check <weave>` serves nothing: it prints every fault the host
//! would refuse the weave for (decision 0026, point 2), then each warning:
//! what the host starts but is likely a slip. `stol check --host
//! <threading>` checks the weave a threading names, each command the
//! host would not find, and what its adapters hear: that is
//! [`stol_server::check`]. `stol graph <weave>`
//! serves nothing either: it prints the weave as Mermaid, to be read by a
//! person (item 24.17): that is [`stol_server::graph`].
//!
//! `stol --version` prints `stol`, then the build, and exits 0
//! (`STOL-version`).

use std::error::Error;
use std::future::Future;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::LazyLock;

use clap::{Parser, Subcommand};
use stol_engine::define::write_duration;
// `svg` is here for `dash`, which reaches it as `super::svg`.
use stol_server::graph::{Format, svg};
use stol_server::system::told_to_stop;
use stol_server::threading::{self, Threading, WrittenLeaf};
use stol_server::{check, command, graph, new, test};

mod dash;
mod lsp;

/// What `stol --version` prints after the name: the build, as the health
/// reply's `releaseId` says it (`STOL-version`).
static VERSION: LazyLock<String> = LazyLock::new(stol_host::serve::release_id);

/// The command line.
#[derive(Debug, Parser)]
#[command(
    name = "stol",
    version = VERSION.as_str(),
    about = "Serve one stol's HTTP surface, or write, check or draw a weave",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    /// What to do in place of serving a stol.
    #[command(subcommand)]
    tool: Option<Tool>,

    /// A threading: one JSON file that says everything the flags below
    /// say, and what no flag says: each leaf's time limit. A flag given too
    /// stands over it.
    #[arg(long = "host", value_name = "FILE")]
    host: Option<PathBuf>,

    /// Port to serve on. 3000 when neither this nor the threading says.
    #[arg(short = 'p', long = "port", value_name = "PORT")]
    port: Option<u16>,

    /// The address to listen on; the unspecified address is every interface.
    /// 127.0.0.1, loopback, when neither this nor the threading says.
    #[arg(long = "listen", value_name = "ADDRESS")]
    listen: Option<String>,

    /// The stol's name, which its manifest carries, e.g. dev-stol. The
    /// weave's file name without `.stol.json` or `.json` when it is not
    /// given.
    #[arg(long = "name", value_name = "NAME")]
    name: Option<String>,

    /// The weave to serve: the path of a weave's JSON document, as
    /// `examples/weaves/dev.stol.json`.
    #[arg(long = "weave", value_name = "WEAVE")]
    weave: Option<String>,

    /// The weave to serve, as `--weave` gives it: `stol weaves/club.json`.
    #[arg(value_name = "WEAVE", conflicts_with = "weave")]
    weave_alone: Option<String>,

    /// The flag the weave was named with before the last sweep (decision
    /// 0030): known, so that it is refused in words.
    #[arg(long = "draft", value_name = "WEAVE", hide = true, value_parser = no_draft)]
    _old_draft: Option<String>,

    /// File to keep the stol's records in, so a restart loses none. Without
    /// it they are kept in memory.
    #[arg(long = "data", value_name = "FILE")]
    data: Option<PathBuf>,

    /// A command that carries out one of the stol's effects, as
    /// `<effect>=<command>`. The command is run with `sh -c`, is handed the
    /// effect's envelope as JSON on stdin, and prints one JSON object.
    /// Repeatable. Its time limit, and the entry states of what it gives,
    /// are the threading's for that effect.
    #[arg(long = "run", value_name = "EFFECT=COMMAND", value_parser = command::parse)]
    run: Vec<(String, String)>,

    /// Stop, as at a request to terminate, when standard input closes. For
    /// a program that starts a stol and holds the other end of a pipe to
    /// it: however that program ends, the stol ends too, with the commands
    /// it runs. What is written to the pipe is not read as anything.
    #[arg(long = "stop-with-stdin")]
    stop_with_stdin: bool,
}

/// `--draft`, refused: the flag is `--weave` now (decision 0030).
fn no_draft(_: &str) -> Result<String, String> {
    Err("--draft is not read: name the weave with --weave".to_string())
}

impl Cli {
    /// What the flags say, as the threading they spell: a flag that was
    /// not given says nothing.
    fn document(&self) -> Threading {
        Threading {
            weave: self.weave.clone().or_else(|| self.weave_alone.clone()),
            port: self.port,
            listen: self.listen.clone(),
            data: self.data.clone(),
            leaves: self
                .run
                .iter()
                .map(|(effect, command)| {
                    let leaf = WrittenLeaf {
                        command: Some(command.clone()),
                        limit: None,
                    };
                    (effect.clone(), leaf)
                })
                .collect(),
            token: None,
            adapters: Vec::new(),
            log_keep: None,
            image: None,
            variables: Vec::new(),
            models: std::collections::BTreeMap::new(),
            old_loom: None,
            old_draft: None,
            schema: None,
            folder: None,
        }
    }
}

/// What `stol` does in place of serving a stol: each reads a file and
/// prints, and touches no clock and no network (decision 0026, point 4).
#[derive(Debug, Subcommand)]
enum Tool {
    /// Write the scaffold a new weave starts from: a weave `stol check`
    /// accepts with no fault, one case `stol test` runs and passes with no
    /// command run and no wait, and the folders a weave grows into (the
    /// leaves, the libraries, the guidelines, the prompts), so a weave
    /// begun by hand passes its own checks from the first commit. It
    /// writes nothing that is already there: a folder or a file it would
    /// write over is refused, and what it found is said. Exits 0 when the
    /// scaffold was written, 1 when the folder, or a file where it would
    /// go, is already there, and 2 when the name is not one a folder may
    /// have or a file could not be written.
    New {
        /// The weave's name, and the folder to write it in: `stol new
        /// club` writes `club/club.stol.json`.
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Print every fault the host would refuse a weave for at its start,
    /// one a line, as `<file>:<line>:<column>: <message>`, then each
    /// warning, as `<file>:<line>:<column>: warning: <message>`: what the
    /// host starts the weave with but is likely a slip, as a way out to a
    /// state the weave does not write under `state`. Exits 0 when there is
    /// no fault, warnings or not, 1 when there is any, and 2 when the weave
    /// cannot be read. Given a threading in place of a weave, it checks the
    /// weave the threading names, and says each command the host would not
    /// find.
    Check {
        /// The weave's file, or `-` to read the weave from stdin.
        #[arg(value_name = "WEAVE", required_unless_present = "host")]
        weave: Option<String>,
        /// A threading: check the weave it names, and that each command
        /// is found.
        #[arg(long = "host", value_name = "FILE", conflicts_with = "weave")]
        host: Option<PathBuf>,
        /// Print one JSON object whatever is found: `{"weave": <file>,
        /// "faults": [...], "warnings": [...]}`, each fault `{"line",
        /// "column", "path", "code", "message"}`; `path` is a JSON Pointer
        /// (RFC 6901) to what the fault is about, `code` a stable kebab-case
        /// name of its kind (`dead-way-out`, `unknown-start`, ...). Each
        /// warning is written as a fault is (`unwritten-state`), `[]` when
        /// there is none; `faults` is only what the host refuses. A weave that cannot be
        /// read is `{"weave": <file>, "error": <reason>}`. With `--host`,
        /// the object also has `"threading": <file>`, and has no `weave`
        /// when the faults are the threading's. The exit statuses are the
        /// same.
        #[arg(long)]
        json: bool,
    },
    /// Print a weave as Mermaid's stateDiagram-v2, or as `--format` says,
    /// and exit 0: every state and every way out, top to bottom, the main
    /// path first, short labels. Nothing is left out, so there is no
    /// `--all`: it is refused as any unknown flag is. A weave with faults
    /// is not drawn: its faults are printed on stderr as `check` prints
    /// them, `<weave>:<line>:<column>: <message>`, and it exits 1; one that
    /// cannot be read exits 2. Its warnings are not printed and do not
    /// stop the drawing.
    Graph {
        /// The weave's file, or `-` to read the weave from stdin.
        #[arg(value_name = "WEAVE")]
        weave: String,
        /// What the drawing is written in.
        #[arg(long, value_enum, default_value_t = Format::Mermaid)]
        format: Format,
    },
    /// Run a weave's cases, in this process, and say whether every record
    /// went where its case says: one line a case, `ok` or `not ok`, with
    /// each record's trace under it, `id: a > b > c`; then the ways out no
    /// case took. A case is one JSON file: the records posted, how each
    /// command ends, and each record's trace. No command is run and no time
    /// is waited for. Exits 0 when every case passed, 1 when one did not or
    /// a weave has faults, and 2 when a case or a weave cannot be read.
    Test {
        /// Each case's file, or a folder: every `.json` under it but a
        /// weave's.
        #[arg(value_name = "CASE", required = true)]
        cases: Vec<PathBuf>,
        /// Print one JSON object whatever is found: `{"cases": [...],
        /// "weaves": [...], "unread": [...], "passed", "failed",
        /// "not_run"}`. The exit statuses are the same.
        #[arg(long)]
        json: bool,
    },
    /// Serve the Language Server Protocol on stdin and stdout: each weave
    /// opened or changed in an editor gets every fault `check` finds, as
    /// diagnostics.
    Lsp,
    /// Serve one page on 127.0.0.1 that shows each stol the threadings
    /// name: its health, whether it runs the weave here, and its drawing
    /// with the records held in each state, asked again every few seconds.
    /// It asks each stol, with its token, and changes nothing on any.
    /// What happened it reads from where `--events` says: ClickHouse as the
    /// reader `CLICKHOUSE_READER_USER` and `CLICKHOUSE_READER_KEY` hold.
    Dash {
        /// Each stol's threading: where it listens, its token's variable,
        /// its weave.
        #[arg(value_name = "THREADING", required = true)]
        threadings: Vec<PathBuf>,
        /// The port to serve the page on.
        #[arg(short = 'p', long = "port", default_value_t = dash::DASH_PORT)]
        port: u16,
        /// Where the stols' events are kept: the file a file adapter
        /// appends to, or the address of a ClickHouse, `https://host:port`.
        /// May be given more than once.
        #[arg(long = "events", value_name = "FILE or ADDRESS")]
        events: Vec<String>,
    },
}

/// Parse the CLI, then run the tool it names, or else the server. Each
/// tool is a file of its own, [`check`], [`graph`], [`lsp`] and [`dash`],
/// so this and [`run`] are the whole binary and can be called in-process
/// by a test.
fn main() -> ExitCode {
    let mut cli = Cli::parse();
    match cli.tool.take() {
        Some(Tool::New { name }) => {
            let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
            ExitCode::from(new::write(&name, &mut out, &mut err))
        }
        Some(Tool::Check { weave, host, json }) => {
            let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
            let stdin = std::io::stdin();
            ExitCode::from(match host {
                Some(threading) => check::check_threading(&threading, json, &mut out, &mut err),
                None => check::check(&weave.unwrap_or_default(), json, stdin, &mut out, &mut err),
            })
        }
        Some(Tool::Graph { weave, format }) => {
            let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
            ExitCode::from(graph::draw(
                &weave,
                format,
                std::io::stdin(),
                &mut out,
                &mut err,
            ))
        }
        Some(Tool::Test { cases, json }) => {
            let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
            ExitCode::from(test::test(&cases, json, &mut out, &mut err))
        }
        Some(Tool::Lsp) => lsp::run(),
        Some(Tool::Dash {
            threadings,
            port,
            events,
        }) => dash::serve(&threadings, port, &events),
        None => {
            let with_stdin = cli.stop_with_stdin;
            let until = async move {
                tokio::select! {
                    () = told_to_stop() => {}
                    () = stdin_closed(), if with_stdin => {}
                }
            };
            match run(cli, |_| until) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("stol: {error}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

/// Resolves when standard input is at its end, or cannot be read: whoever
/// held the other end of it is gone, or let it go.
async fn stdin_closed() {
    let (closed, told) = tokio::sync::oneshot::channel();
    // A thread of its own and not one of tokio's: a read of standard input
    // cannot be called off, and tokio waits for its threads when it stops.
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        let _ = closed.send(());
    });
    let _ = told.await;
}

/// Start the stol the threading names, as the document says: the
/// document is the file `--host` gives, with what the other flags say laid
/// over it, or the flags alone. Then serve until the future `until` makes
/// resolves, stop the stol, and return what the future resolved to.
///
/// The stol starts its own listener and router, so `run` binds nothing: it
/// starts the stol, prints where it serves, hands `until` the stol's base
/// URL, and waits. `main` passes a future that resolves when the process is
/// told to stop. A test passes one that is ready, or one that talks to the
/// stol at the URL it was handed: `run` starts the stol and returns without
/// starting a process or guessing a port.
#[tokio::main]
async fn run<F: Future>(
    cli: Cli,
    until: impl FnOnce(String) -> F,
) -> Result<F::Output, Box<dyn Error + Send + Sync>> {
    let flags = cli.document();
    let document = match &cli.host {
        Some(file) => flags.over(threading::read(file)?),
        None => flags,
    };
    let mut host = threading::settle(document)?;
    host.name.clone_from(&cli.name);
    println!("stol: {}", host.weave);

    // Port 0 lets the OS pick one; the manifest then carries the port actually
    // bound, so the endpoint it advertises is true (`STOL-http-manifest`).
    let stol = host.start().await?;

    let leaves = stol.leaves();
    for name in leaves.names() {
        if let Some(leaf) = leaves.of(name) {
            let limit = write_duration(leaf.limit);
            let command = leaf.command.as_deref().unwrap_or_default();
            println!("leaf {name} runs, for {limit} at most: {command}");
        }
    }

    let manifest = stol.manifest();
    println!("bound to {}", stol.bound());
    println!("{} listening on {}", manifest.name, stol.base_url());

    let outcome = until(stol.base_url().to_string()).await;
    stol.shutdown().await;
    Ok(outcome)
}

#[cfg(test)]
#[path = "main/tests.rs"]
mod tests;
