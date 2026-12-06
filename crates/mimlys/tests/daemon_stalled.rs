//! A task that no step runs, under a daemon (handoff 018b-8; external design §4, "A step that fails
//! answers every follower", and §19, `daemon stop`; REQ-SCHED-002, REQ-CLI-005, REQ-CLI-008).
//!
//! A task whose step fails (here: its workspace was removed under it) is `running` in the store
//! with nothing to run it: it is **stalled** until the daemon's next start. Every follower of it is
//! answered with the failure it left, `task show` and `task list` say that it is stalled, and
//! `daemon stop` lists it apart from the tasks it paused.
//!
//! Each test owns one environment (one registry, so one socket, and one data directory) and one
//! daemon, which it starts itself and stops when it ends; every command goes through
//! `run_bounded`. The workspace of a task is removed under a daemon that holds the store, which
//! Windows would refuse: the suite is Unix's.
#![cfg(unix)]

use mimlys::daemon::plat::Stream;
use mimlys::daemon::wire::{
    self, ClientHello, DaemonHello, HelloAnswer, Reply as WireReply, Request as WireRequest,
};
use mimlys_core::ids::TaskId;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod common;
use common::world::World;

/// The task's profile: it asks for the approval of `write_file`.
const PROFILE: &str = "scribe";

/// What the failed step says (`spi.rs`: the workspace store has no workspace for the task).
const FAILURE: &str = "no workspace for the task";

fn write() -> Value {
    json!({"decision": "act", "tool": "write_file",
        "arguments": {"path": "notes/out.txt", "content": "hello"}})
}

/// A decision that comes after the model has taken its time.
fn slow_read() -> Value {
    json!({"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"notes/out.txt\"}}",
           "delay_ms": 6_000})
}

struct Env {
    world: World,
    config: PathBuf,
}

impl Env {
    /// The fake backend plays `script`, one decision per step, whichever task asks.
    fn new(script: &Value) -> Self {
        Self::with(script, "")
    }

