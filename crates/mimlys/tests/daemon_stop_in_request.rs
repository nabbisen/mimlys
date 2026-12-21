//! The stop signal while a request is in flight, for every command that sends a request that
//! changes the store (REQ-CLI-005; external design §19.2, §18; handoff 019b, items 1 to 5), run
//! **embedded and served**: the first signal says its line and the command goes on; the second
//! leaves within LIM-O1, with exit code 1, and under `--json` writes the `interrupted` document,
//! whose `detail.request` is **the id the request went under** (an event of the store carries the
//! same `request_id` when the request took effect).
//!
//! The request is held by a debug-only seam, `MIMLYS_HOLD_REQUEST` (`crates/mimlys/src/follow.rs`,
//! `hold_request`), at the one place both modes handle a request (`InProcess::send`, which the
//! daemon uses too): `arm-<request name>` in the seam's directory holds that request once, after
//! it took effect, until `release` is there; `held-<request name>` says that it is held. The seam
//! is compiled out of a release build. Unix only: a signal to a process is not portable (the
//! `Signals` code that Windows runs behind `ctrl_c` and `ctrl_close` is the same, and its unit
//! tests run there).
//!
//! The file's name starts with `daemon_`: the suite starts its own daemon for the served half, so
//! the served run (`MIMLYS_TEST_SERVED`) leaves it as it is.

#![cfg(unix)]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;
use common::run_bounded;

fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    done()
}

fn write_file() -> Value {
    json!({"decision": "act", "tool": "write_file", "arguments": {"path": "notes/out.txt", "content": "hello"}})
}

fn ask() -> Value {
    json!({"decision": "ask_user", "question": "Which branch?"})
}

fn complete() -> Value {
    json!({"decision": "complete", "summary": "done"})
}

/// One environment: a data directory, a registry (so one daemon), the seam's directory.
struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
    hold: tempfile::TempDir,
    served: bool,
}

impl Env {
    fn new(script: &[Value], served: bool) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        let script_path = data.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(script).unwrap()).unwrap();
        std::fs::write(
            &config,
            format!(
                r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[policy.profiles.workspace]
tools = ["read_file", "write_file", "list_dir"]
approval_tools = ["write_file"]
"#,
                data = data.path().join("data").to_string_lossy(),
                script = script_path.to_string_lossy(),
            ),
        )
        .unwrap();
        let env = Self {
            registry: common::Registry::new(),
            data,
            config,
            hold: tempfile::tempdir().unwrap(),
            served,
        };
        if served {
            let out = env.run(&["daemon", "start"]);
            assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
        }
        env
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            .env("MIMLYS_HOLD_REQUEST", self.hold.path())
            .stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str]) -> common::Bounded {
        run_bounded(&mut self.command(args), self.data.path())
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = self.run(&all);
        let value = serde_json::from_str(out.stdout.trim()).unwrap_or_else(|e| {
            panic!(
                "not JSON ({e}): {}\n{}\n(args: {all:?})",
                out.stdout, out.stderr
            )
        });
        (out.code(), value)
    }

    fn scope(&self) -> String {
        let dir = self.data.path().join("scope");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
        dir.to_string_lossy().into_owned()
    }

    /// A task made by `run` (it stops where the script leaves it: at an approval, a question or
    /// its end, as there is no terminal); its id.
    fn run_task(&self) -> String {
        let scope = self.scope();
        let (code, value) = self.json(&["run", "goal", "--scope", &scope]);
        assert_eq!(code, 0, "{value}");
        value["task"]["task_id"].as_str().unwrap().to_owned()
    }

    /// A task made held (`task new --hold`); its id.
    fn held_task(&self) -> String {
        let scope = self.scope();
        let (code, value) = self.json(&["task", "new", "goal", "--hold", "--scope", &scope]);
        assert_eq!(code, 0, "{value}");
        value["task"]["task_id"]
            .as_str()
            .unwrap_or_else(|| panic!("{value}"))
            .to_owned()
    }

    /// Arms the seam for the request `name`: held once, after it took effect.
    fn arm(&self, name: &str) {
        std::fs::write(self.hold.path().join(format!("arm-{name}")), "after").unwrap();
    }

    fn held(&self, name: &str) -> bool {
        self.hold.path().join(format!("held-{name}")).exists()
    }

    fn release(&self) {
        std::fs::write(self.hold.path().join("release"), b"go").unwrap();
    }

    /// The `request_id`s of the events of every task, as `events` says them.
    fn request_ids(&self) -> Vec<String> {
        let (_, events) = self.json(&["events"]);
        events
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["record"]["request_id"].as_str().map(str::to_owned))
            .collect()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        self.release();
        if self.served {
            let _ = self.run(&["daemon", "stop"]);
        }
    }
}

