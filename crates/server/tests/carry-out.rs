//! A command the host runs: within its limit, and what the host says of
//! it. That everything it starts ends with it is in `tests/system.rs`,
//! with the rest of what differs by system (decision 0054).

use std::time::Duration;

use stol_core::Exited;
use stol_server::command::{DEFAULT_LIMIT, Leaf, Leaves, Ran, parse, run_line};

/// Run `command` with `sh -c`, with nothing on its stdin, for no longer
/// than `limit`.
async fn ran(command: &str, limit: Duration) -> Ran {
    run_line(command, limit, Vec::new()).await
}

/// **`STOL-host`.** `--run` reads `<name>=<command>`: the first `=`
/// divides them, so a command line may have its own, and neither side
/// may be empty.
#[test]
fn stol_host_run_flag_reads_a_name_and_its_command() {
    assert_eq!(
        parse("work=A=1 scripts/work --fast"),
        Ok(("work".to_string(), "A=1 scripts/work --fast".to_string()))
    );
    for wrong in ["work", "=cat", "work=", "work=  ", ""] {
        assert!(parse(wrong).is_err(), "{wrong:?}");
    }
}

/// **`STOL-command`.** The first leaf given for a name is the one used,
/// and a name no leaf was given for has none. A leaf that writes no limit
/// has [`DEFAULT_LIMIT`].
#[test]
fn stol_command_leaves_are_found_by_name() {
    let quick = Leaf::command("true").limited(Duration::from_secs(5));
    let leaves = Leaves::none()
        .with("ask", "cat")
        .with("ask", "false")
        .bound("tell", quick.clone());

    assert_eq!(leaves.of("ask"), Some(&Leaf::command("cat")));
    assert_eq!(leaves.of("ask").map(|leaf| leaf.limit), Some(DEFAULT_LIMIT));
    assert_eq!(leaves.of("tell"), Some(&quick));
    assert_eq!(leaves.of("shout"), None);
    assert_eq!(leaves.names().collect::<Vec<_>>(), ["ask", "tell"]);
    assert_eq!(Leaves::default(), Leaves::none());
    assert_eq!(
        Leaves::from_iter([("tell".to_string(), quick.clone())]).of("tell"),
        Some(&quick)
    );
}

/// **`STOL-exit`.** A command still running when its limit passes is
/// killed, and has failed: what the host says of it is that it ran out of
/// time, and what its limit was, and it says so in `timed_out` (finding
/// 75). The host waited the limit, not the half minute the command would
/// have slept.
#[tokio::test]
async fn stol_exit_command_past_its_limit_is_killed_and_has_failed() {
    let started = std::time::Instant::now();

    let killed = ran("sleep 30", Duration::from_millis(200)).await;

    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(killed.exited(), Exited::Failed);
    assert!(killed.timed_out);
    let reason = killed.said();
    assert!(reason.contains("ran out of time"), "{reason}");
    assert!(reason.contains("200ms"), "{reason}");
}

/// **`STOL-host`.** Of a long stderr, only the end is what the host says
/// of a command.
#[tokio::test]
async fn stol_host_says_only_the_end_of_a_long_stderr() {
    use stol_host::serve::STDERR_TAIL;

    let long = "x".repeat(STDERR_TAIL * 2);
    let command = format!("echo {long} >&2; echo the reason >&2; exit 1");

    let failed = ran(&command, DEFAULT_LIMIT).await;

    assert_eq!(failed.exited(), Exited::Failed);
    assert!(!failed.timed_out);
    let reason = failed.said();
    assert!(reason.ends_with("the reason"), "{reason}");
    assert!(reason.len() <= STDERR_TAIL, "{}", reason.len());
}
