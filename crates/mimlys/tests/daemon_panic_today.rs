//! What a panic does today, on Linux, shown by running it (handoff 020b, part 1; RFC 020,
//! decision 2). **These tests hold today's behaviour, not the rule's:** the rule is written in
//! 020b-2, which turns them into its tests. Each one starts a program of this build, makes a
//! chosen place panic through the debug seam `MIMLYS_DEBUG_PANIC_AT`
//! (`mimlys_core::debug_seam`; a release build ignores the variable), and holds what the client
//! sees, what the daemon does next, what the log says, and what the next start finds.
//!
//! The places: (a) a daemon request's handler holding no lock; (b) the same holding the store's
//! `std` lock (`Store::conn`, which every write of every request takes); (c) the embedded
//! runtime's task loop during a step; (d) a long-lived task of the daemon (the idle watch).
//!
//! The file's name starts with `daemon_`: it starts its own daemon, and the served run of the
//! suite (`MIMLYS_TEST_SERVED`) leaves it alone, as it does the other suites of that name. (The
//! first CI run showed why: served, the embedded test ran through a daemon of the harness's, and
//! hung.)
//!
//! Unix and debug builds only: the seam is compiled into debug builds only, and the daemon's
//! socket and the signals are Unix's (on Windows the file is empty, and no skip is recorded).
#![cfg(all(unix, debug_assertions))]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

mod common;
use common::{Bounded, run_bounded_for};

const BOUND: Duration = Duration::from_secs(60);

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let script = data.path().join("script.json");
        // Enough decisions for every task the tests run: each one completes at once.
        std::fs::write(
            &script,
            r#"[{"decision":"complete","summary":"done"},{"decision":"complete","summary":"done"},{"decision":"complete","summary":"done"}]"#,
        )
        .unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
                data.path().join("data").to_string_lossy(),
                script.to_string_lossy(),
            ),
        )
        .unwrap();
        std::fs::create_dir_all(data.path().join("scope")).unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            .stdin(std::process::Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str]) -> Bounded {
        run_bounded_for(&mut self.command(args), self.data.path(), BOUND)
    }

    /// Runs with the seam naming `place` (and the daemon's idle time, when given, in ms).
    fn run_with(&self, args: &[&str], place: &str, idle_ms: Option<u64>) -> Bounded {
        let mut cmd = self.command(args);
        cmd.env("MIMLYS_DEBUG_PANIC_AT", place);
        if let Some(ms) = idle_ms {
            cmd.env("MIMLYS_DAEMON_IDLE_MS", ms.to_string());
        }
        run_bounded_for(&mut cmd, self.data.path(), BOUND)
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = self.run(&all);
        let value = serde_json::from_str(out.stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr));
        (out.code(), value)
    }

    fn scope(&self) -> String {
        self.data
            .path()
            .join("scope")
            .to_string_lossy()
            .into_owned()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.data.path().join("data/logs/daemon.log")).unwrap_or_default()
    }

    /// The sockets the daemon left in the registry's directory.
    fn sockets(&self) -> Vec<PathBuf> {
        sockets_in(&self.registry.path())
    }
}

fn sockets_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "sock"))
                .collect()
        })
        .unwrap_or_default()
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = self.run(&["daemon", "stop"]);
    }
}

/// (a) A request that panics holding no lock (`Request::Status`, before it reads anything): the
/// client's command does not hang and does not fail: `daemon status` reports a daemon that "does not
/// answer: it is starting or ending" (exit 0, `answers: false`), because its connection was
/// closed. The daemon goes on: the next status answers, from the same process, and another
/// client's `run` completes. The log says it once, at ERROR. Stopping the daemon removes its socket.
#[test]
fn a_request_that_panics_holding_no_lock_closes_its_connection_and_the_daemon_serves_the_next_client()
 {
    let env = Env::new();
    let started = env.run_with(&["daemon", "start"], "daemon_request", Some(300_000));
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);

    let (code, first) = env.json(&["daemon", "status"]);
    assert_eq!(code, 0, "{first}");
    assert_eq!(first["daemon"]["running"], true, "{first}");
    assert_eq!(first["daemon"]["answers"], false, "{first}");
    assert_eq!(first["daemon"]["state"], "starting_or_ending", "{first}");
    let pid = first["daemon"]["pid"].clone();

    let (code, second) = env.json(&["daemon", "status"]);
    assert_eq!(code, 0, "{second}");
    assert_eq!(second["daemon"]["pid"], pid, "the same daemon: {second}");
    assert_ne!(second["daemon"]["answers"], false, "{second}");

    let (code, run) = env.json(&["run", "after the panic", "--scope", &env.scope()]);
    assert_eq!(code, 0, "{run}");
    assert_eq!(run["task"]["state"], "completed", "{run}");

    let log = env.log();
    assert_eq!(
        log.matches("a request panicked; its connection was closed")
            .count(),
        1,
        "{log}"
    );
    assert!(log.contains("\"level\":\"ERROR\""), "{log}");

    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    assert!(env.sockets().is_empty(), "{:?}", env.sockets());
}