/// A command run in the background, its streams in files.
struct Running {
    child: Child,
    out: PathBuf,
    err: PathBuf,
}

impl Running {
    fn start(env: &Env, args: &[&str]) -> Self {
        Self::start_with(env, args, &[])
    }

    fn start_with(env: &Env, args: &[&str], more_env: &[(&str, &Path)]) -> Self {
        let out = env.data.path().join("signalled.stdout");
        let err = env.data.path().join("signalled.stderr");
        let mut command = env.command(args);
        for (key, value) in more_env {
            command.env(key, value);
        }
        let child = command
            .stdout(std::fs::File::create(&out).unwrap())
            .stderr(std::fs::File::create(&err).unwrap())
            .spawn()
            .unwrap();
        Self { child, out, err }
    }

    fn stderr(&self) -> String {
        std::fs::read_to_string(&self.err).unwrap_or_default()
    }

    fn stdout(&self) -> String {
        std::fs::read_to_string(&self.out).unwrap_or_default()
    }

    fn interrupt(&self) {
        let _ = Command::new("kill")
            .args(["-INT", &self.child.id().to_string()])
            .status();
    }

    fn give_up(&mut self, what: &str) -> ! {
        let report = format!(
            "{what}\n--- stdout ---\n{}\n--- stderr ---\n{}",
            self.stdout(),
            self.stderr()
        );
        let _ = self.child.kill();
        let _ = self.child.wait();
        panic!("{report}");
    }

    fn exited(&mut self) -> Option<std::process::ExitStatus> {
        self.child.try_wait().unwrap()
    }

    /// Waits for the exit, bounded.
    fn exit(&mut self, limit: Duration) -> Option<std::process::ExitStatus> {
        let mut status = None;
        wait_for(limit, || {
            status = self.exited();
            status.is_some()
        });
        status
    }
}

/// How a command's request goes: the setup it needs, its arguments, the request's name and the
/// first line its first signal says.
struct Case {
    /// The test's name for the command.
    name: &'static str,
    /// The decisions the fake model plays.
    script: Vec<Value>,
    /// The request's name (`Request::name`).
    request: &'static str,
    /// What the command's first signal says.
    first: String,
    /// Whether the request is the one that creates a task (its leaving line is the creation's).
    creation: bool,
    /// Whether the command can be served (`demo` makes a world of its own, which it removes).
    served: bool,
    /// Whether the request writes an event, which carries its id (a pause of a task that waits
    /// for the person writes none: it is answered as it was).
    effect: bool,
    /// Makes what the command needs and returns its arguments.
    setup: fn(&Env) -> Vec<String>,
}

fn s(text: &str) -> String {
    text.to_owned()
}

