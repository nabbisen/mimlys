//! What a panic does, by the panic rule (RFC 020, Amendment 1; external design §20.1; handoff
//! 020b-2), shown by running it. Each test starts a program of this build, makes a chosen place
//! panic through the debug seam `MIMLYS_DEBUG_PANIC_AT` (`mimlys_core::debug_seam`; a release
//! build ignores the variable), and holds what the client sees, what the daemon does next, what
//! its log says, and what the next start finds.
//!
//! The rule in short: a panic inside a containment (a daemon request, one execution of a worker)
//! ends that and nothing else; a lock whose data cannot be half-changed is recovered; a lock whose
//! data moves in several steps ends the process at its next use; a panic anywhere else ends the
//! process at once, with its line and a second line that says what to do, and exit code 101; a
//! daemon removes its socket first.
//!
//! The places: (a) a request holding no lock; (b) a write's transaction; (b2) a lock of the
//! ending class; (b3) a transaction left open on the store's connection; (c) the embedded
//! runtime's task loop during a step; (d) a long-lived task of the daemon (the idle watch); (e) a
//! task's own transaction in the daemon while a client follows the task.
//!
//! The file's name starts with `daemon_`: it starts its own daemon, and the served run of the
//! suite (`MIMLYS_TEST_SERVED`) leaves it alone, as it does the other suites of that name.
//!
//! Debug builds only (the seam is compiled into debug builds only). On every platform: nothing
//! here needs a terminal or a signal. The socket file is a Unix thing: where the daemon is a named
//! pipe (Windows) the pipe goes with the process, and "gone" is read from `daemon status`, which
//! the Unix runs read too.
#![cfg(debug_assertions)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

mod common;
use common::{Bounded, run_bounded_for};

/// The bound of every run: a run that is not over by then is a hang, and fails.
const BOUND: Duration = Duration::from_secs(60);

