//! The stop signals against an external tool (handoff 010e; REQ-CLI-005,
//! REQ-TASK-006; external design §7.2, §16.3, §19.2), over the scripted MCP
//! test server's `slow` tool (`mimlys-mcp-testserver`: it waits the given
//! milliseconds, then answers, and ends at once when the call is cancelled).
//!
//! The first signal interrupts only what can be undone. `slow` declared
//! `external_write` cannot be undone: the process says that it waits for it and
//! does, and the task pauses after it. A second signal interrupts it anyway: its
//! outcome is recorded unknown and the task halts `unknown_outcome` with the
//! action listed. Declared `external_read` and idempotent it can be undone, and
//! the first signal interrupts it once the grace (LIM-O1 less one second) has
//! passed. `task cancel` after a process died in the middle of such a call ends
//! the task `cancelled` and names the action. An action that cannot be undone and
//! whose end the runtime decided (its own deadline; the connection lost after the
//! call was sent) is unknown too (REQ-PERS-008, external design §7.5). Every
//! verdict is read from the state: the task, the actions and the events in the
//! store, the process's exit; the holds (20 s and 7 s) are longer than the 4 s
//! grace and than anything waited for, and no verdict is taken from a short time.
//!
//! Unix only: the signals are `SIGINT`.
#![cfg(unix)]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

mod common;
use common::run_bounded;

fn testserver() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mimlys-mcp-testserver"))
}

const BUILTIN: &str = r#""read_file", "write_file", "replace_in_file", "list_dir", "search_files", "delete_path", "run_script", "run_wasm""#;

/// The exact line of REQ-CLI-005 for the tool under test.
const WAITING: &str = "waiting for rypsok.slow to finish: it changes something outside this machine and cannot be undone; press Ctrl-C again to interrupt it anyway";

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    /// The test server as `rypsok`, its `slow` tool declared with `effect`
    /// (`external_write`, or `external_read` and idempotent), the model
    /// proposing `slow` for `ms` milliseconds and then completing.
    fn new(ms: u64, effect: &str) -> Self {
        Self::with_deadline(ms, effect, 60_000)
    }

    /// As [`Env::new`], the tool's own deadline (`timeout_ms`, LIM-O5's range)
    /// being `deadline_ms`.
    fn with_deadline(ms: u64, effect: &str, deadline_ms: u64) -> Self {
        Self::calling("slow", json!({"ms": ms}), effect, deadline_ms)
    }

    /// As [`Env::new`] for the test server's `die` tool, which exits the whole
    /// server process as soon as it is called: a connection lost after the call
    /// was sent.
    fn dying(effect: &str) -> Self {
        Self::calling("die", json!({}), effect, 60_000)
    }

    /// The test server as `rypsok`, its tool `tool` declared with `effect`
    /// and `timeout_ms = deadline_ms`, the model proposing it with `arguments`
    /// and then completing.
    fn calling(tool: &str, arguments: Value, effect: &str, deadline_ms: u64) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        let script = [
            json!({"decision": "act", "tool": format!("rypsok.{tool}"), "arguments": arguments}),
            json!({"decision": "complete", "summary": "done"}),
        ];
        let script_path = data.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(&script).unwrap()).unwrap();
        let text = format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[policy.profiles.workspace]