    /// As [`Env::new`], with `more` at the end of the configuration.
    fn with(script: &Value, more: &str) -> Self {
        let world = World::new();
        let script_path = world.dir.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(script).unwrap()).unwrap();
        let config = world.config(&format!(
            "[backends.default]\nkind = \"fake\"\nscript = {:?}\n[policy.profiles.{PROFILE}]\ntools = [\"write_file\", \"read_file\"]\napproval_tools = [\"write_file\"]\n{more}",
            script_path.to_string_lossy()
        ));
        Self { world, config }
    }

    /// As [`Env::two_writes_then_a_slow_request`], and a task that a restart recovers is set
    /// running again (`recovery.auto_resume`).
    fn two_writes_then_a_slow_request_auto_resuming() -> Self {
        Self::with(
            &json!([write(), write(), slow_read()]),
            "[policy.recovery]\nauto_resume = true\n",
        )
    }

    /// Two writes that wait for approval, then a model request that takes a few seconds and asks
    /// for a read: the step of an approved task is in flight, and a stop that comes meanwhile
    /// pauses the task at the end of the step.
    fn two_writes_then_a_slow_request() -> Self {
        Self::new(&json!([write(), write(), slow_read()]))
    }

    /// One write that waits for approval, then the slow request.
    fn one_write_then_a_slow_request() -> Self {
        Self::new(&json!([write(), slow_read()]))
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        self.world.run(Some(&self.config), args)
    }

    /// The command succeeded: its document.
    fn json(&self, args: &[&str]) -> Value {
        let (code, value) = self.world.json(Some(&self.config), args);
        assert_eq!(code, 0, "{args:?}: {value}");
        value
    }

    fn start(&self) {
        let (code, stdout, stderr) = self.run(&["daemon", "start"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
    }

    /// A task made under the profile, which waits for the approval of its write.
    fn waiting_task(&self, n: u32) -> String {
        let scope = self.world.dir.path().join(format!("scope{n}"));
        std::fs::create_dir_all(&scope).unwrap();
        let made = self.json(&[
            "run",
            "do it",
            "--scope",
            scope.to_str().unwrap(),
            "--profile",
            PROFILE,
        ]);
        assert_eq!(made["task"]["state"], "waiting_user", "{made}");
        made["task"]["task_id"].as_str().unwrap().to_owned()
    }

    /// The task's workspace is removed: its next step fails (it is not a rule that halts the task).
    fn remove_the_workspace(&self, id: &str) {
        std::fs::remove_dir_all(self.world.data().join("workspaces").join(id)).unwrap();
    }

    /// `task show`, as the command says it.
    fn view(&self, id: &str) -> Value {
        self.json(&["task", "show", id])
    }

    fn until_stalled(&self, id: &str) {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(60) {
            if !self.view(id)["stalled"].is_null() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("task {id} did not stall: {}", self.view(id));
    }

    fn until_state(&self, id: &str, state: &str) {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(60) {
            if self.view(id)["task"]["state"] == state {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("task {id} is not {state}: {}", self.view(id));
    }

    /// The names of the task's events, in order.
    fn events(&self, id: &str) -> Vec<String> {
        let all = self.json(&["events", id]);
        all.as_array()
            .unwrap_or_else(|| panic!("not a list: {all}"))
            .iter()
            .map(|e| e["record"]["event"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    /// The daemon's socket.
    fn socket(&self) -> PathBuf {
        std::fs::read_dir(self.world.registry.path())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.extension().is_some_and(|e| e == "sock")
                    && p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with("d-"))
            })
            .expect("the daemon's socket")
    }

    /// One request of a follower, on a connection of its own, as the client makes them.
    fn ask(&self, request: &WireRequest) -> WireReply {
        let mut stream = Stream::connect(self.socket()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let hello: DaemonHello = wire::read(&mut stream).unwrap();
        wire::write(
            &mut stream,
            &ClientHello {
                runtime_version: hello.runtime_version.clone(),
                config_hash: hello.config_hash.clone(),
                secrets: std::collections::BTreeMap::new(),
            },
        )
        .unwrap();
        let answer: HelloAnswer = wire::read(&mut stream).unwrap();
        assert!(answer.accepted, "{answer:?}");
        wire::write(&mut stream, request).unwrap();
        wire::read(&mut stream).unwrap()
    }

    /// As [`Env::run`], held to `secs`: `None` when the command did not end by then (it is killed).
    /// A command that waits in the daemon's line, behind a task no step runs, ends this way, and the
    /// test fails by its own bound, never by hanging.
    fn run_within(&self, args: &[&str], secs: u64) -> Option<(i32, String, String)> {
        use std::process::Stdio;
        let mut cmd = self.world.command(Some(&self.config), args);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let begun = Instant::now();
        loop {
            if child.try_wait().unwrap().is_some() {
                let out = child.wait_with_output().unwrap();
                return Some((
                    out.status.code().unwrap_or(-1),
                    String::from_utf8_lossy(&out.stdout).into_owned(),
                    String::from_utf8_lossy(&out.stderr).into_owned(),
                ));
            }
            if begun.elapsed() >= Duration::from_secs(secs) {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The daemon is killed at once, as a crash would end it, and the store is free again.
    fn kill_the_daemon(&self) {
        let pid = self.daemon_pid().expect("a daemon to kill");
        common::kill_pid(pid);
        let begun = Instant::now();
        while common::pid_alive(pid) || {
            mimlys_persist::lock_state(&self.world.data()) != mimlys_persist::LockState::Free
        } {
            assert!(
                begun.elapsed() < Duration::from_secs(30),
                "the killed daemon's store is not free"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn daemon_pid(&self) -> Option<u32> {
        let (_, status) = self.world.json(Some(&self.config), &["daemon", "status"]);
        status["daemon"]["pid"]
            .as_u64()
            .and_then(|p| u32::try_from(p).ok())
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let pid = self.daemon_pid();
        let _ = self.run(&["daemon", "stop"]);
        if let Some(pid) = pid {
            std::thread::sleep(Duration::from_millis(300));
            common::kill_pid(pid);
        }
    }
}

fn task_id(text: &str) -> TaskId {
    TaskId::from_uuid(uuid::Uuid::parse_str(text).unwrap())
}

/// Two tasks that wait for approval, one that cannot be stepped (its workspace is gone) and one
/// whose step is long: the first approved is stalled, the second runs. Returns (stalled, running).
/// At most one task runs at a time (LIM-X1) for a creation or a resume; `approve` is neither.
fn one_stalled_one_running(env: &Env) -> (String, String) {
    env.start();
    let stalled = env.waiting_task(1);
    let running = env.waiting_task(2);
    env.remove_the_workspace(&stalled);
    let (code, stdout, stderr) = env.run(&["approve", &stalled, "--detach"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    env.until_stalled(&stalled);
    let (code, stdout, stderr) = env.run(&["approve", &running, "--detach"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    env.until_state(&running, "running");
    (stalled, running)
}

/// Item 2, text: `daemon stop` lists the task it paused and the task it could not pause, each in its
/// place: the paused one with how to resume it, the stalled one with its failure and that the next
/// start recovers it. It returns (the stalled task does not hold the stop up), the stalled task is
/// still `running` in the store, and the next start recovers it.
#[test]
fn req_cli_005_served_daemon_stop_lists_a_paused_task_and_a_stalled_one_each_in_its_place() {
    let env = Env::two_writes_then_a_slow_request();
    let (stalled, running) = one_stalled_one_running(&env);

    let begun = Instant::now();
    let (code, stdout, stderr) = env.run(&["daemon", "stop"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        begun.elapsed() < Duration::from_secs(60),
        "the stop waited for a pause no step could take: {:?}",
        begun.elapsed()
    );
    let line_of = |id: &str| -> Vec<&str> { stdout.lines().filter(|l| l.contains(id)).collect() };
    // Each in its place: the paused task as paused, the stalled one as stalled, and neither as
    // the other.
    let paused_lines = line_of(&running);
    assert_eq!(paused_lines.len(), 1, "{stdout}");
    assert!(paused_lines[0].contains("paused task"), "{stdout}");
    assert!(
        paused_lines[0].contains(&format!("mimlys task resume {running}")),
        "{stdout}"
    );
    assert!(!paused_lines[0].contains("stalled"), "{stdout}");
    let stalled_lines = line_of(&stalled);
    assert_eq!(stalled_lines.len(), 1, "{stdout}");
    assert!(stalled_lines[0].contains("is stalled"), "{stdout}");
    assert!(stalled_lines[0].contains(FAILURE), "{stdout}");
    assert!(
        stalled_lines[0].contains("the next start recovers it"),
        "{stdout}"
    );
    assert!(!stalled_lines[0].contains("paused task"), "{stdout}");

    // The store: the paused task is paused, the stalled one is as the failed step left it.
    assert_eq!(env.view(&running)["task"]["state"], "paused");
    let view = env.view(&stalled);
    assert_eq!(view["task"]["state"], "running", "{view}");
    assert!(
        view["stalled"].is_null(),
        "with no daemon the store has nothing to add: {view}"
    );

    // The next start recovers it.
    env.start();
    let recovered = env.view(&stalled);
    assert_ne!(recovered["task"]["state"], "running", "{recovered}");
    assert!(recovered["stalled"].is_null(), "{recovered}");
}

/// Item 2, `--json`: `stalled: [{task_id, error}]` beside `paused` and `queued`, and absent when no
/// task is stalled.
#[test]
fn req_cli_005_served_daemon_stop_json_has_stalled_only_when_a_task_is() {
    // Absent when empty: a daemon that stops with nothing stalled, and one task paused.
    {
        let env = Env::one_write_then_a_slow_request();
        env.start();
        let running = env.waiting_task(1);
        let (code, stdout, stderr) = env.run(&["approve", &running, "--detach"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        env.until_state(&running, "running");
        let stopped = env.json(&["daemon", "stop"]);
        assert_eq!(stopped["daemon"]["paused"], json!([running]), "{stopped}");
        assert!(
            stopped["daemon"].get("stalled").is_none(),
            "no `stalled` when no task is: {stopped}"
        );
    }
    let env = Env::two_writes_then_a_slow_request();
    let (stalled, running) = one_stalled_one_running(&env);
    let stopped = env.json(&["daemon", "stop"]);
    assert_eq!(stopped["daemon"]["paused"], json!([running]), "{stopped}");
    assert_eq!(stopped["daemon"]["queued"], json!([]), "{stopped}");
    let list = stopped["daemon"]["stalled"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{stopped}");
    assert_eq!(list[0]["task_id"], stalled, "{stopped}");
    assert!(
        list[0]["error"].as_str().unwrap().contains(FAILURE),
        "{stopped}"
    );
    assert_eq!(
        list[0].as_object().unwrap().len(),
        2,
        "the task and its failure: {stopped}"
    );
}

/// Item 3: through a daemon, `task show` and `task list` say that a stalled task is stalled, with
/// its failure; the store's state stays `running` and nothing is written for it. A task that is
/// running with a step is not said to be stalled, and neither is one when no daemon says so.
#[test]
fn req_sched_002_task_show_and_task_list_say_that_a_task_is_stalled_through_a_daemon() {
    let env = Env::two_writes_then_a_slow_request();
    let (stalled, running) = one_stalled_one_running(&env);
    let events = env.events(&stalled);

    // `task show`: the line, the failure, and the JSON.
    let (code, text, stderr) = env.run(&["task", "show", &stalled]);
    assert_eq!(code, 0, "{stderr}");
    let line = text
        .lines()
        .find(|l| l.starts_with("stalled"))
        .unwrap_or_else(|| panic!("no stalled line: {text}"));
    assert!(line.contains(FAILURE), "{line}");
    assert!(
        line.contains("the next start of the daemon recovers it"),
        "{line}"
    );
    let view = env.view(&stalled);
    assert_eq!(view["task"]["state"], "running", "the store says running");
    assert!(
        view["stalled"]["error"].as_str().unwrap().contains(FAILURE),
        "{view}"
    );
    // The task that has a step running is not stalled.
    let other = env.view(&running);
    assert_eq!(other["task"]["state"], "running", "{other}");
    assert!(other["stalled"].is_null(), "{other}");
    let (_, other_text, _) = env.run(&["task", "show", &running]);
    assert!(!other_text.contains("stalled"), "{other_text}");

    // `task list`: the row of the stalled task says it, with the failure; the other does not.
    let list = env.json(&["task", "list"]);
    let rows = list.as_array().unwrap();
    let row = |id: &str| rows.iter().find(|r| r["task_id"] == id).unwrap();
    assert_eq!(row(&stalled)["state"], "running");
    assert!(
        row(&stalled)["stalled"]["error"]
            .as_str()
            .unwrap()
            .contains(FAILURE),
        "{list}"
    );
    assert!(row(&running).get("stalled").is_none(), "{list}");
    let (_, rows_text, _) = env.run(&["task", "list"]);
    let stalled_row = rows_text.lines().find(|l| l.contains(&stalled)).unwrap();
    assert!(stalled_row.contains("stalled: "), "{rows_text}");
    assert!(stalled_row.contains(FAILURE), "{rows_text}");
    let running_row = rows_text.lines().find(|l| l.contains(&running)).unwrap();
    assert!(!running_row.contains("stalled"), "{rows_text}");

    // Nothing is written for it: looking adds no event and changes no state.
    assert_eq!(env.events(&stalled), events);
}

/// Handoff 018b-9, item 1: `daemon status` names a stalled task, in text and in `--json`, with its
/// failure and that the next start recovers it, in the words `daemon stop` uses; the task that has
/// a step is not named; `task show` says the same failure. With no stalled task, the text has no
/// such line and `--json` has no `stalled` field.
#[test]
fn req_cli_008_served_daemon_status_names_a_stalled_task_and_has_none_to_name_otherwise() {
    // Nothing stalled: a daemon with one task running its step, and one with no task at all.
    {
        let env = Env::one_write_then_a_slow_request();
        env.start();
        let (code, text, stderr) = env.run(&["daemon", "status"]);
        assert_eq!(code, 0, "{stderr}");
        assert!(!text.contains("stalled"), "{text}");
        assert!(
            env.json(&["daemon", "status"])["daemon"]
                .get("stalled")
                .is_none()
        );
        let running = env.waiting_task(1);
        let (code, stdout, stderr) = env.run(&["approve", &running, "--detach"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        env.until_state(&running, "running");
        let (code, text, stderr) = env.run(&["daemon", "status"]);
        assert_eq!(code, 0, "{stderr}");
        assert!(text.contains(&format!("running {running}")), "{text}");
        assert!(!text.contains("stalled"), "{text}");
        let status = env.json(&["daemon", "status"]);
        assert_eq!(status["daemon"]["running_tasks"], json!([running]));
        assert!(status["daemon"].get("stalled").is_none(), "{status}");
    }

    let env = Env::two_writes_then_a_slow_request();
    let (stalled, running) = one_stalled_one_running(&env);

    // Text: one line for the stalled task, with its failure and that the next start recovers it;
    // none for the other.
    let (code, text, stderr) = env.run(&["daemon", "status"]);
    assert_eq!(code, 0, "{stderr}");
    let named: Vec<&str> = text.lines().filter(|l| l.contains("stalled")).collect();
    assert_eq!(named.len(), 1, "one line for the one stalled task: {text}");
    assert!(named[0].contains(&stalled), "{text}");
    assert!(named[0].contains(FAILURE), "{text}");
    assert!(named[0].contains("the next start recovers it"), "{text}");
    assert!(!named[0].contains(&running), "{text}");
    // The words are `daemon stop`'s.
    assert!(
        named[0].contains(&format!("task {stalled} is stalled: no step runs it (")),
        "{text}"
    );

    // `--json`: `daemon.stalled: [{task_id, error}]`, and only that task.
    let status = env.json(&["daemon", "status"]);
    let list = status["daemon"]["stalled"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{status}");
    assert_eq!(list[0]["task_id"], stalled, "{status}");
    assert_eq!(list[0].as_object().unwrap().len(), 2, "{status}");
    let error = list[0]["error"].as_str().unwrap();
    assert!(error.contains(FAILURE), "{status}");

    // `task show` and `task list` agree: the same failure, for the same task.
    let view = env.view(&stalled);
    assert_eq!(view["stalled"]["error"], error, "{view}");
    let listed = env.json(&["task", "list"]);
    let row = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["task_id"] == stalled)
        .unwrap();
    assert_eq!(row["stalled"]["error"], error, "{listed}");

    // `status` (the headline command) says the mode, and the first line of `daemon status`.
    let (code, headline, stderr) = env.run(&["status"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        headline.contains("mode: served by the daemon"),
        "{headline}"
    );
}

/// What `task show` says of a task's state: the words after `state`.
fn shown_state(env: &Env, id: &str) -> String {
    let (code, text, stderr) = env.run(&["task", "show", id]);
    assert_eq!(code, 0, "{stderr}");
    text.lines()
        .find_map(|l| l.strip_prefix("state "))
        .unwrap_or_else(|| panic!("no state line: {text}"))
        .trim()
        .to_owned()
}

/// What `restart` said of the stalled task (the lines that name it as stalled before the restart).
fn restart_lines_of<'a>(stdout: &'a str, id: &str) -> Vec<&'a str> {
    stdout
        .lines()
        .filter(|l| l.contains(id) && l.contains("stalled before the restart"))
        .collect()
}

/// Handoff 018b-10, text: `daemon restart` says what the start made of the task the stop found
/// stalled: one line, after the start's line and before the resumption of the task the stop paused,
/// in the words `task show` uses for the task's state just after. The stalled task is not resumed.
#[test]
fn req_cli_008_served_daemon_restart_says_what_the_start_made_of_a_stalled_task() {
    let env = Env::two_writes_then_a_slow_request();
    let (stalled, running) = one_stalled_one_running(&env);

    let (code, stdout, stderr) = env.run(&["daemon", "restart"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert_eq!(stderr, "", "nothing is wrong: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    let place = |needle: &str| {
        lines
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no line with {needle:?}: {stdout}"))
    };
    let stop_says = place(&format!("task {stalled} is stalled: no step runs it"));
    let started = place("started (mimlys");
    let now = place("stalled before the restart");
    let resumed = place(&format!("resumed task {running}"));
    assert!(
        stop_says < started && started < now && now < resumed,
        "the stop's line, the start's, what became of the task, the resumption: {stdout}"
    );
    // One line, for the stalled task alone, in the words of `task show`, read just after.
    let said = restart_lines_of(&stdout, &stalled);
    assert_eq!(said.len(), 1, "{stdout}");
    assert_eq!(
        stdout
            .lines()
            .filter(|l| l.contains("stalled before the restart"))
            .count(),
        1,
        "{stdout}"
    );
    let shown = shown_state(&env, &stalled);
    assert_eq!(
        said[0],
        format!("task {stalled}, stalled before the restart, is now {shown}"),
        "{stdout}"
    );
    assert!(shown.starts_with("halted: recovered"), "{shown}");
    assert_eq!(env.view(&stalled)["task"]["state"], "halted");
    // The restart resumed what the stop paused, and not the stalled task.
    assert_eq!(
        lines.iter().filter(|l| l.contains("resumed task")).count(),
        1
    );
    assert!(
        !stdout.contains(&format!("resumed task {stalled}")),
        "{stdout}"
    );
    assert!(
        !stdout.contains(&format!("task {stalled} is back in line")),
        "{stdout}"
    );
}

/// Handoff 018b-10, `--json`: `daemon.stalled: [{task_id, error, state, halt_reason}]`, the failure
/// the stop reported and the state and halt reason `task show --json` gives just after; and the
/// resumed task is the paused one alone.
#[test]
fn req_cli_008_served_daemon_restart_json_has_the_stalled_task_with_its_state() {
    let env = Env::two_writes_then_a_slow_request();
    let (stalled, running) = one_stalled_one_running(&env);

    let restarted = env.json(&["daemon", "restart"]);
    let daemon = &restarted["daemon"];
    assert_eq!(daemon["restarted"], true, "{restarted}");
    assert_eq!(daemon["resumed"], json!([running]), "{restarted}");
    let list = daemon["stalled"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{restarted}");
    let entry = &list[0];
    assert_eq!(entry["task_id"], stalled, "{restarted}");
    assert!(
        entry["error"].as_str().unwrap().contains(FAILURE),
        "{restarted}"
    );
    // The state is the record's, as `task show --json` gives it.
    let shown = env.view(&stalled);
    assert_eq!(entry["state"], shown["task"]["state"], "{restarted}");
    assert_eq!(entry["state"], "halted", "{restarted}");
    assert_eq!(
        entry["halt_reason"], shown["task"]["halt_reason"],
        "{restarted}"
    );
    assert_eq!(entry["halt_reason"], "recovered", "{restarted}");
    assert_eq!(
        entry.as_object().unwrap().len(),
        4,
        "the task, its failure, its state and its halt reason: {restarted}"
    );
}

/// Handoff 018b-10, `recovery.auto_resume = true`: the start sets the recovered task running again,
/// and the line says so, because it reads the task and does not assume that a recovery halts it. It
/// says what `task show` says just after, and the task is still not resumed by the restart.
///
/// Handoff 018b-11, item 3: the start **drives** the recovered task (item 2), and its workspace is
/// still gone, so its step fails again at once: the line says that it stalled again, with the
/// failure, as `task show` does, and never merely `running`. (The restart reads the task after the
/// start has answered and the store is open; the failing step needs no model request. That is an
/// order, not a guarantee: the line is held to what `task show` says once the stall is seen.)
#[test]
fn req_cli_008_served_daemon_restart_reads_the_state_a_recovery_under_auto_resume_leaves() {
    let env = Env::two_writes_then_a_slow_request_auto_resuming();
    let (stalled, running) = one_stalled_one_running(&env);

    let (code, stdout, stderr) = env.run(&["daemon", "restart"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let said = restart_lines_of(&stdout, &stalled);
    assert_eq!(said.len(), 1, "{stdout}");
    env.until_stalled(&stalled);
    let shown = shown_state(&env, &stalled);
    let error = env.view(&stalled)["stalled"]["error"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        said[0],
        format!(
            "task {stalled}, stalled before the restart, is now {shown}, and stalled again: no step runs it ({error}); it stays `running`, and the next start recovers it"
        ),
        "{stdout}"
    );
    // Not the state of the default: nothing in the line is written without reading the task.
    assert!(!shown.starts_with("halted"), "{shown}");
    assert_eq!(shown, "running", "{shown}");
    assert_eq!(env.view(&stalled)["task"]["state"], "running");
    // What the stop paused is the restart's to resume (it is said by name, in whichever words the
    // daemon's answer gives); the stalled task never is.
    assert!(
        stdout
            .lines()
            .any(|l| l.contains(&running) && !l.contains("stalled")),
        "{stdout}"
    );
    assert!(
        !stdout.contains(&format!("resumed task {stalled}")),
        "{stdout}"
    );
}

/// Handoff 018b-10: with nothing stalled, `daemon restart` has no such line and its `--json` no
/// `stalled` key: with no task at all, and with one that the stop paused.
#[test]
fn req_cli_008_served_daemon_restart_says_nothing_of_stalled_tasks_when_none_was() {
    {
        let env = Env::one_write_then_a_slow_request();
        env.start();
        let (code, stdout, stderr) = env.run(&["daemon", "restart"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        assert!(!stdout.contains("stalled"), "{stdout}");
        let restarted = env.json(&["daemon", "restart"]);
        assert!(restarted["daemon"].get("stalled").is_none(), "{restarted}");
    }
    let env = Env::one_write_then_a_slow_request();
    env.start();
    let running = env.waiting_task(1);
    let (code, stdout, stderr) = env.run(&["approve", &running, "--detach"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    env.until_state(&running, "running");
    let restarted = env.json(&["daemon", "restart"]);
    assert_eq!(
        restarted["daemon"]["resumed"],
        json!([running]),
        "{restarted}"
    );
    assert!(restarted["daemon"].get("stalled").is_none(), "{restarted}");
}

/// Item 1, through the daemon: **every follower of a task whose step failed is answered with the
/// failure, whichever asks first, and one that attaches later too.** The first is a command that
/// follows the task, as it always was; the others speak the daemon's protocol (`failure`, `attach`),
/// as a command's follower does, each on a connection of its own. Before 018b-8 the first took the
/// failure, and the second was never answered. The daemon did not step the task again for the
/// third: the task is still stalled, and `stop` still does not wait for it.
#[test]
fn req_sched_002_every_follower_of_a_stalled_task_is_answered_through_the_daemon() {
    let env = Env::two_writes_then_a_slow_request();
    env.start();
    let id = env.waiting_task(1);
    env.remove_the_workspace(&id);
    // The first follower: the command that approves it follows it, and is answered.
    let (code, stdout, stderr) = env.run(&["--json", "approve", &id]);
    assert_ne!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains(FAILURE), "{stdout}");

    let failure = |env: &Env| match env.ask(&WireRequest::Failure {
        task_id: task_id(&id),
    }) {
        WireReply::Failure { error } => error,
        other => panic!("not an answer to failure: {other:?}"),
    };
    // Two more that wait and ask: both are answered with the same failure.
    let second = failure(&env).expect("the second follower is answered, not left waiting");
    let third = failure(&env).expect("and the next one");
    assert_eq!(second, third);
    assert!(second.to_string().contains(FAILURE), "{second}");
    // One that attaches later: answered with the kept failure.
    let WireReply::Attached = env.ask(&WireRequest::Attach {
        task_id: task_id(&id),
    }) else {
        panic!("not attached")
    };
    assert_eq!(failure(&env), Some(second.clone()));
    // The task is still stalled, with that failure: a status says it, and the store says running.
    let WireReply::Status { status } = env.ask(&WireRequest::Status) else {
        panic!("not a status")
    };
    assert_eq!(status.stalled.len(), 1, "{status:?}");
    assert_eq!(status.stalled[0].task_id, id);
    assert_eq!(status.stalled[0].error, second.to_string());
    assert_eq!(env.view(&id)["task"]["state"], "running");
}

/// How long a command that must not wait in line is given (handoff 018b-11). It is far longer than
/// a step of the fake backend, and a command that waits for a stalled task would wait for ever.
const NOT_IN_LINE_SECS: u64 = 40;

/// A stalled task, and nothing else: `waiting_task(1)` approved after its workspace was removed.
fn one_stalled(env: &Env) -> String {
    env.start();
    let stalled = env.waiting_task(1);
    env.remove_the_workspace(&stalled);
    let (code, stdout, stderr) = env.run(&["approve", &stalled, "--detach"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    env.until_stalled(&stalled);
    stalled
}

/// Handoff 018b-11, item 1 (REQ-SCHED-001, LIM-X1): **a stalled task holds no place.** With one
/// stalled, `mimlys run` of another task runs its step and ends: it is not queued behind the task no
/// step runs. Held to its own bound, so that the unfixed daemon fails the test and does not hang it.
#[test]
fn req_sched_001_a_stalled_task_holds_no_place_for_a_run() {
    let env = Env::new(&json!([write(), write()]));
    let stalled = one_stalled(&env);

    let scope = env.world.dir.path().join("scope9");
    std::fs::create_dir_all(&scope).unwrap();
    let (code, stdout, stderr) = env
        .run_within(
            &[
                "--json",
                "run",
                "another",
                "--scope",
                scope.to_str().unwrap(),
                "--profile",
                PROFILE,
            ],
            NOT_IN_LINE_SECS,
        )
        .unwrap_or_else(|| {
            panic!(
                "`run` waited in line behind the stalled task {stalled}: {}",
                env.json(&["daemon", "status"])
            )
        });
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let made: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(
        made["task"]["state"], "waiting_user",
        "its step ran: {made}"
    );
    assert!(!stdout.contains("queued"), "{stdout}");
    // It ran a step: the model's decision reached its approval card.
    assert!(made["pending_approval"].is_object(), "{made}");
    // The stalled task is still stalled, still `running` in the store.
    let view = env.view(&stalled);
    assert_eq!(view["task"]["state"], "running", "{view}");
    assert!(view["stalled"]["error"].is_string(), "{view}");
    let status = env.json(&["daemon", "status"]);
    assert_eq!(status["daemon"]["running_tasks"], json!([]), "{status}");
    assert_eq!(status["daemon"]["queued"], json!([]), "{status}");
}

/// Handoff 018b-11, item 1: the same for `task resume` of a paused task. The paused task is one the
/// daemon ran a step of and paused at its boundary.
#[test]
fn req_sched_001_a_stalled_task_holds_no_place_for_a_resume() {
    // The stalled task's write; the paused task's write; the slow request of the paused task's first
    // step; and the decision of its step after the resume.
    let env = Env::new(&json!([write(), write(), slow_read(), write()]));
    env.start();
    let stalled = env.waiting_task(1);
    let paused = env.waiting_task(2);
    env.remove_the_workspace(&stalled);
    let (code, stdout, stderr) = env.run(&["approve", &stalled, "--detach"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    env.until_stalled(&stalled);
    let (code, stdout, stderr) = env.run(&["approve", &paused, "--detach"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    env.until_state(&paused, "running");
    let (code, stdout, stderr) = env.run(&["task", "pause", &paused]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    env.until_state(&paused, "paused");

    let (code, stdout, stderr) = env
        .run_within(&["--json", "task", "resume", &paused], NOT_IN_LINE_SECS)
        .unwrap_or_else(|| {
            panic!(
                "`task resume` waited in line behind the stalled task {stalled}: {}",
                env.json(&["daemon", "status"])
            )
        });
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(!stdout.contains("queued"), "{stdout}");
    assert_eq!(env.view(&paused)["task"]["state"], "waiting_user");
    assert_eq!(env.view(&stalled)["task"]["state"], "running");
}

/// Handoff 018b-11, item 1: `daemon status` shows the stalled task as stalled and the task that has
/// a step as running, each once and apart. (Before, the stalled one was counted among the running.)
#[test]
fn req_sched_001_daemon_status_shows_a_stalled_task_as_stalled_and_the_other_as_running() {
    let env = Env::two_writes_then_a_slow_request();
    let (stalled, running) = one_stalled_one_running(&env);

    let status = env.json(&["daemon", "status"]);
    assert_eq!(
        status["daemon"]["running_tasks"],
        json!([running]),
        "{status}"
    );
    let list = status["daemon"]["stalled"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{status}");
    assert_eq!(list[0]["task_id"], stalled, "{status}");
    let (code, text, stderr) = env.run(&["daemon", "status"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(text.contains("tasks: 1 running, 0 queued"), "{text}");
    assert!(text.contains(&format!("running {running}")), "{text}");
    assert!(!text.contains(&format!("running {stalled}")), "{text}");
    assert!(
        text.contains(&format!("task {stalled} is stalled")),
        "{text}"
    );
    // The store's own word is not changed by it: `task list` still says `running` of both.
    let listed = env.json(&["task", "list"]);
    for id in [&stalled, &running] {
        let row = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|r| &r["task_id"] == id)
            .unwrap();
        assert_eq!(row["state"], "running", "{listed}");
    }
}

/// Handoff 018b-11, item 2 (`recovery.auto_resume`): **a daemon drives a task its start's recovery
/// set running,** with no command naming it. A daemon is killed while a step of a task runs; the next
/// start recovers the task `running`, and its next step runs: it reaches its approval card. The
/// unfixed daemon left it `running`, with no step, for its whole life.
#[test]
fn req_sched_001_a_daemon_drives_a_task_its_start_recovered_under_auto_resume() {
    let env = Env::with(
        &json!([write(), slow_read(), write()]),
        "[policy.recovery]\nauto_resume = true\n",
    );
    env.start();
    let id = env.waiting_task(1);
    let (code, stdout, stderr) = env.run(&["approve", &id, "--detach"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    env.until_state(&id, "running");
    env.kill_the_daemon();
    env.start();

    // No command names the task from here: its step runs, and the model's next decision (the
    // script starts again in the new process) reaches the approval it asks for.
    env.until_state(&id, "waiting_user");
    let view = env.view(&id);
    assert!(view["pending_approval"].is_object(), "{view}");
    assert!(view["stalled"].is_null(), "{view}");
    assert!(
        env.events(&id).iter().any(|e| e == "task.recovered"),
        "{:?}",
        env.events(&id)
    );
    let status = env.json(&["daemon", "status"]);
    assert_eq!(status["daemon"]["running_tasks"], json!([]), "{status}");
    assert_eq!(status["daemon"]["queued"], json!([]), "{status}");
    assert!(status["daemon"].get("stalled").is_none(), "{status}");
}

/// Handoff 018b-11, item 2: with nothing to recover, no task is driven; and a task that waits for
/// its user is left exactly as it was.
#[test]
fn req_sched_001_a_start_with_nothing_to_recover_drives_no_task() {
    let env = Env::with(
        &json!([write(), write()]),
        "[policy.recovery]\nauto_resume = true\n",
    );
    env.start();
    let id = env.waiting_task(1);
    let before = env.events(&id);
    env.kill_the_daemon();
    env.start();
    let status = env.json(&["daemon", "status"]);
    assert_eq!(status["daemon"]["running_tasks"], json!([]), "{status}");
    assert_eq!(status["daemon"]["queued"], json!([]), "{status}");
    // Nothing runs later either: the task is as it was, and no event was added to it.
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(env.view(&id)["task"]["state"], "waiting_user");
    assert_eq!(env.events(&id), before);
}

/// Handoff 018b-11, item 2: **each takes the place or waits in line, and a task whose step fails
/// stalls and the line goes on.** A stalled task and a running one are both `running` when the daemon
/// is killed; the start recovers both and drives both. The stalled one's workspace is still gone, so
/// its step fails again and it stalls again; the other reaches its approval card, whichever of them
/// the recovery found first.
#[test]
fn req_sched_001_two_recovered_tasks_are_driven_and_a_stall_does_not_hold_the_line() {
    let env = Env::with(
        &json!([write(), write(), slow_read()]),
        "[policy.recovery]\nauto_resume = true\n",
    );
    let (stalled, running) = one_stalled_one_running(&env);
    env.kill_the_daemon();
    env.start();

    env.until_state(&running, "waiting_user");
    env.until_stalled(&stalled);
    let status = env.json(&["daemon", "status"]);
    assert_eq!(status["daemon"]["running_tasks"], json!([]), "{status}");
    assert_eq!(status["daemon"]["queued"], json!([]), "{status}");
    let list = status["daemon"]["stalled"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{status}");
    assert_eq!(list[0]["task_id"], stalled, "{status}");
    assert!(env.view(&running)["pending_approval"].is_object());
}

/// Handoff 018b-11, item 3, `--json`: the entry of a task that the start drove and that stalled again
/// carries `stalled_again: {error}` beside `state`, the shape of `task show --json`'s `stalled`; the
/// entry of one that did not has none (the default configuration halts it).
#[test]
fn req_cli_008_served_daemon_restart_json_says_a_task_stalled_again_and_only_then() {
    let env = Env::two_writes_then_a_slow_request_auto_resuming();
    let (stalled, running) = one_stalled_one_running(&env);
    let restarted = env.json(&["daemon", "restart"]);
    let list = restarted["daemon"]["stalled"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{restarted}");
    let entry = &list[0];
    assert_eq!(entry["task_id"], stalled, "{restarted}");
    assert_eq!(entry["state"], "running", "{restarted}");
    env.until_stalled(&stalled);
    let shown = env.view(&stalled);
    assert_eq!(entry["stalled_again"], shown["stalled"], "{restarted}");
    assert!(
        entry["stalled_again"]["error"]
            .as_str()
            .unwrap()
            .contains(FAILURE),
        "{restarted}"
    );
    assert!(entry.get("halt_reason").is_none(), "{restarted}");
    assert_eq!(
        restarted["daemon"]["resumed"],
        json!([running]),
        "{restarted}"
    );

    // The default configuration: the recovery halts it, and nothing stalled again.
    let env = Env::two_writes_then_a_slow_request();
    let (stalled, _) = one_stalled_one_running(&env);
    let restarted = env.json(&["daemon", "restart"]);
    let entry = &restarted["daemon"]["stalled"][0];
    assert_eq!(entry["task_id"], stalled, "{restarted}");
    assert_eq!(entry["state"], "halted", "{restarted}");
    assert!(entry.get("stalled_again").is_none(), "{restarted}");
}