fn cases() -> Vec<Case> {
    use mimlys::messages::{
        SIGNAL_REQUEST_BEING_HANDLED as OTHER, SIGNAL_REQUEST_BEING_HANDLED_ALONE as ALONE,
        SIGNAL_TASK_BEING_CREATED as CREATING,
    };
    vec![
        Case {
            name: "run",
            script: vec![complete()],
            request: "create_task",
            first: s(CREATING),
            creation: true,
            served: true,
            effect: true,
            setup: |env| vec![s("run"), s("goal"), s("--scope"), env.scope()],
        },
        Case {
            name: "task new",
            script: vec![complete()],
            request: "create_task",
            first: s(CREATING),
            creation: true,
            served: true,
            effect: true,
            setup: |env| vec![s("task"), s("new"), s("goal"), s("--scope"), env.scope()],
        },
        Case {
            name: "demo",
            script: vec![],
            request: "create_task",
            first: s(CREATING),
            creation: true,
            served: false,
            effect: false,
            setup: |_| vec![s("demo"), s("--yes")],
        },
        Case {
            name: "task resume",
            script: vec![complete()],
            request: "resume_task",
            first: s(OTHER),
            creation: false,
            served: true,
            effect: true,
            setup: |env| vec![s("task"), s("resume"), env.held_task()],
        },
        Case {
            name: "approve",
            script: vec![write_file(), complete()],
            request: "approve_action",
            first: s(OTHER),
            creation: false,
            served: true,
            effect: true,
            setup: |env| vec![s("approve"), env.run_task()],
        },
        Case {
            name: "reject",
            script: vec![write_file(), complete()],
            request: "reject_action",
            first: s(OTHER),
            creation: false,
            served: true,
            effect: true,
            setup: |env| vec![s("reject"), env.run_task()],
        },
        Case {
            name: "answer",
            script: vec![ask(), complete()],
            request: "answer_question",
            first: s(OTHER),
            creation: false,
            served: true,
            effect: true,
            setup: |env| vec![s("answer"), env.run_task(), s("main")],
        },
        Case {
            name: "grant",
            script: vec![complete()],
            request: "grant_capability",
            // `--json`: no task is followed, so the line is the request's alone.
            first: s(ALONE),
            creation: false,
            served: true,
            effect: true,
            setup: |env| vec![s("grant"), env.held_task(), s("tool"), s("list_dir")],
        },
        Case {
            name: "revoke",
            script: vec![complete()],
            request: "revoke_capability",
            first: s(ALONE),
            creation: false,
            served: true,
            effect: true,
            setup: |env| {
                let task = env.held_task();
                let (code, granted) = env.json(&["grant", &task, "tool", "list_dir"]);
                assert_eq!(code, 0, "{granted}");
                let grant = granted["grant_id"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{granted}"))
                    .to_owned();
                vec![s("revoke"), task, grant]
            },
        },
        Case {
            name: "task pause",
            script: vec![ask(), complete()],
            request: "pause_task",
            first: s(ALONE),
            creation: false,
            served: true,
            effect: false,
            setup: |env| vec![s("task"), s("pause"), env.run_task()],
        },
        Case {
            name: "task cancel",
            script: vec![complete()],
            request: "cancel_task",
            first: s(ALONE),
            creation: false,
            served: true,
            effect: true,
            setup: |env| vec![s("task"), s("cancel"), env.held_task()],
        },
        Case {
            name: "task delete",
            script: vec![complete()],
            request: "delete_task",
            first: s(ALONE),
            creation: false,
            served: true,
            effect: true,
            setup: |env| {
                let task = env.held_task();
                let (code, value) = env.json(&["task", "cancel", &task]);
                assert_eq!(code, 0, "{value}");
                vec![s("task"), s("delete"), task, s("--yes")]
            },
        },
        Case {
            name: "task prune",
            script: vec![complete()],
            request: "delete_task",
            // Its own line (handoff 019b-2): the deletion finishes and no other is sent.
            first: s(mimlys::messages::SIGNAL_PRUNE_STOPS),
            creation: false,
            served: true,
            effect: true,
            setup: |env| {
                let task = env.held_task();
                let (code, value) = env.json(&["task", "cancel", &task]);
                assert_eq!(code, 0, "{value}");
                vec![s("task"), s("prune"), s("--yes")]
            },
        },
        Case {
            name: "promote",
            script: vec![write_file(), complete()],
            request: "promote_workspace",
            first: s(ALONE),
            creation: false,
            served: true,
            effect: true,
            setup: |env| {
                let task = env.run_task();
                let (code, value) = env.json(&["approve", &task]);
                assert_eq!(code, 0, "{value}");
                vec![s("promote"), task, s("--yes")]
            },
        },
        Case {
            name: "rollback",
            script: vec![write_file(), complete()],
            request: "rollback_workspace",
            first: s(ALONE),
            creation: false,
            served: true,
            effect: true,
            setup: |env| {
                let task = env.run_task();
                let (code, value) = env.json(&["approve", &task]);
                assert_eq!(code, 0, "{value}");
                vec![s("rollback"), task]
            },
        },
    ]
}

/// What a case shows, for one mode: the first signal says its line and the command goes on; the
/// second leaves with 1 within LIM-O1, and `--json` has the document of the id the request went
/// under, which an event of the store carries (the request took effect: it was held after).
fn signal_twice(case: &Case, served: bool) {
    let env = Env::new(&case.script, served);
    let args = (case.setup)(&env);
    let mut all = vec!["--json".to_owned()];
    all.extend(args);
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    env.arm(case.request);
    let mut run = Running::start(&env, &all);
    if !wait_for(Duration::from_secs(120), || env.held(case.request)) {
        run.give_up(&format!("{}: the request was never held", case.name));
    }
    run.interrupt();
    if !wait_for(Duration::from_secs(60), || {
        run.stderr().contains(case.first.as_str())
    }) {
        run.give_up(&format!(
            "{}: the first signal did not say `{}`",
            case.name, case.first
        ));
    }
    assert!(
        run.exited().is_none(),
        "{}: the first signal went on, it did not leave\n{}",
        case.name,
        run.stderr()
    );
    let second = Instant::now();
    run.interrupt();
    let Some(status) = run.exit(Duration::from_secs(60)) else {
        run.give_up(&format!("{}: the second signal did not leave", case.name));
    };
    let took = second.elapsed();
    assert!(
        took < Duration::from_millis(mimlys_core::limits::LIM_O1_STOP_MS as u64),
        "{}: the second signal left after {took:?}",
        case.name
    );
    assert_eq!(status.code(), Some(1), "{}\n{}", case.name, run.stderr());
    let leaving = if case.creation {
        mimlys::messages::signal_leaving_creation(served)
    } else {
        mimlys::messages::signal_leaving_request(served)
    };
    let stderr = run.stderr();
    assert!(stderr.contains(&leaving), "{}: {stderr}", case.name);
    let document: Value = serde_json::from_str(run.stdout().trim())
        .unwrap_or_else(|e| panic!("{}: not JSON ({e}): {}", case.name, run.stdout()));
    assert_eq!(document["error"]["kind"], "interrupted", "{document}");
    assert_eq!(document["error"]["message"], leaving, "{document}");
    let request = document["error"]["detail"]["request"]
        .as_str()
        .unwrap_or_else(|| panic!("{}: no request id: {document}", case.name))
        .to_owned();
    assert_eq!(document.as_object().unwrap().len(), 1, "{document}");
    // The id is the real one: the request took effect (it was held after), and its events carry
    // it. Served, the daemon goes on with the request once it is released. (`demo` makes a world
    // of its own and removes it: its id is judged by the unit tests of the window.)
    env.release();
    if !case.effect {
        return;
    }
    assert!(
        wait_for(Duration::from_secs(60), || env
            .request_ids()
            .contains(&request)),
        "{}: no event carries the request id {request}: {:?}",
        case.name,
        env.request_ids()
    );
}

/// REQ-CLI-005 (handoff 019b, items 1 to 3), embedded: **every command that sends a request that
/// changes the store listens while it is in flight**, and the second signal's document names the
/// request's real id.
#[test]
fn req_cli_005_every_command_listens_while_its_request_is_in_flight_embedded() {
    for case in cases() {
        signal_twice(&case, false);
    }
}

/// REQ-CLI-005 (handoff 019b, items 1 to 3), served: as above, the request in the daemon.
#[test]
fn req_cli_005_every_command_listens_while_its_request_is_in_flight_served() {
    for case in cases().iter().filter(|c| c.served) {
        signal_twice(case, true);
    }
}

/// How many events named `name` the store holds, as a second process reads it (read-only); 0
/// while the store does not exist yet.
fn count_events(env: &Env, name: &str) -> usize {
    rusqlite::Connection::open_with_flags(
        env.data.path().join("data/mimlys.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .and_then(|conn| {
        conn.query_row("select count(*) from events where name = ?1", [name], |r| {
            r.get::<_, i64>(0)
        })
    })
    .map_or(0, |n| usize::try_from(n).unwrap_or(0))
}

fn read(path: &str) -> Value {
    json!({"decision": "act", "tool": "read_file", "arguments": {"path": path}})
}

fn state_of(env: &Env, id: &str) -> String {
    let (_, tasks) = env.json(&["task", "list"]);
    tasks
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["task_id"] == id)
        .map(|t| t["state"].as_str().unwrap().to_owned())
        .unwrap_or_default()
}