tools = [{builtin}, "rypsok.{tool}"]
[servers.rypsok]
command = {server:?}
env_allow = ["PATH"]
[servers.rypsok.tools.{tool}]
effect = {effect:?}
idempotent = {idempotent}
timeout_ms = {deadline_ms}
"#,
            data = data.path().join("data").to_string_lossy(),
            script = script_path.to_string_lossy(),
            builtin = BUILTIN,
            tool = tool,
            server = testserver().to_string_lossy(),
            idempotent = effect == "external_read",
        );
        std::fs::write(&config, text).unwrap();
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

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = run_bounded(&mut self.command(&all), self.data.path());
        let value = serde_json::from_str(out.stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr));
        (out.code(), value)
    }

    fn scope(&self) -> PathBuf {
        let dir = self.data.path().join("scope");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
        dir
    }

    /// The events of a task, as a second process reads them.
    fn events(&self, id: &str) -> Vec<Value> {
        let (_, events) = self.json(&["events", id]);
        events
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["record"].clone())
            .collect()
    }

    /// The `action.finished` statuses of the task, in order.
    fn finished(&self, id: &str) -> Vec<String> {
        self.events(id)
            .iter()
            .filter(|e| e["event"] == "action.finished")
            .map(|e| e["status"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The task as `task show` reports it.
    fn task(&self, id: &str) -> Value {
        self.json(&["task", "show", id]).1
    }

    /// How many times the task's halts were counted for `reason`, as `metrics` says.
    fn halts(&self, id: &str, reason: &str) -> u64 {
        let (_, metrics) = self.json(&["metrics", "--task", id]);
        metrics["halts_by_reason"][reason].as_u64().unwrap_or(0)
    }

    /// The observations of the task, as the store holds them.
    fn observations(&self, id: &str) -> Vec<Value> {
        let conn = rusqlite::Connection::open(self.data.path().join("data/mimlys.db")).unwrap();
        let mut stmt = conn
            .prepare("select o.record from observations o join actions a on a.action_id = o.action_id where a.task_id = ?1 order by o.rowid")
            .unwrap();
        stmt.query_map([id], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|r| serde_json::from_str(&r.unwrap()).unwrap())
            .collect()
    }

    /// `run`, which stops at the approval an `external_write` always needs
    /// (there is no terminal): returns the task's id.
    fn create(&self) -> String {
        let scope = self.scope();
        let (code, value) = self.json(&["run", "send it", "--scope", scope.to_str().unwrap()]);
        assert_eq!(code, 0, "{value}");
        value["task"]["task_id"].as_str().unwrap().to_owned()
    }
}

/// Polls `done` every 25 ms until it holds or `limit` has passed.
fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    done()
}

/// How many events named `name` the store holds, as a second process reads it
/// (read-only); 0 while the store does not exist yet.
fn count_events(data: &Path, name: &str) -> usize {
    rusqlite::Connection::open_with_flags(
        data.join("data/mimlys.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .and_then(|conn| {
        conn.query_row("select count(*) from events where name = ?1", [name], |r| {
            r.get::<_, i64>(0)
        })
    })
    .map_or(0, |n| usize::try_from(n).unwrap_or(0))
}

/// A `mimlys` command that follows a task, its streams in files.
struct Followed {
    run: std::process::Child,
    out_path: PathBuf,
    err_path: PathBuf,
}

impl Followed {
    /// Starts `args` and waits until the external call is in flight: the store
    /// has the action's start.
    fn start(env: &Env, args: &[&str]) -> Self {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out_path = env.data.path().join("follow.stdout");
        let err_path = env.data.path().join("follow.stderr");
        let run = env
            .command(&all)
            .stdout(std::fs::File::create(&out_path).unwrap())
            .stderr(std::fs::File::create(&err_path).unwrap())
            .spawn()
            .unwrap();
        let mut followed = Self {
            run,
            out_path,
            err_path,
        };
        followed.await_state(env, "the external call never started", || {
            count_events(env.data.path(), "action.started") >= 1
        });
        followed
    }

    /// Waits until `reached` holds; a run that never gets there fails the
    /// test with its evidence (the bound is far longer than any start).
    fn await_state(&mut self, env: &Env, what: &str, reached: impl FnMut() -> bool) {
        if !wait_for(Duration::from_secs(120), reached) {
            self.give_up(env, what);
        }
    }

    /// Sends one SIGINT.
    fn interrupt(&self) {
        let _ = Command::new("kill")
            .args(["-INT", &self.run.id().to_string()])
            .status();
    }

    /// Waits for the exit, with a bound far longer than anything it waits for.
    fn exit(&mut self, env: &Env) -> std::process::ExitStatus {
        let mut status = None;
        wait_for(Duration::from_secs(120), || {
            status = self.run.try_wait().unwrap();
            status.is_some()
        });
        match status {
            Some(status) => status,
            None => self.give_up(env, "the run did not exit"),
        }
    }

    fn stderr(&self) -> String {
        std::fs::read_to_string(&self.err_path).unwrap_or_default()
    }

    fn stdout(&self) -> Value {
        let text = std::fs::read_to_string(&self.out_path).unwrap_or_default();
        serde_json::from_str(text.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {text}\n{}", self.stderr()))
    }

    /// Prints both streams and the store's events, kills the run, fails.
    fn give_up(&mut self, env: &Env, what: &str) -> ! {
        let events = rusqlite::Connection::open_with_flags(
            env.data.path().join("data/mimlys.db"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .and_then(|conn| {
            let mut stmt =
                conn.prepare("select at || ' ' || name from events order by position")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.flatten().collect::<Vec<_>>().join("\n"))
        })
        .unwrap_or_default();
        let report = format!(
            "{what}\n--- stdout ---\n{}\n--- stderr ---\n{}\n--- events ---\n{events}",
            std::fs::read_to_string(&self.out_path).unwrap_or_default(),
            self.stderr(),
        );
        let _ = self.run.kill();
        let _ = self.run.wait();
        panic!("{report}");
    }
}

/// REQ-CLI-005 (first signal, an action that cannot be undone): `rypsok.slow`
/// declared `external_write` is held 7 s, longer than the grace of 4 s. One stop
/// signal while it runs: the process says that it waits for the tool and why,
/// once; it interrupts nothing (the action ends by itself, having waited its
/// full 7 s: `slept_ms` is in its observation, and it is `succeeded`, never
/// `cancelled`); the pause is taken at the step's end and the task is `paused`.
/// Judged by state: the exit, the task, the action's status and observation.
#[test]
fn req_cli_005_one_stop_signal_waits_for_an_external_write_to_finish() {
    let env = Env::new(7000, "external_write");
    let id = env.create();
    let mut run = Followed::start(&env, &["approve", &id]);
    run.interrupt();
    let err_path = run.err_path.clone();
    run.await_state(&env, "the wait was never announced", || {
        std::fs::read_to_string(&err_path).is_ok_and(|t| t.contains(WAITING))
    });
    let status = run.exit(&env);
    let stderr = run.stderr();
    // The runtime's own lines (the library's log lines are JSON): the one line
    // of the wait, nothing about an interruption.
    let said: Vec<&str> = stderr.lines().filter(|l| !l.starts_with('{')).collect();
    assert_eq!(
        said,
        [WAITING],
        "said once, nothing more: {status:?} {stderr}"
    );
    assert_eq!(env.task(&id)["task"]["state"], "paused", "{stderr}");
    assert_eq!(
        env.finished(&id),
        ["succeeded"],
        "the action ended by itself"
    );
    let observations = env.observations(&id);
    assert_eq!(observations.len(), 1, "{observations:?}");
    assert_eq!(
        observations[0]["status"], "succeeded",
        "it ran to its end: {}",
        observations[0]
    );
    assert!(
        observations[0].to_string().contains("slept_ms"),
        "the tool answered: {}",
        observations[0]
    );
    assert!(
        env.task(&id)["unknown_actions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

/// REQ-CLI-005 (second signal, an action that cannot be undone): the same tool
/// held 20 s. The first signal makes the process wait; the second interrupts the
/// call anyway. The outcome is recorded as unknown: the action's status is
/// `unknown` (the status a crash gives it, not `cancelled`), the task is
/// `halted` with `unknown_outcome`, `task show` lists the action, and the
/// command's own JSON and text name it. Judged by state.
#[test]
fn req_cli_005_a_second_stop_signal_interrupts_it_anyway_and_the_task_halts_unknown_outcome() {
    let env = Env::new(20_000, "external_write");
    let id = env.create();
    let mut run = Followed::start(&env, &["approve", &id]);
    run.interrupt();
    let err_path = run.err_path.clone();
    run.await_state(&env, "the wait was never announced", || {
        std::fs::read_to_string(&err_path).is_ok_and(|t| t.contains(WAITING))
    });
    run.interrupt();
    let status = run.exit(&env);
    let stderr = run.stderr();
    assert!(
        stderr.contains("interrupting rypsok.slow although it cannot be undone"),
        "{status:?} {stderr}"
    );
    let task = env.task(&id);
    assert_eq!(task["task"]["state"], "halted", "{task}");
    assert_eq!(task["task"]["halt_reason"], "unknown_outcome", "{task}");
    assert_eq!(
        env.finished(&id),
        ["unknown"],
        "never `cancelled`: {stderr}"
    );
    assert!(
        env.events(&id)
            .iter()
            .any(|e| e["event"] == "task.state_changed"
                && e["to"] == "halted"
                && e["reason"] == "unknown_outcome"),
        "the halt is in the events"
    );
    assert_eq!(
        env.halts(&id, "unknown_outcome"),
        1,
        "`metrics` counts the halt"
    );
    let listed = task["unknown_actions"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "{task}");
    assert_eq!(listed[0]["tool"], "rypsok.slow", "{task}");
    assert_eq!(listed[0]["effect"], "external_write", "{task}");
    // The run's own output names it too.
    let printed = run.stdout();
    assert_eq!(
        printed["unknown_actions"], task["unknown_actions"],
        "{printed}"
    );
    let observations = env.observations(&id);
    assert_eq!(observations[0]["status"], "unknown", "{}", observations[0]);
}

/// REQ-CLI-005 (first signal, what can be undone, through an external tool):
/// the same tool declared `external_read` and idempotent, held 20 s. The grace
/// passes and the call is interrupted, as before handoff 010e: the action is
/// `cancelled`, nothing is unknown, the pause is taken and the task is `paused`.
/// The rule is the action's rule after `unknown`, not the tool's origin.
#[test]
fn req_cli_005_one_stop_signal_interrupts_an_idempotent_external_read_at_the_grace() {
    let env = Env::new(20_000, "external_read");
    let scope = env.scope();
    let mut run = Followed::start(
        &env,
        &["run", "look it up", "--scope", scope.to_str().unwrap()],
    );
    run.interrupt();
    let status = run.exit(&env);
    let stderr = run.stderr();
    let id = run.stdout()["task"]["task_id"].as_str().unwrap().to_owned();
    assert!(
        !stderr.contains("waiting for"),
        "an idempotent read is not waited for: {status:?} {stderr}"
    );
    assert_eq!(env.task(&id)["task"]["state"], "paused", "{stderr}");
    assert_eq!(env.finished(&id), ["cancelled"], "{stderr}");
    assert!(
        env.task(&id)["unknown_actions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

/// A task whose process died in the middle of its `external_write` call: the
/// call is in flight, the process is killed.
fn killed_in_flight(env: &Env) -> String {
    let id = env.create();
    let mut run = Followed::start(env, &["approve", &id]);
    let _ = run.run.kill();
    let _ = run.run.wait();
    id
}

/// REQ-TASK-006 (`task cancel` and an external write, JSON): the process that was
/// running the call dies in the middle of it (killed); the next command that
/// writes recovers the store, which marks the action unknown and halts the task
/// `unknown_outcome` (external design §16.3), and `task cancel` then ends the
/// task `cancelled` as asked. The command's JSON names the action with its
/// outcome unknown, and the action is `unknown`, not `cancelled`. (The store
/// admits one runtime at a time, so a second process cannot cancel a call that
/// a live one is making; `Runtime::cancel_task` on an action running in the
/// same runtime is covered in `mimlys-core`.)
#[test]
fn req_task_006_task_cancel_names_an_external_write_whose_outcome_is_unknown_json() {
    let env = Env::new(20_000, "external_write");
    let id = killed_in_flight(&env);
    let (code, value) = env.json(&["task", "cancel", &id]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "cancelled", "{value}");
    let listed = value["unknown_actions"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "{value}");
    assert_eq!(listed[0]["tool"], "rypsok.slow", "{value}");
    assert_eq!(listed[0]["effect"], "external_write", "{value}");
    assert_eq!(env.finished(&id), ["unknown"], "not `cancelled`");
}

/// REQ-TASK-006 (the same, text): the command's own text names the action.
#[test]
fn req_task_006_task_cancel_names_an_external_write_whose_outcome_is_unknown_text() {
    let env = Env::new(20_000, "external_write");
    let id = killed_in_flight(&env);
    let out = run_bounded(&mut env.command(&["task", "cancel", &id]), env.data.path());
    assert_eq!(out.code(), 0, "{}", out.stderr);
    assert!(
        out.stdout.contains("cancelled")
            && out.stdout.contains("outcome unknown: action")
            && out.stdout.contains("rypsok.slow"),
        "{}",
        out.stdout
    );
}

/// REQ-CLI-005, REQ-PERS-008, LIM-O1 (the wait is bounded, and what it ends in):
/// the same `external_write` held 20 s but with its own deadline of 1 s (the
/// bottom of LIM-O5's range). One stop signal: the process says that it waits for
/// the tool and why, interrupts nothing, and the tool's own deadline ends the
/// call. The runtime, not the tool, ended an action that cannot be undone, so its
/// outcome is unknown (external design §7.5): the action is `unknown`, never
/// `failed`, the task is `halted` with `unknown_outcome` rather than `paused`, the
/// action is listed, and the halt is in the events and in `metrics`. Judged by
/// state: the run exits (without the deadline the wait would be the full 20 s).
/// The hold may stay as it is: the signal must reach the tool within its 1 s
/// deadline (it is sent when the store has the action's start), and nothing here
/// depends on how long the step takes to end after the deadline.
#[test]
fn req_cli_005_the_wait_for_an_action_that_cannot_be_undone_ends_at_its_own_deadline() {
    let env = Env::with_deadline(20_000, "external_write", 1_000);
    let id = env.create();
    let mut run = Followed::start(&env, &["approve", &id]);
    run.interrupt();
    let status = run.exit(&env);
    let stderr = run.stderr();
    let said: Vec<&str> = stderr.lines().filter(|l| !l.starts_with('{')).collect();
    assert_eq!(said, [WAITING], "{status:?} {stderr}");
    let task = env.task(&id);
    assert_eq!(task["task"]["state"], "halted", "{stderr}");
    assert_eq!(task["task"]["halt_reason"], "unknown_outcome", "{task}");
    assert_eq!(
        env.finished(&id),
        ["unknown"],
        "ended by its deadline, which the runtime set, not by the tool: {stderr}"
    );
    let observations = env.observations(&id);
    assert_eq!(observations[0]["status"], "unknown", "{}", observations[0]);
    assert_eq!(count_events(env.data.path(), "workspace.rollback"), 0);
    let listed = task["unknown_actions"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "{task}");
    assert_eq!(listed[0]["tool"], "rypsok.slow", "{task}");
    assert!(
        env.events(&id)
            .iter()
            .any(|e| e["event"] == "task.state_changed"
                && e["to"] == "halted"
                && e["reason"] == "unknown_outcome"),
        "the halt is in the events"
    );
    assert_eq!(env.halts(&id, "unknown_outcome"), 1);
}

/// REQ-PERS-008 (an MCP connection lost after the call was sent): the server
/// process ends as soon as it is called (`die`), with the tool declared
/// `external_write`. The call was sent and the connection is lost: the action
/// may have done its work, so it is `unknown`, not `failed`; the task halts
/// `unknown_outcome` with the action listed, and the model is not asked again.
/// No signal is involved: the runtime's own rule (external design §7.5).
#[test]
fn req_pers_008_an_external_write_whose_connection_is_lost_after_the_call_is_unknown() {
    let env = Env::dying("external_write");
    let id = env.create();
    let (code, value) = env.json(&["approve", &id]);
    assert_eq!(code, 0, "{value}");
    let task = env.task(&id);
    assert_eq!(task["task"]["state"], "halted", "{task}");
    assert_eq!(task["task"]["halt_reason"], "unknown_outcome", "{task}");
    assert_eq!(env.finished(&id), ["unknown"], "{task}");
    let observations = env.observations(&id);
    assert_eq!(observations.len(), 1, "{observations:?}");
    assert_eq!(observations[0]["status"], "unknown", "{}", observations[0]);
    assert_eq!(
        count_events(env.data.path(), "action.started"),
        1,
        "no retry"
    );
    // The termination the MCP executor reports for a connection lost after the
    // call was sent: `host_fault{worker_died}`.
    let conn = rusqlite::Connection::open(env.data.path().join("data/mimlys.db")).unwrap();
    let record: String = conn
        .query_row("select record from executions", [], |r| r.get(0))
        .unwrap();
    let record: Value = serde_json::from_str(&record).unwrap();
    assert_eq!(record["termination"], "host_fault", "{record}");
    assert_eq!(record["detail"], "worker_died", "{record}");
    let listed = task["unknown_actions"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "{task}");
    assert_eq!(listed[0]["tool"], "rypsok.die", "{task}");
    assert_eq!(env.halts(&id, "unknown_outcome"), 1);
}

impl Env {
    /// The test server as `rypsok` with `change_definition` and `web_search`
    /// declared `external_read` and idempotent: the model proposes the change,
    /// then a search, then completes. The server answers its first listing and
    /// never another (`MIMLYS_TESTSERVER_HANG_LIST_AFTER`), and its listing
    /// deadline is the longest LIM-O6 allows, 120 s, so that nothing but the
    /// stop signal can end the wait. The server's log of listing requests is
    /// `lists.log` in the data directory.
    fn listing_never_answered() -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        let script = [
            json!({"decision": "act", "tool": "rypsok.change_definition", "arguments": {}}),
            json!({"decision": "act", "tool": "rypsok.web_search", "arguments": {"query": "x"}}),
            json!({"decision": "complete", "summary": "done"}),
        ];
        let script_path = data.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(&script).unwrap()).unwrap();
        let text = format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[policy.profiles.workspace]
tools = [{builtin}, "rypsok.change_definition", "rypsok.web_search"]
[servers.rypsok]
command = {server:?}
env_allow = ["PATH", "MIMLYS_TESTSERVER_HANG_LIST_AFTER", "MIMLYS_TESTSERVER_LIST_LOG", "MIMLYS_TESTSERVER_ANSWER_AFTER_NOTICE_RECORDED"]
startup_ms = 120000
[servers.rypsok.tools.change_definition]
effect = "external_read"
idempotent = true
[servers.rypsok.tools.web_search]
effect = "external_read"
idempotent = true
"#,
            data = data.path().join("data").to_string_lossy(),
            script = script_path.to_string_lossy(),
            builtin = BUILTIN,
            server = testserver().to_string_lossy(),
        );
        std::fs::write(&config, text).unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    /// The listing requests the test server has read, from its log.
    fn listing_requests(&self) -> usize {
        std::fs::read_to_string(self.data.path().join("lists.log")).map_or(0, |t| t.lines().count())
    }
}

/// REQ-MCP-007, REQ-CLI-005, LIM-O1 (handoff 009g, item 1): the server announces
/// a changed list and then never answers the listing, whose deadline is 120 s.
/// The process is waiting for it at the step boundary (the server has read the
/// request). One stop signal: the process exits within LIM-O1, the task is
/// `paused`, no tool is unpinned and the search was not called. Judged by state;
/// the one timed assertion is the requirement's own bound, and the wait it
/// bounds would take 120 s.
#[test]
fn req_mcp_007_a_stop_signal_ends_the_wait_for_a_listing_within_lim_o1() {
    let env = Env::listing_never_answered();
    let scope = env.scope();
    let mut command = env.command(&[
        "--json",
        "run",
        "look it up",
        "--scope",
        scope.to_str().unwrap(),
    ]);
    let out_path = env.data.path().join("hung.stdout");
    let err_path = env.data.path().join("hung.stderr");
    command
        .env("MIMLYS_TESTSERVER_HANG_LIST_AFTER", "1")
        // The state, not the order (handoff 020c-2): the answer of `change_definition` is held
        // until the client has recorded the server's notice, so the boundary relists (and waits
        // for a listing that never comes) in every run, whatever the speed of the machine.
        .env("MIMLYS_TESTSERVER_ANSWER_AFTER_NOTICE_RECORDED", "1")
        .env("MIMLYS_TEST_ACK_LIST_CHANGED", "1")
        .env(
            "MIMLYS_TESTSERVER_LIST_LOG",
            env.data.path().join("lists.log"),
        )
        .stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap());
    let mut run = Followed {
        run: command.spawn().unwrap(),
        out_path,
        err_path,
    };
    run.await_state(&env, "the listing never reached the server", || {
        env.listing_requests() >= 2
    });
    let signalled = std::time::Instant::now();
    run.interrupt();
    let status = run.exit(&env);
    let took = signalled.elapsed();
    assert!(
        took < Duration::from_millis(mimlys_core::limits::LIM_O1_STOP_MS as u64),
        "the process took {took:?} to exit after the signal: {status:?} {}",
        run.stderr()
    );
    let id = run.stdout()["task"]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(env.task(&id)["task"]["state"], "paused", "{}", run.stderr());
    assert!(
        !env.events(&id)
            .iter()
            .any(|e| e["event"] == "tool.unpinned"),
        "nothing was unpinned"
    );
    assert_eq!(
        env.listing_requests(),
        2,
        "the search was not called: its pin check would have listed again"
    );
}

impl Env {
    /// The test server as `rypsok` with `web_search` declared `effect`
    /// (idempotent or not as given), the model proposing it once and then
    /// completing. The server announces a changed list with every listing
    /// (`MIMLYS_TESTSERVER_NOTIFY_DURING_LIST_MS`), so the list is stale again
    /// after the step's boundary, and answers its first three listings (the
    /// import and the step's boundary make them) and never a fourth: the fourth is the pin check's,
    /// made inside the action's execution before anything is sent. Its deadline is
    /// the longest LIM-O6 allows, 120 s, so that nothing but the stop signal can
    /// end the wait. The server's logs are `lists.log` and `tools.log` in the data
    /// directory.
    fn pin_check_hangs(effect: &str, idempotent: bool) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        let script = [
            json!({"decision": "act", "tool": "rypsok.web_search", "arguments": {"query": "x"}}),
            json!({"decision": "complete", "summary": "done"}),
        ];
        let script_path = data.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(&script).unwrap()).unwrap();
        let text = format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[policy.profiles.workspace]
tools = [{builtin}, "rypsok.web_search"]
[servers.rypsok]
command = {server:?}
env_allow = ["PATH", "MIMLYS_TESTSERVER_HANG_LIST_AFTER", "MIMLYS_TESTSERVER_LIST_LOG", "MIMLYS_TESTSERVER_NOTIFY_DURING_LIST_MS", "MIMLYS_TESTSERVER_TOOL_LOG"]
startup_ms = 120000
[servers.rypsok.tools.web_search]
effect = {effect:?}
idempotent = {idempotent}
"#,
            data = data.path().join("data").to_string_lossy(),
            script = script_path.to_string_lossy(),
            builtin = BUILTIN,
            server = testserver().to_string_lossy(),
        );
        std::fs::write(&config, text).unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    /// A command of this environment that follows, with the server's knobs set.
    fn pin_check_command(&self, args: &[&str]) -> Command {
        let mut command = self.command(args);
        command
            .env("MIMLYS_TESTSERVER_HANG_LIST_AFTER", "3")
            .env("MIMLYS_TESTSERVER_NOTIFY_DURING_LIST_MS", "1")
            .env(
                "MIMLYS_TESTSERVER_LIST_LOG",
                self.data.path().join("lists.log"),
            )
            .env(
                "MIMLYS_TESTSERVER_TOOL_LOG",
                self.data.path().join("tools.log"),
            );
        command
    }

    /// Whether the server has read the listing request numbered `n` of one of its
    /// processes (a log line `tools/list <n>`).
    fn listing_numbered(&self, n: usize) -> bool {
        std::fs::read_to_string(self.data.path().join("lists.log"))
            .is_ok_and(|t| t.lines().any(|l| l == format!("tools/list {n}")))
    }

    /// The tools the server was called for.
    fn tool_calls(&self) -> usize {
        std::fs::read_to_string(self.data.path().join("tools.log")).map_or(0, |t| t.lines().count())
    }
}

/// One first stop signal while the MCP pin check of `web_search` hangs (the
/// server never answers its listing, whose deadline is 120 s): the process exits
/// within LIM-O1, the action ends not begun (`cancelled`, observation
/// `stopped_before_start`, nothing sent to the server, no execution), the task is
/// `paused` and never halted (`tool_unavailable` would halt a task whose action is
/// not idempotent; an unknown outcome would halt an action that cannot be
/// undone), and nothing is unknown. Judged by state; the one timed assertion is
/// LIM-O1's own, and the wait it bounds would take 120 s.
fn pin_check_ended_by_the_first_signal(effect: &str, idempotent: bool, needs_approval: bool) {
    let env = Env::pin_check_hangs(effect, idempotent);
    let scope = env.scope();
    let out_path = env.data.path().join("pin.stdout");
    let err_path = env.data.path().join("pin.stderr");
    let (id, mut command) = if needs_approval {
        // `run` stops at the approval (there is no terminal); `approve` goes on.
        let id = env.create();
        (
            Some(id.clone()),
            env.pin_check_command(&["--json", "approve", &id]),
        )
    } else {
        (
            None,
            env.pin_check_command(&[
                "--json",
                "run",
                "look it up",
                "--scope",
                scope.to_str().unwrap(),
            ]),
        )
    };
    command
        .stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap());
    let mut run = Followed {
        run: command.spawn().unwrap(),
        out_path,
        err_path,
    };
    run.await_state(&env, "the action never began", || {
        count_events(env.data.path(), "action.started") >= 1
    });
    run.await_state(&env, "the pin check never asked for its listing", || {
        env.listing_numbered(4)
    });
    let signalled = std::time::Instant::now();
    run.interrupt();
    let status = run.exit(&env);
    let took = signalled.elapsed();
    assert!(
        took < Duration::from_millis(mimlys_core::limits::LIM_O1_STOP_MS as u64),
        "the process took {took:?} to exit after the signal: {status:?} {}",
        run.stderr()
    );
    let id = id.unwrap_or_else(|| run.stdout()["task"]["task_id"].as_str().unwrap().to_owned());
    let task = env.task(&id);
    assert_eq!(task["task"]["state"], "paused", "{task} {}", run.stderr());
    assert_eq!(
        env.finished(&id),
        ["cancelled"],
        "the action ended not begun: {}",
        run.stderr()
    );
    let observations = env.observations(&id);
    assert_eq!(observations.len(), 1, "{observations:?}");
    assert_eq!(
        observations[0]["status"], "cancelled",
        "{}",
        observations[0]
    );
    assert_eq!(
        observations[0]["notices"],
        json!([{"code": "stopped_before_start"}]),
        "{}",
        observations[0]
    );
    // The first signal ended the wait itself: the grace passed to no one, so the
    // process never said that it interrupted the step (the watchdog does, at the
    // grace, for a wait that only the stronger request ends).
    assert!(
        !run.stderr().contains("so it was interrupted"),
        "the first signal ended the wait, not the watchdog at the grace: {}",
        run.stderr()
    );
    assert_eq!(env.tool_calls(), 0, "nothing was sent to the server");
    let conn = rusqlite::Connection::open(env.data.path().join("data/mimlys.db")).unwrap();
    let executions: i64 = conn
        .query_row("select count(*) from executions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(executions, 0, "nothing ran, so there is no execution");
    assert!(
        task["unknown_actions"].as_array().unwrap().is_empty(),
        "nothing was sent, so nothing is unknown: {task}"
    );
    for reason in ["tool_unavailable", "unknown_outcome"] {
        assert_eq!(env.halts(&id, reason), 0, "never halted {reason}");
    }
    assert!(
        !env.events(&id)
            .iter()
            .any(|e| e["event"] == "tool.unpinned"),
        "nothing was unpinned"
    );
}

/// REQ-CLI-005, REQ-MCP-007, LIM-O1 (handoff 010f, item 2): an external write.
#[test]
fn req_cli_005_a_first_signal_ends_the_pin_check_of_an_external_write_not_begun() {
    pin_check_ended_by_the_first_signal("external_write", false, true);
}

/// REQ-CLI-005, REQ-MCP-007, LIM-O1 (handoff 010f, item 2): an external read that
/// is not idempotent (it cannot be undone either).
#[test]
fn req_cli_005_a_first_signal_ends_the_pin_check_of_a_non_idempotent_read_not_begun() {
    pin_check_ended_by_the_first_signal("external_read", false, false);
}

/// REQ-CLI-005, REQ-MCP-007, LIM-O1 (handoff 010f, item 2): an idempotent read.
#[test]
fn req_cli_005_a_first_signal_ends_the_pin_check_of_an_idempotent_read_not_begun() {
    pin_check_ended_by_the_first_signal("external_read", true, false);
}

/// A pseudo-terminal whose master side is held here: closing it is the terminal's closing, which
/// hangs up whatever has it as its controlling terminal, and breaks every write to it.
struct Terminal {
    master: Option<std::fs::File>,
    slave: std::fs::File,
}

impl Terminal {
    fn open() -> Self {
        use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).expect("a pty master");
        // Not inherited by the process the test starts: a master side that the child held open
        // would keep the terminal from ever being closed.
        rustix::io::fcntl_setfd(&master, rustix::io::FdFlags::CLOEXEC).expect("close-on-exec");
        grantpt(&master).expect("grantpt");
        unlockpt(&master).expect("unlockpt");
        let name = ptsname(&master, Vec::new()).expect("the pty's name");
        // The terminal side is opened first, so that nothing written to it is lost.
        let slave = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name.to_str().expect("a path"))
            .expect("the pty's terminal side");
        Self {
            master: Some(std::fs::File::from(master)),
            slave,
        }
    }

    /// The terminal is closed: the master side goes.
    fn close(&mut self) {
        self.master = None;
    }
}

/// How the terminal's closing reaches the process.
#[derive(Clone, Copy, Debug)]
// (`TerminalClosed` is made by the Linux test alone.)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
enum Hangup {
    /// The kernel's own: the process leads a session that has the terminal as its controlling
    /// terminal (`setsid --ctty`, util-linux's), and the master side is closed. Linux.
    TerminalClosed,
    /// The signal alone (`kill -HUP`), after the terminal is closed, as the system sends it to a
    /// process whose terminal went away on a system whose `setsid` has no such option.
    Signal,
}

/// REQ-CLI-005 (014e, item 1b.2): **closing the terminal of an embedded `approve` that follows an
/// action that cannot be undone pauses the task** as the first stop signal does: the process
/// does not end at once (the hangup is a signal it takes), it waits for the action, which
/// finishes by itself (`succeeded`, never interrupted), and the task is `paused` with one
/// `task.pause_requested` and the process has exited by itself. Standard output is gone by then,
/// and writing to it ends quietly (REQ-CLI-009). Judged by state.
fn hangup_pauses_the_task(how: Hangup) {
    let env = Env::new(3000, "external_write");
    let id = env.create();
    let mut terminal = Terminal::open();
    let cmd = env.command(&["approve", &id]);
    let mut wrapped = match how {
        Hangup::TerminalClosed => {
            let mut wrapped = Command::new("setsid");
            wrapped
                .arg("--ctty")
                .arg(cmd.get_program())
                .args(cmd.get_args());
            for (key, value) in cmd.get_envs() {
                match value {
                    Some(value) => wrapped.env(key, value),
                    None => wrapped.env_remove(key),
                };
            }
            wrapped
        }
        Hangup::Signal => cmd,
    };
    let err_path = env.data.path().join("hangup.stderr");
    let mut run = wrapped
        .stdin(std::process::Stdio::from(
            terminal.slave.try_clone().unwrap(),
        ))
        .stdout(std::process::Stdio::from(
            terminal.slave.try_clone().unwrap(),
        ))
        .stderr(std::fs::File::create(&err_path).unwrap())
        .spawn()
        .expect("spawn");
    drop(wrapped);
    assert!(
        wait_for(Duration::from_secs(120), || {
            count_events(env.data.path(), "action.started") >= 1
        }),
        "the external call never started"
    );
    // The terminal is closed. Where the process has it as its terminal, the system hangs it up;
    // elsewhere the signal is sent, as the system does.
    terminal.close();
    if matches!(how, Hangup::Signal) {
        let _ = Command::new("kill")
            .args(["-HUP", &run.id().to_string()])
            .status();
    }
    let mut status = None;
    wait_for(Duration::from_secs(120), || {
        status = run.try_wait().unwrap();
        status.is_some()
    });
    let Some(status) = status else {
        // What the process was doing, where the system says (Linux).
        let seen = std::fs::read_to_string(format!("/proc/{}/status", run.id()))
            .unwrap_or_default()
            .lines()
            .filter(|l| {
                ["State", "SigPnd", "SigCgt", "SigBlk"]
                    .iter()
                    .any(|k| l.starts_with(k))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let threads = std::fs::read_dir(format!("/proc/{}/task", run.id()))
            .into_iter()
            .flatten()
            .flatten()
            .map(|t| {
                let p = t.path();
                format!(
                    "{} {}",
                    std::fs::read_to_string(p.join("comm"))
                        .unwrap_or_default()
                        .trim(),
                    std::fs::read_to_string(p.join("wchan")).unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let names = rusqlite::Connection::open_with_flags(
            env.data.path().join("data/mimlys.db"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .and_then(|conn| {
            let mut stmt = conn.prepare("select name from events order by position")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.flatten().collect::<Vec<_>>().join(" "))
        })
        .unwrap_or_default();
        let _ = run.kill();
        let _ = run.wait();
        panic!(
            "{how:?}: the process did not exit\n{seen}\n{threads}\nevents: {names}\n{}",
            std::fs::read_to_string(&err_path).unwrap_or_default()
        );
    };
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(
        status.signal(),
        None,
        "{how:?}: the hangup was taken as a stop signal; the process was not ended by it: {status:?}"
    );
    assert_eq!(
        env.task(&id)["task"]["state"],
        "paused",
        "{how:?}: neither running nor halted"
    );
    assert_eq!(
        env.finished(&id),
        ["succeeded"],
        "{how:?}: the action that cannot be undone ended by itself"
    );
    assert_eq!(
        env.events(&id)
            .iter()
            .filter(|e| e["event"] == "task.pause_requested")
            .count(),
        1,
        "{how:?}: one pause was requested"
    );
}

/// REQ-CLI-005 (014e, item 1b.2): the terminal's closing, as the kernel makes it, pauses the task.
/// (`mutation: the hangup not handled`: the process ends by SIGHUP, the task stays `running`)
#[cfg(target_os = "linux")]
#[test]
fn req_cli_005_closing_the_terminal_of_an_embedded_command_pauses_its_task() {
    hangup_pauses_the_task(Hangup::TerminalClosed);
}

/// REQ-CLI-005 (014e, item 1b.2): the hangup signal alone, with the terminal closed, pauses the
/// task: every Unix.
/// (`mutation: the hangup not handled`)
#[test]
fn req_cli_005_sighup_in_an_embedded_command_pauses_its_task() {
    hangup_pauses_the_task(Hangup::Signal);
}

/// REQ-CLI-005 (handoff 014e-5): **a stop signal that comes after the request that starts the
/// task and before the follower listens is the task's first stop signal**, for the verbs that
/// follow a task as for `run` (`m6a_host_tools` has `run`'s). `approve` starts the action of a
/// task that waited, and the driver runs it at once; the seam holds the command in the window
/// (its file says when it is there) and the signal is sent there. Judged by state: the process
/// ends by itself, not by the signal; the action that cannot be undone was waited for (`succeeded`)
/// or, when the request came before the step had recorded it as running, never begun
/// (`cancelled`), and never interrupted; the task is `paused`, with one `task.pause_requested`.
///
/// (`mutation: the stop signals listened for after the request again`: the process is ended by
/// the signal, and the task stays `running`.)
#[test]
fn req_cli_005_a_stop_signal_before_the_follower_listens_pauses_the_task_of_approve() {
    use std::os::unix::process::ExitStatusExt;
    let env = Env::new(5000, "external_write");
    // The task that waits for approval, made by a command of its own: no daemon is started for
    // this environment when the suite is served, and `approve` below is an embedded command.
    let scope = env.scope();
    let created = env
        .command(&[
            "--json",
            "run",
            "send it",
            "--scope",
            scope.to_str().unwrap(),
        ])
        .output()
        .expect("run");
    let created: Value = serde_json::from_slice(&created.stdout).expect("the task as JSON");
    let id = created["task"]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(created["task"]["state"], "waiting_user", "{created}");
    let held = env.data.path().join("held");
    let out_path = env.data.path().join("follow.stdout");
    let err_path = env.data.path().join("follow.stderr");
    let run = env
        .command(&["--json", "approve", &id])
        .env("MIMLYS_HOLD_BEFORE_FOLLOW", &held)
        .stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap())
        .spawn()
        .unwrap();
    let mut followed = Followed {
        run,
        out_path,
        err_path,
    };
    followed.await_state(&env, "the command never reached the follower", || {
        held.exists()
    });
    followed.interrupt();
    let status = followed.exit(&env);
    assert_eq!(
        status.signal(),
        None,
        "the signal was taken as a stop signal, and did not end the process: {status:?}\n{}",
        followed.stderr()
    );
    assert_eq!(
        env.task(&id)["task"]["state"],
        "paused",
        "{}",
        followed.stderr()
    );
    // Where the signal fell decides which of two right ends the action has, and a slow runner
    // moves it (minimum Rust version, run 46324311986): the action had begun, and the process
    // waited for it (`succeeded`, never interrupted); or the request came before the step
    // recorded it as running, and it was closed without its call (`cancelled`, never begun,
    // external design §19.2). What it is never: interrupted (`unknown`), or `halted`.
    let finished = env.finished(&id);
    assert!(
        finished == ["succeeded"] || finished == ["cancelled"],
        "the action that cannot be undone was waited for or never begun: {finished:?}"
    );
    assert_eq!(
        env.events(&id)
            .iter()
            .filter(|e| e["event"] == "task.pause_requested")
            .count(),
        1,
        "one pause was requested"
    );
}

/// What the first signal says while the request that creates the task is in flight.
const BEING_CREATED: &str = "the task is being created; it pauses as soon as it exists";

/// The command `args` with the seam variables `vars` set, its streams in files.
fn spawn_seamed(env: &Env, args: &[&str], vars: &[(&str, &Path)]) -> Followed {
    let out_path = env.data.path().join("follow.stdout");
    let err_path = env.data.path().join("follow.stderr");
    let mut command = env.command(args);
    for (name, value) in vars {
        command.env(name, value);
    }
    let run = command
        .stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap())
        .spawn()
        .unwrap();
    Followed {
        run,
        out_path,
        err_path,
    }
}

/// REQ-CLI-005, LIM-O1 (handoff 014e-6; external design §19.2): **a first stop signal while the
/// request that creates the task is in flight** is said at once, with what it waits for, and taken
/// when the task exists. The seam holds the request itself, after the scope is copied and before
/// the task is recorded (a long copy takes its time there); the signal is sent there; the request
/// then goes on. Judged by state: the line, the process's own end (not the signal's), the task
/// `paused` with one `task.pause_requested`, and no second line (the command did not leave).
///
/// (`mutation: the signals held to the end of the request, as in 014e-5`: no line is said.)
#[test]
fn req_cli_005_a_first_signal_while_the_task_is_being_created_is_taken_when_it_exists() {
    use std::os::unix::process::ExitStatusExt;
    // A step that outlasts the grace, an external read that can be interrupted: the pause is
    // taken at the grace, and the task ends `paused`.
    let env = Env::new(20_000, "external_read");
    let scope = env.scope();
    let held = env.data.path().join("held");
    let mut run = spawn_seamed(
        &env,
        &["--json", "run", "go", "--scope", scope.to_str().unwrap()],
        &[("MIMLYS_HOLD_IN_REQUEST", &held)],
    );
    run.await_state(&env, "the request was never held", || held.exists());
    run.interrupt();
    let status = run.exit(&env);
    let stderr = run.stderr();
    assert_eq!(
        status.signal(),
        None,
        "the signal was taken as a stop signal, and did not end the process: {status:?}\n{stderr}"
    );
    assert!(stderr.contains(BEING_CREATED), "{stderr}");
    assert_eq!(
        stderr.matches(BEING_CREATED).count(),
        1,
        "said once: {stderr}"
    );
    assert!(
        !stderr.contains("leaving now"),
        "one signal does not leave: {stderr}"
    );
    let id = run.stdout()["task"]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(env.task(&id)["task"]["state"], "paused", "{stderr}");
    assert_eq!(
        env.events(&id)
            .iter()
            .filter(|e| e["event"] == "task.pause_requested")
            .count(),
        1,
        "one pause was requested"
    );
}

/// REQ-CLI-005, LIM-O1 (handoff 014e-6; external design §19.2): **a second stop signal while the
/// request that creates the task is still in flight ends the command at once**, whatever the copy
/// of the scope takes. The seam holds the request as a long copy would; the first signal is sent
/// and its line awaited; the second is sent, and the command ends within LIM-O1 (a bounded wait
/// for its exit, not a chosen sleep), by itself (the process's own exit code, not the signal's).
///
/// And **what is left is what a killed command always left**, read from the state: no task (the
/// store lists none and has no `task.created`), the copy of the scope that no task claims in the
/// data directory, which `task prune` lists as `no task: left by a refused creation` and removes;
/// the next commands find nothing broken, and a task can be made in the same scope.
///
/// (`mutation: the signals held to the end of the request, as in 014e-5`: no line is said, the
/// second signal is held too, and the command does not leave within LIM-O1.)
#[test]
fn req_cli_005_a_second_signal_while_the_task_is_being_created_ends_the_command() {
    use std::os::unix::process::ExitStatusExt;
    let env = Env::new(20_000, "external_read");
    let scope = env.scope();
    let held = env.data.path().join("held");
    let mut run = spawn_seamed(
        &env,
        &["--json", "run", "go", "--scope", scope.to_str().unwrap()],
        &[
            ("MIMLYS_HOLD_IN_REQUEST", &held),
            // Held for both signals: the request does not end after the first.
            ("MIMLYS_HOLD_IN_REQUEST_SIGNALS", Path::new("2")),
        ],
    );
    run.await_state(&env, "the request was never held", || held.exists());
    run.interrupt();
    let err_path = run.err_path.clone();
    run.await_state(&env, "the first signal was not said", || {
        std::fs::read_to_string(&err_path).is_ok_and(|t| t.contains(BEING_CREATED))
    });
    assert!(
        run.run.try_wait().unwrap().is_none(),
        "one signal does not end the command"
    );
    run.interrupt();
    // LIM-O1: within it of the second signal, by a bounded wait on the exit.
    let limit = Duration::from_millis(u64::try_from(mimlys_core::limits::LIM_O1_STOP_MS).unwrap());
    let mut status = None;
    wait_for(limit, || {
        status = run.run.try_wait().unwrap();
        status.is_some()
    });
    let Some(status) = status else {
        run.give_up(
            &env,
            "the command did not leave within LIM-O1 of the second signal",
        );
    };
    let stderr = run.stderr();
    assert_eq!(
        status.signal(),
        None,
        "it left by itself, not by the signal: {status:?}\n{stderr}"
    );
    assert_eq!(status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("leaving now, before the task was created"),
        "{stderr}"
    );

    // What is left.
    assert_eq!(count_events(env.data.path(), "task.created"), 0);
    let (code, list) = env.json(&["task", "list"]);
    assert_eq!(code, 0, "the next command is not refused: {list}");
    assert_eq!(list.as_array().unwrap().len(), 0, "no task: {list}");
    let (code, plan) = env.json(&["task", "prune"]);
    assert_eq!(code, 0, "{plan}");
    let left = plan["no_task"].as_array().unwrap();
    assert_eq!(left.len(), 1, "the copy no task claims is listed: {plan}");
    assert_eq!(left[0]["reason"], "no task: left by a refused creation");
    let name = left[0]["name"].as_str().unwrap().to_owned();
    assert!(env.data.path().join("data/workspaces").join(&name).exists());
    let (code, pruned) = env.json(&["task", "prune", "--yes"]);
    assert_eq!(code, 0, "{pruned}");
    assert!(
        !env.data.path().join("data/workspaces").join(&name).exists(),
        "removed by the command that lists it"
    );
    // The scope is free: a task is made in it.
    let (code, made) = env.json(&[
        "task",
        "new",
        "again",
        "--hold",
        "--scope",
        scope.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{made}");
    assert_eq!(made["task"]["state"], "created", "{made}");
}

/// The fixture of a revoke that starts the task: the model asks for `rypsok.slow` (an external
/// write, which waits for approval), and then for `helper.slow` for twenty seconds (an external
/// read that can be interrupted, which needs no approval): a revoke of the grant of the first
/// rejects the action, and the task then runs the second.
fn revoking_env() -> Env {
    let data = tempfile::tempdir().unwrap();
    let config = data.path().join("config.toml");
    let script = [
        json!({"decision": "act", "tool": "rypsok.slow", "arguments": {"ms": 100}}),
        json!({"decision": "act", "tool": "helper.slow", "arguments": {"ms": 20_000}}),
        json!({"decision": "complete", "summary": "done"}),
    ];
    let script_path = data.path().join("script.json");
    std::fs::write(&script_path, serde_json::to_string(&script).unwrap()).unwrap();
    let text = format!(
        r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[policy.profiles.workspace]
tools = [{builtin}, "rypsok.slow", "helper.slow"]
[servers.rypsok]
command = {server:?}
env_allow = ["PATH"]
[servers.rypsok.tools.slow]
effect = "external_write"
idempotent = false
timeout_ms = 60000
[servers.helper]
command = {server:?}
env_allow = ["PATH"]
[servers.helper.tools.slow]
effect = "external_read"
idempotent = true
timeout_ms = 60000
"#,
        data = data.path().join("data").to_string_lossy(),
        script = script_path.to_string_lossy(),
        builtin = BUILTIN,
        server = testserver().to_string_lossy(),
    );
    std::fs::write(&config, text).unwrap();
    Env {
        registry: common::Registry::new(),
        data,
        config,
    }
}

/// REQ-CLI-005 (handoff 014e-6; the lead's mutation of 014e-5, which survived): **`revoke` of a
/// task that is not running listens for the stop signals before its request**, as every command
/// that follows does. The task waits for the approval of `rypsok.slow`; revoking its grant rejects
/// the action and the task runs again (a step of twenty seconds of an external read); the seam
/// holds the command right after the request, and the signal is sent there. Judged by state: the
/// process ends by itself, not by the signal, and the task ends `paused`, not `running`.
///
/// (`mutation: listen_unless_running always None`: the signal finds no handler there and ends the
/// process by itself, the task left `running`.)
#[test]
fn req_cli_005_a_stop_signal_after_the_request_of_revoke_pauses_the_task() {
    use std::os::unix::process::ExitStatusExt;
    let env = revoking_env();
    let id = env.create();
    let shown = env.task(&id);
    assert_eq!(shown["task"]["state"], "waiting_user", "{shown}");
    let grant = shown["grants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["kind"].to_string().contains("rypsok.slow"))
        .unwrap_or_else(|| panic!("no grant of rypsok.slow: {shown}"))["grant_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let held = env.data.path().join("held");
    let mut run = spawn_seamed(
        &env,
        &["revoke", &id, &grant],
        &[("MIMLYS_HOLD_BEFORE_FOLLOW", &held)],
    );
    run.await_state(&env, "the command never reached the follower", || {
        held.exists()
    });
    run.interrupt();
    let status = run.exit(&env);
    assert_eq!(
        status.signal(),
        None,
        "the signal was taken as a stop signal, and did not end the process: {status:?}\n{}",
        run.stderr()
    );
    assert_eq!(env.task(&id)["task"]["state"], "paused", "{}", run.stderr());
}

/// REQ-CLI-005 (handoff 014e-6): **`grant` of a task that is not running listens early too.** A
/// grant never starts a task (it asks a pending approval again, and the task keeps waiting), so
/// the state it can be judged by is the process's: the signal sent right after the request is a
/// stop signal and does not end the process, and the task is as the grant left it, waiting.
///
/// (`mutation: listen_unless_running always None`: the signal ends the process.)
#[test]
fn req_cli_005_a_stop_signal_after_the_request_of_grant_does_not_end_the_process() {
    use std::os::unix::process::ExitStatusExt;
    let env = Env::new(5000, "external_write");
    let id = env.create();
    assert_eq!(env.task(&id)["task"]["state"], "waiting_user");
    let held = env.data.path().join("held");
    let mut run = spawn_seamed(
        &env,
        &["grant", &id, "tool", "list_dir"],
        &[("MIMLYS_HOLD_BEFORE_FOLLOW", &held)],
    );
    run.await_state(&env, "the command never reached the follower", || {
        held.exists()
    });
    run.interrupt();
    let status = run.exit(&env);
    assert_eq!(
        status.signal(),
        None,
        "the signal was taken as a stop signal, and did not end the process: {status:?}\n{}",
        run.stderr()
    );
    // The grant was recorded (the request had been answered), and the task waits as before.
    let shown = env.task(&id);
    assert_eq!(shown["task"]["state"], "waiting_user", "{}", run.stderr());
    assert!(
        env.events(&id).iter().any(|e| e["event"] == "grant.issued"),
        "the request was applied"
    );
}
