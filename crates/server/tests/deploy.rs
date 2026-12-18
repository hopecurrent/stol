//! `scripts/deploy <directory> [fly|cloudflare]`, which deploys a weave to
//! Fly.io or to a Cloudflare Worker and asks its `GET /health`.
//!
//! The spec has no requirement id for it: these tests cite plan item 23.18
//! and decisions 0029 (point 3: stol runs on Cloudflare and on Fly.io, and
//! `scripts/deploy <directory>` is the one way in) and 0031 (no address in
//! the source; a Fly.io app's name is read from `FLY_APP`).
//!
//! Nothing is deployed. `fly`, `wrangler` and `curl` are stand-ins,
//! small sh scripts first on the script's `PATH`: each writes its name and
//! its arguments to a log and answers what the test hands it in a variable.
//! The script is run by `sh`, and `sh` finds each by its name on every
//! system, so each is a program made with `program::program`. So the tests
//! count and check every command the script runs, and need no account, no
//! network and no Docker.
//!
//! `jq` and the SHA-256 tool are the machine's own. The script cannot run
//! without `jq` (its `needs` line), so a test of a run that reaches `jq`
//! fails on a machine without it, saying so: it is never passed unrun.
//! `scripts/setup` installs `jq` on macOS and Linux, and `scripts/setup
//! --check` names it when it is missing; GitHub's runners have it.

#[path = "support/program.rs"]
mod program;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use stol_engine::define::Weave;
use stol_host::serve::WeaveId;
use stol_host::threading::commands_refused;

type TestResult = Result<(), Box<dyn Error>>;

/// The token values the tests set: no command may be handed one.
const FLY_TOKEN: &str = "fly-token-never-an-argument";
const STOL_TOKEN: &str = "stol-token-never-an-argument";
const CF_TOKEN: &str = "cf-token-never-an-argument";

/// The stand-ins: each logs `name`, then each argument, separated by 0x1f
/// and ended by 0x1e, then answers from its variable.
const FAKES: [(&str, &str); 3] = [
    (
        "fly",
        r#"case "$1 $2" in
  "secrets list") printf '%s' "${FAKE_FLY_SECRETS:-[]}" ;;
  "deploy "*) exit "${FAKE_DEPLOY_EXIT:-0}" ;;
esac"#,
    ),
    (
        "wrangler",
        r#"case "$1 $2" in
  "secret list") printf '%s' "${FAKE_WRANGLER_SECRETS:-[]}" ;;
  "deploy "*) exit "${FAKE_DEPLOY_EXIT:-0}" ;;
esac"#,
    ),
    (
        "curl",
        r#"[ -n "${FAKE_HEALTH:-}" ] || exit 22
printf '%s' "$FAKE_HEALTH""#,
    ),
];

/// The folders of the system's own tools, as `sh` names them, which the
/// script's `PATH` holds after the stand-ins: `grep`, `cut`, the SHA-256
/// tool and the rest a `sh` script uses, and no `fly`, `wrangler` or `jq`
/// a person installed. On Windows, Git's `sh` reads `/usr/bin` and `/bin`
/// as its own folder of tools, and a `/sbin` it does not have as nothing.
const SYSTEM: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

/// A folder in the temporary directory, removed when dropped: `bin/` with
/// the stand-ins, and `jq` for a place made with [`Place::new`], the log
/// they write, and any weave directory a test makes.
struct Place(PathBuf);

impl Place {
    /// A place whose `bin/` holds the stand-ins and the machine's own
    /// `jq`: what a run that reaches `jq` needs.
    fn new(test: &str) -> Result<Self, Box<dyn Error>> {
        let place = Self::stand_ins(test)?;
        // The machine's own `jq`, on the script's `PATH` beside the
        // stand-ins: a program that runs it with what it is handed.
        let jq = found("jq").ok_or(
            "jq, which scripts/deploy runs, is not on this machine's PATH, so this test of \
             scripts/deploy cannot run here: scripts/setup installs it on macOS and Linux, and \
             scripts/setup --check names what is missing",
        )?;
        program::program(
            place.0.join("bin/jq"),
            &format!("exec {} \"$@\"", program::word(jq)),
        )?;
        Ok(place)
    }