/// (b) A request that panics holding the store's `std` lock (`Store::conn`, taken by every write
/// of every request): the request's client gets `internal`, "storage failure: connection_poisoned"
/// (exit 1), and **every later write fails the same way, from any client, until the daemon ends**:
/// the lock is poisoned and the store answers an error for it each time (it does not panic again).
/// Reads (`task list`, which has a connection of its own) and `daemon status` go on. The daemon is
/// not ended by it. The next start finds a working store, with no task left by the failed request.
#[test]
fn a_panic_holding_the_stores_lock_fails_every_later_write_until_the_daemon_ends() {
    let env = Env::new();
    let started = env.run_with(&["daemon", "start"], "store_lock", Some(300_000));
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);

    for goal in ["the request that panics", "another client's"] {
        let (code, value) = env.json(&["run", goal, "--scope", &env.scope()]);
        assert_eq!(code, 1, "{value}");
        assert_eq!(value["error"]["kind"], "internal", "{value}");
        assert_eq!(
            value["error"]["message"], "storage failure: connection_poisoned",
            "{value}"
        );
    }
    let (code, list) = env.json(&["task", "list"]);
    assert_eq!(code, 0, "{list}");
    assert_eq!(list, serde_json::json!([]), "no task was left");
    let (code, status) = env.json(&["daemon", "status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["daemon"]["running"], true, "{status}");
    assert!(
        env.log()
            .contains("a request panicked; its connection was closed"),
        "{}",
        env.log()
    );

    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    assert!(env.sockets().is_empty(), "{:?}", env.sockets());
    let restarted = env.run(&["daemon", "start"]);
    assert_eq!(
        restarted.code(),
        0,
        "{}\n{}",
        restarted.stdout,
        restarted.stderr
    );
    let (code, run) = env.json(&["run", "after the restart", "--scope", &env.scope()]);
    assert_eq!(code, 0, "{run}");
    assert_eq!(run["task"]["state"], "completed", "{run}");
}

/// (c) A panic in the embedded runtime's task loop during a step (a command with no daemon): the
/// process **ends with exit 101**, after a line of JSON on standard error that says `a panic ended
/// its thread and was not contained`, with the place and the thread (`tokio-rt-worker`). The task
/// is left `running` in the store; the next command that starts a runtime recovers it: the task
/// is `halted`, its reason `recovered`.
#[test]
fn a_panic_in_the_embedded_step_ends_the_process_and_the_next_start_halts_the_task() {
    let env = Env::new();
    let out = env.run_with(
        &["run", "the step that panics", "--scope", &env.scope()],
        "runtime_step",
        None,
    );
    assert_eq!(out.code(), 101, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stderr
            .contains("a panic ended its thread and was not contained")
            && out.stderr.contains("a panic at runtime_step")
            && out.stderr.contains("tokio-rt-worker"),
        "{}",
        out.stderr
    );

    let (code, list) = env.json(&["task", "list"]);
    assert_eq!(code, 0, "{list}");
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list[0]["state"], "running", "{list}");
    let id = list[0]["task_id"].as_str().unwrap().to_owned();

    // The next start that runs a runtime recovers the task.
    let (code, next) = env.json(&["run", "the next", "--scope", &env.scope()]);
    assert_eq!(code, 1, "{next}");
    assert_eq!(next["error"]["kind"], "conflict", "{next}");
    assert_eq!(next["error"]["detail"]["with"], id.as_str(), "{next}");
    let (code, shown) = env.json(&["task", "show", &id]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown["task"]["state"], "halted", "{shown}");
    assert_eq!(shown["task"]["halt_reason"], "recovered", "{shown}");
}

/// (d) A long-lived task of the daemon, the idle watch: a panic in it ends that task alone,
/// silently (nothing is logged, the daemon is not ended), and **the daemon no longer ends by
/// idleness**: with an idle time of 300 ms, the control daemon is gone once its idle time has
/// passed, and the daemon whose idle watch panicked is still there, answering, long after.
#[test]
fn a_panic_in_the_idle_watch_leaves_a_daemon_that_never_ends_by_idleness() {
    // The control: no seam. A daemon with an idle time of 300 ms and no client ends by itself.
    let control = Env::new();
    let started = control.run_with(&["daemon", "start"], "none", Some(300));
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    // Its end is read from the registry's directory (the socket is removed), not by asking it: a
    // client of the daemon is activity, and keeps it from idleness.
    let mut ended = false;
    for _ in 0..200 {
        if control.sockets().is_empty() {
            ended = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(ended, "the control daemon did not end by idleness");

    let env = Env::new();
    let started = env.run_with(&["daemon", "start"], "daemon_idle_watch", Some(300));
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    // Far longer than the idle time, and than the control needed.
    std::thread::sleep(Duration::from_secs(5));
    assert!(
        !env.sockets().is_empty(),
        "the daemon's socket is still there"
    );
    let (code, status) = env.json(&["daemon", "status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["daemon"]["running"], true, "{status}");
    assert!(
        !env.log().contains("panicked"),
        "nothing is logged for it: {}",
        env.log()
    );
}