/// The id of the one task of the environment, as `task list` says it.
fn only_task(env: &Env) -> String {
    let (_, tasks) = env.json(&["task", "list"]);
    tasks.as_array().unwrap()[0]["task_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A first signal that comes **between two steps**, with no step in flight, says that the task
/// pauses now (`Reply::Task`: the pause was applied), and the task is `paused`.
fn pauses_now(served: bool) {
    let env = Env::new(
        &[read("src/lib.rs"), read("src/lib.rs"), complete()],
        served,
    );
    let scope = env.scope();
    std::fs::write(env.hold.path().join("arm-between_steps"), "before").unwrap();
    let mut run = Running::start(&env, &["--json", "run", "goal", "--scope", &scope]);
    if !wait_for(Duration::from_secs(120), || env.held("between_steps")) {
        run.give_up("the driver never stopped between two steps");
    }
    run.interrupt();
    if !wait_for(Duration::from_secs(60), || {
        run.stderr()
            .contains("stop signal: the task pauses now: no step was in flight")
    }) {
        run.give_up("the first signal did not say that the task pauses now");
    }
    assert!(
        !run.stderr().contains(mimlys::messages::SIGNAL_PAUSING),
        "{}",
        run.stderr()
    );
    env.release();
    if run.exit(Duration::from_secs(120)).is_none() {
        run.give_up("the command did not end");
    }
    assert_eq!(state_of(&env, &only_task(&env)), "paused");
}

/// REQ-CLI-005 (handoff 019b, item 5; external design §19.2), embedded: no step in flight at the
/// first signal, the line says that the task pauses now.
#[test]
fn req_cli_005_the_first_signal_between_two_steps_says_the_task_pauses_now_embedded() {
    pauses_now(false);
}

/// As above, served: the daemon's answer crosses the wire as it is.
#[test]
fn req_cli_005_the_first_signal_between_two_steps_says_the_task_pauses_now_served() {
    pauses_now(true);
}

/// A first signal while a step is in flight says what it always said: the pause is taken when
/// the step has finished (`Reply::Noted`), and the task is `paused` then.
fn pauses_when_the_step_has_finished(served: bool) {
    let slow =
        json!({"raw": serde_json::to_string(&read("src/lib.rs")).unwrap(), "delay_ms": 5000});
    let env = Env::new(&[slow, read("src/lib.rs"), complete()], served);
    let scope = env.scope();
    let mut run = Running::start(&env, &["--json", "run", "goal", "--scope", &scope]);
    if !wait_for(Duration::from_secs(120), || {
        count_events(&env, "step.started") >= 1
    }) {
        run.give_up("the step never started");
    }
    run.interrupt();
    if !wait_for(Duration::from_secs(60), || {
        run.stderr().contains(mimlys::messages::SIGNAL_PAUSING)
    }) {
        run.give_up("the first signal did not say that the task pauses when the step has finished");
    }
    assert!(
        !run.stderr().contains("the task pauses now"),
        "{}",
        run.stderr()
    );
    if run.exit(Duration::from_secs(120)).is_none() {
        run.give_up("the command did not end");
    }
    assert_eq!(state_of(&env, &only_task(&env)), "paused");
}

/// REQ-CLI-005 (item 5), embedded: a step in flight, today's line.
#[test]
fn req_cli_005_the_first_signal_with_a_step_in_flight_says_the_task_pauses_at_its_end_embedded() {
    pauses_when_the_step_has_finished(false);
}

/// As above, served.
#[test]
fn req_cli_005_the_first_signal_with_a_step_in_flight_says_the_task_pauses_at_its_end_served() {
    pauses_when_the_step_has_finished(true);
}

/// A first signal that came **just before the request** is said when its window opens, and is the
/// first; the command goes on (item 4).
fn signal_before_the_request(served: bool) {
    let env = Env::new(&[write_file(), complete()], served);
    let task = env.run_task();
    let marker = env.data.path().join("before-request");
    let mut run = Running::start_with(
        &env,
        &["--json", "approve", &task],
        &[("MIMLYS_HOLD_BEFORE_REQUEST", &marker)],
    );
    if !wait_for(Duration::from_secs(120), || marker.exists()) {
        run.give_up("the command never reached its request");
    }
    run.interrupt();
    let first = mimlys::messages::SIGNAL_REQUEST_BEING_HANDLED;
    if !wait_for(Duration::from_secs(60), || run.stderr().contains(first)) {
        run.give_up("the signal that came before the request was not said when it was sent");
    }
    if run.exit(Duration::from_secs(120)).is_none() {
        run.give_up("the command did not end");
    }
    assert!(
        !run.stdout().contains("interrupted"),
        "the first signal does not leave: {}",
        run.stdout()
    );
}

/// REQ-CLI-005 (handoff 019b, item 4), embedded.
#[test]
fn req_cli_005_a_signal_just_before_the_request_is_said_when_it_is_sent_embedded() {
    signal_before_the_request(false);
}

/// REQ-CLI-005 (handoff 019b, item 4), served.
#[test]
fn req_cli_005_a_signal_just_before_the_request_is_said_when_it_is_sent_served() {
    signal_before_the_request(true);
}

/// Three tasks to delete, in the order `task prune` deletes them: they are cancelled, so terminal.
fn three_tasks_to_prune(env: &Env) -> Vec<String> {
    (0..3)
        .map(|_| {
            let task = env.held_task();
            let (code, value) = env.json(&["task", "cancel", &task]);
            assert_eq!(code, 0, "{value}");
            task
        })
        .collect()
}

/// The tasks a `task prune` (not confirmed, so it deletes nothing) still lists.
fn still_to_prune(env: &Env) -> Vec<String> {
    let (code, value) = env.json(&["task", "prune"]);
    assert_eq!(code, 0, "{value}");
    let mut ids: Vec<String> = value["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["task_id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// REQ-CLI-005, REQ-WS-014 (handoff 019b-2, item 1; external design §19.2, §18): **the first stop
/// signal ends `task prune` after the deletion in flight.** Three tasks, the first deletion held
/// after it took effect: the first signal says the prune's line, **once**, and the command goes on;
/// the deletion finishes, and no other is sent. The report has the one task deleted and the other
/// two `untouched`; the exit code is 1 and the error is `interrupted` with **no** `detail.request`.
/// Both tasks that were not reached are still there to prune.
fn prune_stops_at_the_first_signal(served: bool, json: bool) {
    let env = Env::new(&[complete()], served);
    let tasks = three_tasks_to_prune(&env);
    env.arm("delete_task");
    let mut args = vec!["task", "prune", "--yes"];
    if json {
        args.insert(0, "--json");
    }
    let mut run = Running::start(&env, &args);
    if !wait_for(Duration::from_secs(120), || env.held("delete_task")) {
        run.give_up("the first deletion was never held");
    }
    let first = mimlys::messages::SIGNAL_PRUNE_STOPS;
    run.interrupt();
    if !wait_for(Duration::from_secs(60), || run.stderr().contains(first)) {
        run.give_up("the first signal did not say that the prune stops");
    }
    assert!(
        run.exited().is_none(),
        "the first signal went on: the deletion in flight finishes\n{}",
        run.stderr()
    );
    env.release();
    let Some(status) = run.exit(Duration::from_secs(120)) else {
        run.give_up("the prune did not end");
    };
    assert_eq!(status.code(), Some(1), "{}", run.stderr());
    let stderr = run.stderr();
    assert_eq!(
        stderr.matches(first).count(),
        1,
        "the first line is said once for the whole prune: {stderr}"
    );
    assert!(
        !stderr.contains(mimlys::messages::signal_leaving_request(served).as_str()),
        "the first signal does not leave: {stderr}"
    );
    // What was deleted, and what was not touched, whichever form the command writes.
    let still = still_to_prune(&env);
    assert_eq!(still.len(), 2, "two tasks were not reached: {still:?}");
    let mut deleted: Vec<String> = tasks
        .iter()
        .filter(|t| !still.contains(t))
        .cloned()
        .collect();
    assert_eq!(
        deleted.len(),
        1,
        "one deletion was in flight: {tasks:?} {still:?}"
    );
    let deleted = deleted.remove(0);
    if json {
        let document: Value = serde_json::from_str(run.stdout().trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", run.stdout()));
        assert_eq!(document["error"]["kind"], "interrupted", "{document}");
        assert!(
            document["error"]["detail"].get("request").is_none(),
            "nothing was left in flight: {document}"
        );
        assert_eq!(
            document["deleted"].as_array().unwrap().len(),
            1,
            "{document}"
        );
        assert_eq!(
            document["deleted"][0]["task_id"],
            deleted.as_str(),
            "{document}"
        );
        let mut untouched: Vec<String> = document["untouched"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().to_owned())
            .collect();
        untouched.sort();
        assert_eq!(untouched, still, "{document}");
        assert!(document["failed"].is_null(), "{document}");
    } else {
        // The words of `prune_stopped`'s shape: that a stop signal stopped it, how many were
        // deleted, and which were not touched (in the order the prune had them).
        assert!(
            stderr.contains("prune stopped by a stop signal after 1 deleted; not touched: "),
            "{stderr}"
        );
        for id in &still {
            assert!(stderr.contains(id.as_str()), "{id} not named: {stderr}");
        }
        assert!(
            run.stdout().contains(&deleted),
            "the deletion that finished is reported: {}",
            run.stdout()
        );
    }
}

/// REQ-CLI-005 (handoff 019b-2, item 1), embedded, `--json`.
#[test]
fn req_cli_005_the_prune_sends_no_deletion_after_the_first_signal_embedded() {
    prune_stops_at_the_first_signal(false, true);
}

/// REQ-CLI-005 (handoff 019b-2, item 1), served, `--json`.
#[test]
fn req_cli_005_the_prune_sends_no_deletion_after_the_first_signal_served() {
    prune_stops_at_the_first_signal(true, true);
}

/// REQ-CLI-005 (handoff 019b-2, item 1), embedded, text: the report's lines and the message in
/// the shape of `prune_stopped` say how many were deleted and which were not touched.
#[test]
fn req_cli_005_the_prune_says_in_words_that_a_stop_signal_stopped_it_embedded() {
    prune_stops_at_the_first_signal(false, false);
}

/// REQ-CLI-005 (handoff 019b-2, item 2; external design §19.2): **`grant` of a running task says
/// the pause that follows.** A task a daemon runs, its step in flight (a slow model reply); the
/// request of `grant` is held after it took effect; the first signal says that the request waits
/// for the step in flight and that the task then pauses, and the command goes on. After the
/// request it follows the task, takes the signal as the task's own, and the task pauses.
/// Served only: a task is `running` with no command beside it only where a daemon drives it
/// (embedded, the process that runs the task holds the store, and a second command is refused).
/// (`mutation: grant of a running task with today's alone line`.)
#[test]
fn req_cli_005_grant_of_a_running_task_says_the_pause_that_follows_served() {
    // Two slow steps: the request waits for the step in flight, and the command takes the signal
    // as the task's own when the request is answered, so the pause falls at the end of the step
    // that is then in flight. A next step that took no time would let the task finish first.
    let slow =
        json!({"raw": serde_json::to_string(&read("src/lib.rs")).unwrap(), "delay_ms": 8000});
    let env = Env::new(&[slow.clone(), slow, complete()], true);
    let scope = env.scope();
    let (code, value) = env.json(&["run", "goal", "--scope", &scope, "--detach"]);
    assert_eq!(code, 0, "{value}");
    let task = value["task"]["task_id"].as_str().unwrap().to_owned();
    if !wait_for(Duration::from_secs(120), || {
        count_events(&env, "step.started") >= 1
    }) {
        panic!("the step never started");
    }
    assert_eq!(state_of(&env, &task), "running");
    env.arm("grant_capability");
    let mut run = Running::start(&env, &["grant", &task, "tool", "list_dir"]);
    if !wait_for(Duration::from_secs(120), || env.held("grant_capability")) {
        run.give_up("the grant's request was never held");
    }
    run.interrupt();
    let line = mimlys::messages::SIGNAL_REQUEST_WAITS_THEN_PAUSES;
    if !wait_for(Duration::from_secs(60), || run.stderr().contains(line)) {
        run.give_up("the first signal did not say that the task then pauses");
    }
    assert!(
        run.exited().is_none(),
        "the first signal went on\n{}",
        run.stderr()
    );
    env.release();
    if run.exit(Duration::from_secs(120)).is_none() {
        run.give_up("the command did not end");
    }
    assert!(
        wait_for(Duration::from_secs(60), || state_of(&env, &task)
            == "paused"),
        "the task pauses after the request: {}",
        state_of(&env, &task)
    );
    assert!(
        !run.stderr()
            .contains(mimlys::messages::SIGNAL_REQUEST_BEING_HANDLED_ALONE),
        "{}",
        run.stderr()
    );
}