    /// A place whose `bin/` holds the stand-ins alone: for a run that ends
    /// before the script asks for `jq`.
    fn stand_ins(test: &str) -> Result<Self, Box<dyn Error>> {
        let root = std::env::temp_dir().join(format!("stol-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin)?;
        for (name, answer) in FAKES {
            let script = format!(
                "{{ printf '%s\\037' {name} \"$@\"; printf '\\036'; }} >> \"$FAKE_LOG\"\n{answer}"
            );
            program::program(bin.join(name), &script)?;
        }
        Ok(Self(root))
    }

    /// A weave directory `name` holding `files`.
    fn dir(&self, name: &str, files: &[(&str, &str)]) -> Result<PathBuf, Box<dyn Error>> {
        let dir = self.0.join(name);
        std::fs::create_dir_all(&dir)?;
        for (file, text) in files {
            std::fs::write(dir.join(file), text)?;
        }
        Ok(dir)
    }

    /// Runs `scripts/deploy` with `arguments`, the stand-ins first on its
    /// `PATH` and the [`SYSTEM`] folders after them, and only the variables
    /// in `env` set besides `PATH`, `HOME` and the log's.
    fn deploy(&self, arguments: &[&str], env: &[(&str, &str)]) -> Result<Ran, Box<dyn Error>> {
        let script = repo().join("scripts/deploy");
        let log = self.0.join("log");
        let _ = std::fs::remove_file(&log);
        let path = std::env::join_paths(
            std::iter::once(self.0.join("bin")).chain(SYSTEM.iter().map(PathBuf::from)),
        )?;
        let output = Command::new("sh")
            .arg(script)
            .args(arguments)
            .env_clear()
            .env("PATH", path)
            .env("HOME", &self.0)
            .env("FAKE_LOG", &log)
            .env("STOL_DEPLOY_WAIT", "0")
            .envs(env.iter().copied())
            .current_dir(repo())
            .output()?;
        let calls = std::fs::read_to_string(&log)
            .unwrap_or_default()
            .split('\u{1e}')
            .filter(|call| !call.is_empty())
            .map(|call| {
                call.split('\u{1f}')
                    .filter(|word| !word.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .collect();
        Ok(Ran { output, calls })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a run did: how it ended, and each stand-in's call, its name first.
struct Ran {
    output: Output,
    calls: Vec<Vec<String>>,
}

impl Ran {
    fn code(&self) -> Option<i32> {
        self.output.status.code()
    }
    fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.output.stdout).into_owned()
    }
    fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.output.stderr).into_owned()
    }
    /// The calls to `tool`, without its name.
    fn of(&self, tool: &str) -> Vec<Vec<String>> {
        self.calls
            .iter()
            .filter(|call| call.first().map(String::as_str) == Some(tool))
            .map(|call| call.iter().skip(1).cloned().collect())
            .collect()
    }
    /// No argument of any call holds a token's value.
    fn no_token_in_arguments(&self) {
        for call in &self.calls {
            for word in call {
                for token in [FLY_TOKEN, STOL_TOKEN, CF_TOKEN] {
                    assert!(!word.contains(token), "a token is an argument: {call:?}");
                }
            }
        }
    }
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The program `tool`, as `sh` finds it by its name on this machine's
/// `PATH`, which is how the script finds it: its path, as `sh` writes it.
fn found(tool: &str) -> Option<String> {
    let output = Command::new("sh")
        .args(["-c", r#"command -v "$1""#, "sh", tool])
        .output()
        .ok()?;
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !path.is_empty()).then_some(path)
}

fn sha256_of(path: &Path) -> Result<String, Box<dyn Error>> {
    WeaveId::of("", &std::fs::read(path)?)
        .sha256
        .ok_or_else(|| "no sha256".into())
}

fn health(sha256: &str) -> String {
    format!(r#"{{"status":"pass","weave":{{"name":"issues","sha256":"{sha256}"}}}}"#)
}

const ISSUES: &str = "examples/issues";

/// A weave with no command: what a Worker runs (decision 0045).
const REQUESTS_ONLY: &str = r#"{ "weavecode": 0.1, "start": "inbox", "state": { "inbox": { "move": [{ "after": "1s", "go": "done" }] }, "done": {} } }
"#;

impl Place {
    /// A Worker's directory, `worker`: a `wrangler.jsonc`, and a
    /// `threading.json` naming `weave`, written as `w.stol.json`.
    fn worker(&self, weave: &str) -> Result<PathBuf, Box<dyn Error>> {
        self.worker_in("worker", weave)
    }

    /// [`Place::worker`], in the directory `name`.
    fn worker_in(&self, name: &str, weave: &str) -> Result<PathBuf, Box<dyn Error>> {
        self.dir(
            name,
            &[
                ("wrangler.jsonc", "{}"),
                ("threading.json", r#"{ "weave": "w.stol.json" }"#),
                ("w.stol.json", weave),
            ],
        )
    }
}

fn fly_env(health: &str) -> Vec<(&str, &str)> {
    vec![
        ("FLY_API_TOKEN", FLY_TOKEN),
        ("FLY_APP", "an-app"),
        ("STOL_IMAGE", "registry.example/an-app:abc"),
        ("STOL_TOKEN", STOL_TOKEN),
        (
            "FAKE_FLY_SECRETS",
            r#"[{"Name":"STOL_TOKEN","Digest":"d"}]"#,
        ),
        ("FAKE_HEALTH", health),
    ]
}

fn cloudflare_env(health: &str) -> Vec<(&str, &str)> {
    vec![
        ("CLOUDFLARE_API_TOKEN", CF_TOKEN),
        ("CLOUDFLARE_ACCOUNT_ID", "an-account"),
        ("STOL_ENDPOINT", "https://stol-issues.example.test/"),
        ("STOL_TOKEN", STOL_TOKEN),
        (
            "FAKE_WRANGLER_SECRETS",
            r#"[{"name":"STOL_TOKEN","type":"secret_text"}]"#,
        ),
        ("FAKE_HEALTH", health),
    ]
}

/// Plan item 23.18; decisions 0029, point 3, and 0031. For Fly.io the
/// script asks the app's secrets, deploys the image `STOL_IMAGE` to the app
/// `FLY_APP` with the directory's `fly.toml` and one machine, then asks
/// `https://$FLY_APP.fly.dev/health` and ends 0 when it serves the
/// directory's weave. No token is an argument.
#[test]
fn deploy_fly_deploys_the_app_fly_app_names_and_asks_its_health() -> TestResult {
    let place = Place::new("deploy-fly")?;
    let want = sha256_of(&repo().join(ISSUES).join("issues.stol.json"))?;
    let served = health(&want);
    let ran = place.deploy(&[ISSUES, "fly"], &fly_env(&served))?;
    assert_eq!(ran.code(), Some(0), "{}", ran.stderr());
    assert_eq!(
        ran.of("fly"),
        vec![
            vec!["secrets", "list", "--app", "an-app", "--json"],
            vec![
                "deploy",
                "--config",
                "examples/issues/fly.toml",
                "--app",
                "an-app",
                "--image",
                "registry.example/an-app:abc",
                "--ha=false",
            ],
        ]
    );
    let curl = ran.of("curl");
    assert_eq!(curl.len(), 1);
    assert_eq!(
        curl.first()
            .and_then(|call| call.last())
            .map(String::as_str),
        Some("https://an-app.fly.dev/health")
    );
    assert!(ran.stdout().contains(&format!("serves the weave {want}")));
    ran.no_token_in_arguments();
    Ok(())
}

/// Plan item 23.18. A place that answers `/health` with another weave's
/// SHA-256 fails the deploy, saying both.
#[test]
fn deploy_fails_when_health_serves_another_weave() -> TestResult {
    let place = Place::new("deploy-other-weave")?;
    let want = sha256_of(&repo().join(ISSUES).join("issues.stol.json"))?;
    let other = "0".repeat(64);
    let served = health(&other);
    let ran = place.deploy(&[ISSUES, "fly"], &fly_env(&served))?;
    assert_eq!(ran.code(), Some(1));
    assert!(
        ran.stderr().contains(&want) && ran.stderr().contains(&other),
        "{}",
        ran.stderr()
    );
    let unanswered = place.deploy(&[ISSUES, "fly"], &fly_env(""))?;
    assert_eq!(unanswered.code(), Some(1));
    assert!(
        unanswered.stderr().contains("saw no answer"),
        "{}",
        unanswered.stderr()
    );
    Ok(())
}

/// Plan item 23.18, and the rule that no secret or address is written: a
/// variable the place needs that is not set is named, every one, and
/// nothing is run.
#[test]
fn deploy_names_each_variable_not_set_and_runs_nothing() -> TestResult {
    let place = Place::new("deploy-unset")?;
    let fly = place.deploy(&[ISSUES, "fly"], &[])?;
    assert_eq!(fly.code(), Some(1));
    assert!(
        fly.stderr()
            .contains("not set: FLY_API_TOKEN FLY_APP STOL_IMAGE"),
        "{}",
        fly.stderr()
    );
    assert!(fly.calls.is_empty(), "{:?}", fly.calls);

    let some = place.deploy(
        &[ISSUES, "fly"],
        &[("FLY_APP", "an-app"), ("STOL_IMAGE", "i")],
    )?;
    assert!(
        some.stderr().contains("not set: FLY_API_TOKEN."),
        "{}",
        some.stderr()
    );
    assert!(some.calls.is_empty());

    let worker = place.worker(REQUESTS_ONLY)?;
    let cloudflare = place.deploy(&["--dry-run", &worker.to_string_lossy(), "cloudflare"], &[])?;
    assert_eq!(cloudflare.code(), Some(1));
    assert!(
        cloudflare
            .stderr()
            .contains("not set: CLOUDFLARE_API_TOKEN CLOUDFLARE_ACCOUNT_ID STOL_ENDPOINT"),
        "{}",
        cloudflare.stderr()
    );
    assert!(cloudflare.calls.is_empty());
    Ok(())
}

/// Decision 0031, points 1 and 2. Every variable the threading reads (its
/// token, an adapter's address and header, `variables`) must be a secret
/// of the app: those that are not are named, and nothing is deployed. A
/// directory holding only `fly.toml` is deployed to Fly.io unasked.
#[test]
fn deploy_fly_stops_on_a_secret_the_app_does_not_hold() -> TestResult {
    let place = Place::new("deploy-secrets")?;
    let dir = place.dir(
        "weave",
        &[
            ("fly.toml", "[http_service]\n  internal_port = 8080\n"),
            ("weave.json", "{}\n"),
            (
                "threading.fly.json",
                r#"{ "weave": "weave.json", "token": { "env": "STOL_TOKEN" },
                     "adapters": [{ "url": { "env": "CLICKHOUSE_URL" },
                                    "headers": { "X-Key": { "env": "CLICKHOUSE_KEY" }, "X-User": "u" }, "hears": ["trace"] },
                                  { "url": "https://events.example.com/stol", "hears": ["trace"] }],
                     "variables": ["CLICKHOUSE_LOOM_URL"] }"#,
            ),
        ],
    )?;
    let dir = dir.to_string_lossy();
    let mut env = fly_env("");
    env.retain(|(name, _)| *name != "FAKE_FLY_SECRETS");
    env.push(("FAKE_FLY_SECRETS", r#"[{"name":"CLICKHOUSE_URL"}]"#));
    let ran = place.deploy(&[&dir], &env)?;
    assert_eq!(ran.code(), Some(1));
    assert!(
        ran.stderr().contains(
            "not secrets of the app an-app: CLICKHOUSE_KEY CLICKHOUSE_LOOM_URL STOL_TOKEN."
        ),
        "{}",
        ran.stderr()
    );
    assert_eq!(
        ran.of("fly").len(),
        1,
        "only the secrets were asked: {:?}",
        ran.calls
    );
    assert!(ran.of("curl").is_empty());
    Ok(())
}

/// Decision 0031: a `fly.toml` that names an app is refused before
/// anything runs; the app is `FLY_APP`'s.
#[test]
fn deploy_fly_refuses_a_fly_toml_that_names_an_app() -> TestResult {
    let place = Place::new("deploy-app-named")?;
    let dir = place.dir(
        "weave",
        &[
            ("fly.toml", "app = \"someones-app\"\n"),
            ("weave.json", "{}\n"),
            ("threading.fly.json", r#"{ "weave": "weave.json" }"#),
        ],
    )?;
    let ran = place.deploy(&[&dir.to_string_lossy()], &fly_env(""))?;
    assert_eq!(ran.code(), Some(1));
    assert!(ran.stderr().contains("names an app"), "{}", ran.stderr());
    assert!(ran.calls.is_empty());
    Ok(())
}

/// Plan item 23.25. Without `fly` on the machine a Fly.io deploy stops
/// before anything runs and says `scripts/setup` installs it; a dry run
/// says the same as a note and goes on.
#[test]
fn deploy_fly_without_fly_says_scripts_setup_installs_it() -> TestResult {
    let place = Place::new("deploy-no-fly")?;
    std::fs::remove_file(place.0.join("bin/fly"))?;
    let ran = place.deploy(&[ISSUES, "fly"], &fly_env(""))?;
    assert_eq!(ran.code(), Some(1), "{}", ran.stderr());
    assert!(
        ran.stderr()
            .contains("fly is not on this machine. scripts/setup installs it."),
        "{}",
        ran.stderr()
    );
    assert!(ran.calls.is_empty(), "{:?}", ran.calls);
    let dry = place.deploy(&["--dry-run", ISSUES, "fly"], &fly_env(""))?;
    assert_eq!(dry.code(), Some(0), "{}", dry.stderr());
    assert!(
        dry.stderr().contains(
            "deploy: note: fly is not on this machine, and a real run stops here. scripts/setup installs it."
        ),
        "{}",
        dry.stderr()
    );
    Ok(())
}

/// Plan item 23.18. `--dry-run` checks as a real run does, prints each
/// command it would run, and runs none.
#[test]
fn deploy_dry_run_prints_what_it_would_run_and_runs_nothing() -> TestResult {
    let place = Place::new("deploy-dry")?;
    let want = sha256_of(&repo().join(ISSUES).join("issues.stol.json"))?;
    let ran = place.deploy(&["--dry-run", ISSUES, "fly"], &fly_env(""))?;
    assert_eq!(ran.code(), Some(0), "{}", ran.stderr());
    assert_eq!(
        ran.stdout(),
        format!(
            "would run: fly secrets list --app an-app --json\n\
             would check: each of STOL_TOKEN is a secret of the app\n\
             would run: fly deploy --config examples/issues/fly.toml --app an-app --image registry.example/an-app:abc --ha=false\n\
             would ask: https://an-app.fly.dev/health until its weave.sha256 is {want}, for up to 0 seconds\n"
        )
    );
    assert!(ran.calls.is_empty(), "{:?}", ran.calls);
    Ok(())
}

/// Decision 0029, point 3: the place is told by the file the directory
/// holds; one that holds both is refused without a second argument, and
/// one that holds neither is refused.
#[test]
fn deploy_is_told_the_place_by_the_directory_or_refuses_to_guess() -> TestResult {
    let place = Place::stand_ins("deploy-which")?;
    let both = place.dir("both", &[("fly.toml", ""), ("wrangler.jsonc", "{}")])?;
    let both = place.deploy(&[&both.to_string_lossy()], &fly_env(""))?;
    assert_eq!(both.code(), Some(1));
    assert!(
        both.stderr()
            .contains("holds fly.toml and wrangler.jsonc: say which")
    );
    let empty = place.dir("empty", &[])?;
    let neither = place.deploy(&[&empty.to_string_lossy()], &fly_env(""))?;
    assert_eq!(neither.code(), Some(1));
    assert!(neither.stderr().contains("holds neither fly.toml"));
    for arguments in [
        &[][..],
        &[ISSUES, "heroku"],
        &["--force", ISSUES],
        &[ISSUES, "fly", "x"],
    ] {
        let ran = place.deploy(arguments, &[])?;
        assert_eq!(ran.code(), Some(2), "{arguments:?}");
        assert!(
            ran.stderr()
                .contains("usage: scripts/deploy [--dry-run] <directory> [fly|cloudflare]")
        );
    }
    assert!(both.calls.is_empty() && neither.calls.is_empty());
    Ok(())
}

/// Plan item 23.18; decision 0029, point 3. For Cloudflare, on an amd64
/// machine, the script asks the Worker's secrets for `STOL_TOKEN`, deploys
/// with the weave's bytes as `WEAVE` and `STOL_ENDPOINT` as `ENDPOINT`, and
/// asks `$STOL_ENDPOINT/health`.
#[test]
fn deploy_cloudflare_hands_the_weave_and_endpoint_and_asks_health() -> TestResult {
    let place = Place::new("deploy-cloudflare")?;
    let worker = place.worker(REQUESTS_ONLY)?;
    // The script names the file as it is handed the directory, with `/`.
    let config = format!("{}/wrangler.jsonc", worker.display());
    let weave = worker.join("w.stol.json");
    let want = sha256_of(&weave)?;
    let served = health(&want);
    let ran = place.deploy(
        &[&worker.to_string_lossy(), "cloudflare"],
        &cloudflare_env(&served),
    )?;
    assert_eq!(ran.code(), Some(0), "{}", ran.stderr());
    let text = std::fs::read_to_string(&weave)?;
    assert_eq!(
        ran.of("wrangler"),
        vec![
            vec![
                "secret".to_string(),
                "list".into(),
                "--config".into(),
                config.clone(),
                "--format".into(),
                "json".into(),
            ],
            vec![
                "deploy".to_string(),
                "--config".into(),
                config.clone(),
                "--var".into(),
                format!("WEAVE:{text}"),
                "--var".into(),
                "ENDPOINT:https://stol-issues.example.test".into(),
            ],
        ]
    );
    let curl = ran.of("curl");
    assert_eq!(
        curl.first()
            .and_then(|call| call.last())
            .map(String::as_str),
        Some("https://stol-issues.example.test/health")
    );
    ran.no_token_in_arguments();
    Ok(())
}

/// Plan item 23.18; decision 0029, point 3. The SHA-256 the script asks
/// health for is the weave's, whatever its path holds: GNU `sha256sum`,
/// handed a name that holds a `\`, as every path on Windows does, writes a
/// `\` before the hash. The directory here is named with one: a folder of
/// that name on Unix, two folders on Windows.
#[test]
fn deploy_asks_for_the_weaves_sha256_when_its_path_holds_a_backslash() -> TestResult {
    let place = Place::new("deploy-backslash")?;
    let worker = place.worker_in(r"back\slash", REQUESTS_ONLY)?;
    let want = sha256_of(&worker.join("w.stol.json"))?;
    let ran = place.deploy(
        &[&worker.to_string_lossy(), "cloudflare"],
        &cloudflare_env(&health(&want)),
    )?;
    assert_eq!(ran.code(), Some(0), "{}", ran.stderr());
    assert!(
        ran.stdout().contains(&format!("serves the weave {want}")),
        "{}",
        ran.stdout()
    );
    Ok(())
}

/// Decision 0025, point 9: a Worker with no `STOL_TOKEN` secret is open to
/// anyone, so it is not deployed.
#[test]
fn deploy_cloudflare_stops_without_the_token_secret() -> TestResult {
    let place = Place::new("deploy-no-token")?;
    let worker = place.worker(REQUESTS_ONLY)?;
    let mut env = cloudflare_env("");
    env.retain(|(name, _)| *name != "FAKE_WRANGLER_SECRETS");
    let ran = place.deploy(&[&worker.to_string_lossy(), "cloudflare"], &env)?;
    assert_eq!(ran.code(), Some(1));
    assert!(
        ran.stderr()
            .contains("STOL_TOKEN is not a secret of the Worker"),
        "{}",
        ran.stderr()
    );
    assert_eq!(ran.of("wrangler").len(), 1, "only the secrets were asked");
    Ok(())
}

/// **`STOL-worker-requests`** (decision 0045). A Worker runs no command,
/// so a weave with a state that runs a command is refused for Cloudflare
/// before anything is run, in a dry run too, with every such state named,
/// in the words the Worker itself refuses it in (`commands_refused`).
#[test]
fn stol_worker_requests_deploy_refuses_a_weave_with_commands_for_cloudflare() -> TestResult {
    let place = Place::new("deploy-commands")?;
    let text = r#"{
      "weavecode": 0.1,
      "start": "checking",
      "state": {
        "checking": { "run": "check", "move": [{ "completed": "fetching" }, { "failed": "done" }] },
        "fetching": { "take": ["./fetch", "--all"], "move": [{ "completed": "asking" }, { "failed": "done" }] },
        "asking": { "query": "ask", "move": [{ "completed": "done" }, { "failed": "done" }] },
        "done": {}
      }
    }"#;
    let worker = place.worker(text)?;
    let parts = Weave::from_json(text)?
        .parts::<serde_json::Value, ()>("w")
        .map_err(|errors| format!("{errors:?}"))?;
    let why = commands_refused(&parts.commands).ok_or("the weave has commands")?;
    assert!(
        why.contains(r#"asking: query "ask", checking: run "check", fetching: take "./fetch""#),
        "{why}"
    );
    for dry in [true, false] {
        let mut arguments = vec![worker.to_str().ok_or("a path")?, "cloudflare"];
        if dry {
            arguments.insert(0, "--dry-run");
        }
        let ran = place.deploy(&arguments, &cloudflare_env(""))?;
        assert_eq!(ran.code(), Some(1));
        assert_eq!(
            ran.stderr(),
            format!("deploy: {why}. Nothing was deployed\n")
        );
        assert!(ran.calls.is_empty(), "{:?}", ran.calls);
        assert!(ran.stdout().is_empty(), "{}", ran.stdout());
    }
    Ok(())
}

impl Place {
    /// Make the place's `jq` one that ends each line it writes with a
    /// carriage return, as a jq built for Windows does: the machine's own,
    /// each line of its answer written again by `sh`'s own `printf`, ended
    /// `\r\n`, and its exit status kept.
    fn jq_ending_lines_as_on_windows(&self) -> Result<(), Box<dyn Error>> {
        let jq = found("jq").ok_or("jq is not on this machine's PATH")?;
        program::program(
            self.0.join("bin/jq"),
            &format!(
                r#"said=$({jq} "$@") || exit
[ -z "$said" ] || printf '%s\n' "$said" | while IFS= read -r line; do printf '%s\r\n' "$line"; done"#,
                jq = program::word(jq)
            ),
        )?;
        Ok(())
    }
}

/// `env` with the variable `held` set to `secrets` in place of its own.
fn with_secrets<'a>(
    mut env: Vec<(&'a str, &'a str)>,
    held: &'a str,
    secrets: &'a str,
) -> Vec<(&'a str, &'a str)> {
    env.retain(|(name, _)| *name != held);
    env.push((held, secrets));
    env
}

/// Plan item 23.18; decision 0029, point 3. A `jq` that ends each line it
/// writes with a carriage return, as a jq built for Windows does, is read
/// as any other: the weave a threading names, the variables it reads, the
/// secrets a place holds and the SHA-256 its health serves are each found,
/// and the deploys to Fly.io and to Cloudflare end 0. The threading reads
/// two variables and each place holds two secrets, so no name is only an
/// answer's last line, whose line ending Git's `sh` drops on Windows.
#[test]
fn deploy_reads_a_jq_that_ends_its_lines_as_on_windows() -> TestResult {
    let place = Place::new("deploy-jq-windows")?;
    place.jq_ending_lines_as_on_windows()?;
    let app = place.dir(
        "app",
        &[
            ("fly.toml", "[http_service]
  internal_port = 8080
"),
            ("w.stol.json", REQUESTS_ONLY),
            (
                "threading.fly.json",
                r#"{ "weave": "w.stol.json", "token": { "env": "STOL_TOKEN" }, "variables": ["ANOTHER"] }"#,
            ),
        ],
    )?;
    let want = sha256_of(&app.join("w.stol.json"))?;
    let served = health(&want);
    let fly = place.deploy(
        &[&app.to_string_lossy(), "fly"],
        &with_secrets(
            fly_env(&served),
            "FAKE_FLY_SECRETS",
            r#"[{"Name":"STOL_TOKEN","Digest":"d"},{"Name":"ANOTHER","Digest":"e"}]"#,
        ),
    )?;
    assert_eq!(fly.code(), Some(0), "{}", fly.stderr());
    assert!(fly.stdout().contains(&format!("serves the weave {want}")));
    assert_eq!(fly.of("fly").len(), 2, "{:?}", fly.calls);

    let worker = place.worker(REQUESTS_ONLY)?;
    let want = sha256_of(&worker.join("w.stol.json"))?;
    let served = health(&want);
    let cloudflare = place.deploy(
        &[&worker.to_string_lossy(), "cloudflare"],
        &with_secrets(
            cloudflare_env(&served),
            "FAKE_WRANGLER_SECRETS",
            r#"[{"name":"STOL_TOKEN","type":"secret_text"},{"name":"ANOTHER","type":"secret_text"}]"#,
        ),
    )?;
    assert_eq!(cloudflare.code(), Some(0), "{}", cloudflare.stderr());
    assert!(
        cloudflare
            .stdout()
            .contains(&format!("serves the weave {want}"))
    );
    Ok(())
}