/// The line that a lock of the ending class gives (`mimlys_core::guard`).
const ENDING_LOCK: &str = "a lock was left by a panic and mimlys will not use what it guards";
/// The line that a panic outside every containment gives (`mimlys_exec::panic_hook`).
const NOT_CONTAINED: &str = "a panic of mimlys was not contained";
/// The second line, after either.
const SECOND_LINE: &str = "mimlys ended after a defect of its own";
/// What the second line of a daemon says to do.
const DAEMON: &[&str] = &["mimlys daemon start", "mimlys task list"];
/// What a daemon says of a request whose panic was contained.
const REQUEST_PANICKED: &str = "a request panicked; its connection was closed";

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

    /// Starts a daemon that has the seam at `place` (and lives for long, unless `idle_ms`).
    fn start_daemon(&self, place: &str, idle_ms: Option<u64>) {
        let started = self.run_with(
            &["daemon", "start"],
            place,
            Some(idle_ms.unwrap_or(300_000)),
        );
        assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    }

    /// Starts a daemon that has the seam at `place` and **holds the answer** of a request that
    /// changes state (`MIMLYS_DAEMON_HOLD_THE_ANSWER=<dir>`): once it has applied the request it
    /// writes `<dir>/<the request's name>` and waits for `<dir>/go-<name>`, which this test never
    /// makes. What the daemon does meanwhile happens **with no answer written**, whichever
    /// thread is faster.
    fn start_daemon_holding_the_answer(&self, place: &str, dir: &Path) {
        let mut cmd = self.command(&["daemon", "start"]);
        cmd.env("MIMLYS_DEBUG_PANIC_AT", place)
            .env("MIMLYS_DAEMON_IDLE_MS", "300000")
            .env("MIMLYS_DAEMON_HOLD_THE_ANSWER", dir);
        let started = run_bounded_for(&mut cmd, self.data.path(), BOUND);
        assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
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

    /// The sockets the daemon left in the registry's directory (a Unix thing).
    fn sockets(&self) -> Vec<PathBuf> {
        sockets_in(&self.registry.path())
    }

    /// The pid `daemon status` names, `None` when no daemon runs.
    fn daemon_pid(&self) -> Option<u64> {
        let (code, status) = self.json(&["daemon", "status"]);
        assert_eq!(code, 0, "{status}");
        if status["daemon"]["running"] == false {
            return None;
        }
        Some(status["daemon"]["pid"].as_u64().unwrap_or_else(|| {
            panic!("a daemon that runs names its pid: {status}");
        }))
    }

    /// Whether no daemon runs, as `daemon status` says it **while a daemon may be ending**: a
    /// look that meets the daemon as it closes fails `unavailable`, `component: "daemon"` (on
    /// Windows a pipe has no file whose removal says that its daemon ended, so the look cannot
    /// tell the closing from a refusal; `status` looks once, external design §19.5). That is "not
    /// ended yet", and the wait looks again within its bound. Any other failure fails the test.
    fn no_daemon_runs_yet_maybe_ending(&self) -> bool {
        let (code, status) = self.json(&["daemon", "status"]);
        if code != 0 {
            let error = &status["error"];
            assert!(
                error["kind"] == "unavailable" && error["detail"]["component"] == "daemon",
                "a look that fails while a daemon ends is `unavailable` of the daemon: {status}"
            );
            return false;
        }
        status["daemon"]["running"] == false
    }

    /// Waits, within a bound, until no daemon runs (and, where there is a socket file, none is
    /// left): a daemon that ended after a defect. A look that meets it as it closes is looked at
    /// again ([`Env::no_daemon_runs_yet_maybe_ending`]).
    fn wait_until_no_daemon(&self) {
        wait_for("the daemon to end", || {
            self.no_daemon_runs_yet_maybe_ending() && self.sockets().is_empty()
        });
    }

    /// The task ids the store lists.
    fn task_ids(&self) -> Vec<String> {
        let (code, list) = self.json(&["task", "list"]);
        assert_eq!(code, 0, "{list}");
        list.as_array()
            .unwrap()
            .iter()
            .map(|t| t["task_id"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The store's file, opened on its own: for what the daemon cannot say.
    fn database(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.data.path().join("data/mimlys.db")).unwrap()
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

/// Waits for `done`, for as long as the bound of a run, and fails with `what` if it does not come.
fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < BOUND, "waited for {what}, in vain");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The test's own end: stops a daemon that is left. **It never panics:** a destructor that panics
/// while the test is unwinding aborts the whole test process ("panic in a destructor during
/// cleanup"), which hid the failure it came from (handoff 020b-2, item 3f). A stop that does not
/// end within the bound is killed and left.
impl Drop for Env {
    fn drop(&mut self) {
        let mut cmd = self.command(&["daemon", "stop"]);
        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let Ok(mut child) = cmd.spawn() else { return };
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(30) {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// The error a client of a daemon that is gone gets: `unavailable`, `component: "daemon"` (external
/// design §19.5, §20.1), and the exit code 1 of an error.
fn assert_daemon_unavailable(code: i32, value: &Value) {
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["error"]["kind"], "unavailable", "{value}");
    assert_eq!(value["error"]["detail"]["component"], "daemon", "{value}");
}

/// The two lines of a process that ended after a defect, in a log: `first` (a line that holds
/// every word of `first_words`), and **directly after it** the second line, which says what to do
/// (it holds every word of `to_do`).
fn assert_two_lines(text: &str, first_words: &[&str], to_do: &[&str]) {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| first_words.iter().all(|w| l.contains(w)))
        .unwrap_or_else(|| panic!("no line holds {first_words:?}:\n{text}"));
    let second = lines
        .get(at + 1)
        .unwrap_or_else(|| panic!("no second line after the first:\n{text}"));
    assert!(second.contains(SECOND_LINE), "{second}\n{text}");
    let second: Value = serde_json::from_str(second).unwrap_or_else(|e| {
        panic!("the second line does not parse ({e}): {second:?}\nthe log, whole:\n{text}")
    });
    assert!(
        second["fields"]["what_to_do"]
            .as_str()
            .is_some_and(|w| to_do.iter().all(|word| w.contains(word))),
        "{second}"
    );
}

/// (a) A request that panics holding no lock (a `create_task` of the control API, before anything
/// of it is done): its connection is closed, and its client gets **an error, never a hang**. The
/// client sends the request again after a connection that broke, under the same id, so that the
/// request panics twice (`daemon_request:create_task#1-2`) before its command ends with
/// `unavailable`, `component: "daemon"`, `answer_lost`, exit 1. The daemon goes on, **with the
/// same pid**, and another client's `run` completes. The log says each panic once, at ERROR.
#[test]
fn a_request_that_panics_holding_no_lock_gives_its_client_an_error_and_the_daemon_goes_on() {
    let env = Env::new();
    env.start_daemon("daemon_request:create_task#1-2", None);
    let pid = env.daemon_pid().expect("the daemon runs");

    let (code, first) = env.json(&["run", "the request that panics", "--scope", &env.scope()]);
    assert_daemon_unavailable(code, &first);
    assert_eq!(first["error"]["detail"]["reason"], "answer_lost", "{first}");
    assert_eq!(env.daemon_pid(), Some(pid), "the same daemon");

    let (code, second) = env.json(&["run", "another client's", "--scope", &env.scope()]);
    assert_eq!(code, 0, "{second}");
    assert_eq!(second["task"]["state"], "completed", "{second}");
    assert_eq!(env.daemon_pid(), Some(pid), "the same daemon");

    let log = env.log();
    assert_eq!(log.matches(REQUEST_PANICKED).count(), 2, "{log}");
    assert!(log.contains("\"level\":\"ERROR\""), "{log}");
    // Nothing of the panic's request was written, and nothing of the rule ended the daemon.
    assert!(!log.contains(SECOND_LINE), "{log}");
    assert_eq!(env.task_ids().len(), 1, "only the second client's task");

    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    assert!(env.sockets().is_empty(), "{:?}", env.sockets());
}

/// (b) A request that panics **inside a write's transaction** (the seam is in the body of the
/// task's creation, after its first statement wrote): the transaction is rolled back as the panic
/// unwinds, and the store's connection, whose lock the panic poisoned, is recovered. The daemon
/// goes on (same pid); **what the statement wrote is not in the store**; the store's own
/// `integrity_check` says `ok`; another client's `run` completes (it writes through the same
/// connection).
#[test]
fn a_panic_inside_a_write_leaves_nothing_of_it_and_the_next_write_goes_through() {
    let env = Env::new();
    env.start_daemon("store_write#1-2", None);
    let pid = env.daemon_pid().expect("the daemon runs");

    let (code, first) = env.json(&["run", "the write that panics", "--scope", &env.scope()]);
    assert_daemon_unavailable(code, &first);
    assert_eq!(env.daemon_pid(), Some(pid), "the same daemon");
    assert_eq!(env.task_ids(), Vec::<String>::new(), "no task was left");

    let (code, second) = env.json(&["run", "another client's", "--scope", &env.scope()]);
    assert_eq!(code, 0, "{second}");
    assert_eq!(second["task"]["state"], "completed", "{second}");
    assert_eq!(env.daemon_pid(), Some(pid), "the same daemon");
    assert_eq!(env.log().matches(REQUEST_PANICKED).count(), 2);

    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    let db = env.database();
    let tasks: i64 = db
        .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tasks, 1, "the task of the write that panicked is not there");
    let check: String = db
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(check, "ok");
}

/// (b2) A request that panics **while it holds a lock of the ending class** (the claims of the
/// steps, `Steps::slots`, whose data moves in several steps): the request is contained, as any, and
/// the daemon goes on until **the lock's next use, which ends the process** although a containment
/// is above it: the client's request is sent again after its connection broke, and the daemon
/// ends at the lock. The waiting client gets `unavailable`, `component: "daemon"`; the log has the
/// lock's line (with its place) and the second line, directly after; the socket is gone; **the
/// next `daemon start` starts a daemon that works**.
#[test]
fn a_panic_holding_a_lock_of_the_ending_class_ends_the_daemon_at_its_next_use() {
    let env = Env::new();
    env.start_daemon("slots_held", None);
    let (code, run) = env.json(&["run", "a task", "--scope", &env.scope()]);
    assert_eq!(code, 0, "{run}");
    let id = run["task"]["task_id"].as_str().unwrap().to_owned();

    // A pause is a request that takes the claims: the first one panics holding them.
    let (code, pause) = env.json(&["task", "pause", &id]);
    assert_daemon_unavailable(code, &pause);

    env.wait_until_no_daemon();
    let log = env.log();
    assert_eq!(log.matches(REQUEST_PANICKED).count(), 1, "{log}");
    assert_two_lines(&log, &[ENDING_LOCK, "steps.rs"], DAEMON);

    // The next start works, and the task is as it was.
    env.start_daemon("none", None);
    let (code, shown) = env.json(&["task", "show", &id]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown["task"]["state"], "completed", "{shown}");
    let (code, next) = env.json(&["run", "after the end", "--scope", &env.scope()]);
    assert_eq!(code, 0, "{next}");
    assert_eq!(next["task"]["state"], "completed", "{next}");
}

/// (b3) A request that panics **with a transaction left open** on the store's connection: the
/// connection is not one that can be used as it is, and the process ends at its next use (the
/// recovered store checks `is_autocommit()`), with the two lines in the log, the socket gone,
/// and a client that waited gets `unavailable`, `component: "daemon"`.
#[test]
fn a_panic_that_leaves_a_transaction_open_ends_the_daemon_at_the_next_use_of_the_connection() {
    let env = Env::new();
    env.start_daemon("store_open_transaction#1", None);

    let (code, run) = env.json(&[
        "run",
        "the write that leaves it open",
        "--scope",
        &env.scope(),
    ]);
    assert_daemon_unavailable(code, &run);

    env.wait_until_no_daemon();
    let log = env.log();
    assert_eq!(log.matches(REQUEST_PANICKED).count(), 1, "{log}");
    assert_two_lines(&log, &[ENDING_LOCK, "store.rs"], DAEMON);

    // The next start finds a store that works, with nothing of the write that panicked.
    env.start_daemon("none", None);
    assert_eq!(env.task_ids(), Vec::<String>::new());
    let (code, next) = env.json(&["run", "after the end", "--scope", &env.scope()]);
    assert_eq!(code, 0, "{next}");
    assert_eq!(next["task"]["state"], "completed", "{next}");
}

/// (c) A panic in the embedded runtime's task loop during a step (a command with no daemon): the
/// process **ends at once, with exit 101**, and its standard error has two lines of JSON: the
/// panic's (`a panic of mimlys was not contained`, with the place and the thread,
/// `tokio-rt-worker`) and the second, which says that mimlys ended after a defect and what to do.
/// The task is left `running` in the store; the next command that starts a runtime recovers it:
/// the task is `halted`, its reason `recovered`.
#[test]
fn a_panic_in_the_embedded_step_ends_the_process_with_its_two_lines_and_the_next_start_halts_the_task()
 {
    let env = Env::new();
    let out = env.run_with(
        &["run", "the step that panics", "--scope", &env.scope()],
        "runtime_step",
        None,
    );
    assert_eq!(out.code(), 101, "{}\n{}", out.stdout, out.stderr);
    assert_two_lines(
        &out.stderr,
        &[NOT_CONTAINED, "a panic at runtime_step", "tokio-rt-worker"],
        // Embedded: the next command recovers the tasks, and there is no daemon to start.
        &["next mimlys command", "mimlys task list"],
    );
    assert_eq!(out.stderr.lines().count(), 2, "{}", out.stderr);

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

/// (d) A long-lived task of the daemon, the idle watch: a panic in it is outside every
/// containment, and **the daemon ends at once** (it used to leave a daemon that never ended by
/// idleness): its log has the panic's line and, directly after, the second line, which names
/// `mimlys daemon start`; its socket is removed; the next command says that no daemon runs.
#[test]
fn a_panic_in_the_idle_watch_ends_the_daemon_at_once_with_its_two_lines() {
    let env = Env::new();
    // An idle time of 300 ms: the watch looks soon, and the seam panics at its first look. On a
    // slow runner (macOS x86_64 under Rosetta, 020b-2's first CI) the daemon ends **before**
    // `daemon start` has seen it ready: the command then says so, and names the code, 101, which
    // is also the rule (the daemon's process ended with it). Either is right.
    let started = env.run_with(&["daemon", "start"], "daemon_idle_watch", Some(300));
    if started.code() != 0 {
        assert!(
            started.stderr.contains("its process ended with code 101")
                || started.stdout.contains("its process ended with code 101"),
            "{}\n{}",
            started.stdout,
            started.stderr
        );
    }
    env.wait_until_no_daemon();

    let log = env.log();
    assert_two_lines(
        &log,
        &[NOT_CONTAINED, "a panic at daemon_idle_watch"],
        DAEMON,
    );
    assert!(!log.contains(REQUEST_PANICKED), "{log}");
    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    assert!(
        stopped.stdout.contains("no daemon is running")
            || stopped.stderr.contains("no daemon is running"),
        "{}\n{}",
        stopped.stdout,
        stopped.stderr
    );
    let (code, status) = env.json(&["daemon", "status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["daemon"]["running"], false, "{status}");
}

/// (e) The hang met while probing: a panic **in a running task's own transaction** in the daemon
/// (the store's lock, in the transaction `step_started`, which the driver takes, outside every
/// containment) **after the daemon has written the answer of the request that created the task**,
/// while a client follows the task. The daemon ends at once with its two lines (the connection's
/// lock is not what ends it: the panic is outside a containment); the following client **ends
/// within its bound** with `unavailable`, `component: "daemon"`, naming the task and what to do;
/// the task is still `running` in the store, and **the next start recovers it**: `halted`, its
/// reason `recovered`.
///
/// The test decides by state: the seam `store_lock_after_answer:step_started` makes the driver's
/// first transaction wait until the answer is written, so the client is following whichever
/// thread is faster. (The seam it used first, `store_lock#3`, named the third transaction of the
/// process, which is the driver's first or the request's own by chance; the other order is test
/// (e2).)
#[test]
fn a_panic_in_a_running_tasks_own_transaction_ends_the_follower_and_the_next_start_recovers_it() {
    let env = Env::new();
    env.start_daemon("store_lock_after_answer:step_started", None);

    let started = Instant::now();
    let (code, followed) = env.json(&["run", "the task that panics", "--scope", &env.scope()]);
    assert_daemon_unavailable(code, &followed);
    assert!(
        started.elapsed() < BOUND,
        "the follower ended within its bound"
    );
    let message = followed["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("mimlys task show") && message.contains("mimlys daemon start"),
        "the error names what to do: {message}"
    );

    env.wait_until_no_daemon();
    assert_two_lines(
        &env.log(),
        &[
            NOT_CONTAINED,
            "a panic at store_lock_after_answer:step_started",
        ],
        DAEMON,
    );
    let ids = env.task_ids();
    assert_eq!(ids.len(), 1, "{ids:?}");
    assert!(message.contains(&ids[0]), "{message}");
    let (code, listed) = env.json(&["task", "list"]);
    assert_eq!(code, 0, "{listed}");
    assert_eq!(listed[0]["state"], "running", "nobody runs it: {listed}");

    // The next start (a daemon's, or any command that starts a runtime) recovers it.
    env.start_daemon("none", None);
    let (code, shown) = env.json(&["task", "show", &ids[0]]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown["task"]["state"], "halted", "{shown}");
    assert_eq!(shown["task"]["halt_reason"], "recovered", "{shown}");
}

/// (e2) The other order of (e), as a test of its own: the daemon ends **before the answer of the
/// request that created the task is written**. The answer is held (the request is applied: the
/// task is in the store, and the driver has it), and the driver's first transaction panics. The
/// client, which has no answer and whose connection broke, **ends within its bound** with
/// `unavailable`, `component: "daemon"`, reason `answer_lost`, in the words of a lost answer (it
/// may have taken effect; `mimlys task list` shows whether it did); the task is `running` in the
/// store and **the next start recovers it**.
///
/// **Both orders give this outcome, so the test does not choose one.** `create_task` hands the task
/// to the driver inside the request, and only then does the seam write its marker (a write and a
/// rename). The driver's first transaction panics and ends the daemon at once. If the driver is
/// faster than the marker's write, which on Windows' file system it often is, the daemon ends with
/// no marker; if it is slower, the daemon ends held, with one. In both the request was applied
/// (the task is in the store) and no answer was ever written (held, or the process gone), so the
/// client's outcome is the same. The test asserts only what holds on both: the error, the task in
/// the store, and, if the marker is there, that the hold was never released.
#[test]
fn a_panic_in_a_running_tasks_own_transaction_before_the_answer_gives_an_answer_lost_error_and_the_next_start_recovers_it()
 {
    let env = Env::new();
    let hold = env.data.path().join("hold");
    std::fs::create_dir_all(&hold).unwrap();
    env.start_daemon_holding_the_answer("store_lock:step_started", &hold);

    let started = Instant::now();
    let (code, run) = env.json(&["run", "the task that panics", "--scope", &env.scope()]);
    assert_daemon_unavailable(code, &run);
    assert!(
        started.elapsed() < BOUND,
        "the client ended within its bound"
    );
    assert_eq!(run["error"]["detail"]["reason"], "answer_lost", "{run}");
    let message = run["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("its answer was lost")
            && message.contains("mimlys task list")
            && message.contains("mimlys daemon restart"),
        "the error says that the answer was lost and what to do: {message}"
    );
    // The answer was never released: if the daemon got as far as holding it, nothing let it go.
    assert!(!hold.join("go-create_task").exists());

    env.wait_until_no_daemon();
    assert_two_lines(
        &env.log(),
        &[NOT_CONTAINED, "a panic at store_lock:step_started"],
        DAEMON,
    );
    let ids = env.task_ids();
    assert_eq!(ids.len(), 1, "{ids:?}");
    let (code, listed) = env.json(&["task", "list"]);
    assert_eq!(code, 0, "{listed}");
    assert_eq!(listed[0]["state"], "running", "nobody runs it: {listed}");

    // The next start recovers it.
    env.start_daemon("none", None);
    let (code, shown) = env.json(&["task", "show", &ids[0]]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown["task"]["state"], "halted", "{shown}");
    assert_eq!(shown["task"]["halt_reason"], "recovered", "{shown}");
}
