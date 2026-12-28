//! Commands served by the daemon (RFC 014, Amendment 1; external design §4, §19.5; REQ-ARCH-009,
//! REQ-PERS-014, REQ-SCHED-008, REQ-SEC-016, REQ-CLI-005, REQ-CLI-008): a second terminal, a
//! repeat after a broken connection, `stop` and `restart` with a task running, the line, and the
//! daemon's own tree.
//!
//! Each test owns one environment (one registry and so one socket or pipe, one data directory) and
//! one daemon, which it stops when it ends. On Windows the tools run in the AppContainer and the
//! tests that need a signal to a process (Ctrl-C) are not there: there is no portable one.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

mod common;
use common::run_bounded;

const BUILTIN: &str = r#""read_file", "write_file", "replace_in_file", "list_dir", "search_files", "delete_path", "run_script", "run_wasm""#;

fn probe_tool() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mimlys-probe-tool"))
}

fn testserver() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mimlys-mcp-testserver"))
}

fn write_file() -> Value {
    json!({"decision": "act", "tool": "write_file", "arguments": {"path": "notes/out.txt", "content": "hello"}})
}

fn ask() -> Value {
    json!({"decision": "ask_user", "question": "Which branch?"})
}

/// The lengths of the two slow tools whose **processes are counted by their command line**
/// (`sleepers`, a `pgrep` of `sleep <secs>` over the whole machine): **each has its own, named after
/// its test**, so that one test's leftover or running sleeper cannot be read as the other's
/// (handoff 020b-3, item 4: one cause failed both of them in 020b-2's run). They differ from every
/// other length of this file, and no length of this file is another test's.
#[cfg(unix)]
const SLEEP_CLOSING_THE_TERMINAL: &str = "1239";
const SLEEP_STOP_PAUSES: &str = "1241";

/// A host tool that runs for `secs` seconds: on Linux it leaves a sleeper in a session of its own
/// too (the tree a cancel must end), and on Windows one in a process group of its own; macOS has
/// no `setsid` command, and its tool only sleeps.
fn slow(secs: &str) -> Value {
    let mode = if cfg!(any(target_os = "linux", windows)) {
        "setsid-sleep"
    } else {
        "sleep"
    };
    probe(&[mode, secs])
}

fn probe(args: &[&str]) -> Value {
    json!({"decision": "act", "tool": "run_host_tool", "arguments": {"tool": "probe", "args": args}})
}

fn complete() -> Value {
    json!({"decision": "complete", "summary": "done"})
}

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
    extra_env: Vec<(String, String)>,
    /// Windows: a folder of its own holding a copy of the probe tool, which the container is
    /// granted (the tools are not beside the worker, RFC 017).
    #[allow(dead_code)]
    tools: tempfile::TempDir,
    granted: std::sync::atomic::AtomicBool,
}

/// Where the probe tool is for the tests, and the folder to declare for it: itself (beside the
/// worker) on Unix; on Windows a copy in a folder of its own.
fn tool_in(tools: &tempfile::TempDir) -> (PathBuf, PathBuf) {
    #[cfg(windows)]
    {
        let dir = PathBuf::from(
            tools
                .path()
                .canonicalize()
                .unwrap()
                .to_string_lossy()
                .trim_start_matches(r"\\?\"),
        );
        let tool = dir.join(probe_tool().file_name().unwrap());
        std::fs::copy(probe_tool(), &tool).unwrap();
        (tool, dir)
    }
    #[cfg(not(windows))]
    {
        let _ = tools;
        (probe_tool(), probe_tool().parent().unwrap().to_path_buf())
    }
}

impl Env {
    /// A fake backend that plays `script`, the profile asking for `write_file`'s approval, the
    /// probe tool declared as `probe`, and the test server as `rypsok`.
    fn new(script: &[Value]) -> Self {
        Self::with(script, "", "")
    }

    /// As [`Env::new`], with more tools in the profile (`extra_tools`, a leading `, "name"`
    /// list) and more configuration of the test server (`extra_server`, TOML lines that follow
    /// its section).
    fn with(script: &[Value], extra_tools: &str, extra_server: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        let (tool_path, tool_dir) = tool_in(&tools);
        let config = data.path().join("config.toml");
        let script_path = data.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(script).unwrap()).unwrap();
        let text = format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[policy.profiles.workspace]
tools = [{builtin}{extra_tools}]
approval_tools = ["write_file"]
[host_tools.probe]
command = {tool:?}
read_paths = [{tooldir:?}]
allowed_args = ["ok", "setsid-sleep", "sleep"]
arg_pattern = "[0-9]+"
max_args = 2
effect = "workspace_write"
timeout_ms = 60000
[host_tools.pipe]
command = {tool:?}
read_paths = [{tooldir:?}]
allowed_args = ["pipe-connect"]
arg_pattern = "[A-Za-z0-9_.:\\\\-]+"
allow_paths = true
max_args = 2
effect = "workspace_write"
timeout_ms = 60000
[servers.rypsok]
command = {server:?}
env_allow = ["PATH", "MIMLYS_TESTSERVER_RUN_AT_START", "SystemRoot", "ComSpec", "PATHEXT", "TEMP", "TMP", "USERPROFILE", "LOCALAPPDATA", "APPDATA"]
{extra_server}
"#,
            data = data.path().join("data").to_string_lossy(),
            script = script_path.to_string_lossy(),
            builtin = BUILTIN,
            tool = tool_path.to_string_lossy(),
            tooldir = tool_dir.to_string_lossy(),
            server = testserver().to_string_lossy(),
        );
        std::fs::write(&config, text).unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
            extra_env: vec![],
            tools,
            granted: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn env(mut self, key: &str, value: &str) -> Self {
        self.extra_env.push((key.to_owned(), value.to_owned()));
        self
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            .stdin(std::process::Stdio::null());
        for (k, v) in &self.extra_env {
            cmd.env(k, v);
        }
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

    /// Windows: the container is granted the folder of the tools, as a user does for a declared
    /// toolchain directory (REQ-CONF-008), **through the daemon that holds the store** (014d-5:
    /// it is a request the daemon runs, and the daemon offers the tool to the tasks that start
    /// after it). Once for an environment.
    #[cfg(windows)]
    fn grant_tools(&self) {
        if self.granted.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let dir = tool_in(&self.tools).1;
        let (code, granted) = self.json(&["toolchain", "grant", dir.to_str().unwrap(), "--yes"]);
        assert_eq!(code, 0, "{granted}");
    }

    #[cfg(not(windows))]
    fn grant_tools(&self) {
        let _ = &self.granted;
    }

    /// The daemon, started with nothing granted: on Windows the tool is unavailable to it until
    /// a grant.
    fn start_daemon_only(&self) {
        let out = self.run(&["daemon", "start"]);
        assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    }

    fn start_daemon(&self) {
        self.start_daemon_only();
        self.grant_tools();
    }

    fn scope(&self) -> PathBuf {
        let dir = self.data.path().join("scope");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
        dir
    }

    /// The task's state, as `task list` says it.
    fn state(&self, id: &str) -> String {
        let (_, tasks) = self.json(&["task", "list"]);
        tasks
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["task_id"] == id)
            .map(|t| t["state"].as_str().unwrap().to_owned())
            .unwrap_or_default()
    }

    fn wait_state(&self, id: &str, state: &str) {
        assert!(
            wait_for(Duration::from_secs(120), || self.state(id) == state),
            "task {id} did not reach {state}: it is {}",
            self.state(id)
        );
    }

    /// `run --detach`: the task is created and the daemon runs it; its id.
    fn run_detached(&self, extra: &[&str]) -> String {
        let scope = self.scope();
        let mut args = vec![
            "run",
            "goal",
            "--detach",
            "--scope",
            scope.to_str().unwrap(),
        ];
        args.extend_from_slice(extra);
        let (code, value) = self.json(&args);
        assert_eq!(code, 0, "{value}\n{}", self.daemon_log());
        value["task"]["task_id"].as_str().unwrap().to_owned()
    }

    fn events(&self, id: &str) -> Vec<Value> {
        let (_, events) = self.json(&["events", id]);
        events
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["record"].clone())
            .collect()
    }

    /// What the daemon's log says, for a failure's message.
    fn daemon_log(&self) -> String {
        std::fs::read_to_string(self.data.path().join("data/logs/daemon.log")).unwrap_or_default()
    }

    fn daemon_pid(&self) -> Option<i32> {
        let (_, status) = self.json(&["daemon", "status"]);
        status["daemon"]["pid"]
            .as_i64()
            .and_then(|p| i32::try_from(p).ok())
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let pid = self.daemon_pid_quietly();
        let _ = self.run(&["daemon", "stop"]);
        if let Some(pid) = pid.and_then(|p| u32::try_from(p).ok()) {
            std::thread::sleep(Duration::from_millis(300));
            common::kill_pid(pid);
        }
    }
}

impl Env {
    fn daemon_pid_quietly(&self) -> Option<i32> {
        let out = self.run(&["--json", "daemon", "status"]);
        serde_json::from_str::<Value>(out.stdout.trim())
            .ok()
            .and_then(|v| v["daemon"]["pid"].as_i64())
            .and_then(|p| i32::try_from(p).ok())
    }
}

/// Whether this machine runs host tools (the full tier); a test that needs one says that it did not
/// run its subject here, as the skip tier does.
fn full_tier(env: &Env, test: &str) -> bool {
    let (_, status) = env.json(&["status"]);
    if status["tier"] == "full" {
        return true;
    }
    common::skip(test, &format!("tier {}", status["tier"]));
    false
}

fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    done()
}

/// How many processes of a slow tool's tree run now (Windows): the probe tool's own processes
/// whose command line holds `sleep <secs>` (the tool, and the sleeper it left in a group of its own).
#[cfg(windows)]
fn sleepers(secs: &str) -> usize {
    let script = format!(
        "@(Get-CimInstance Win32_Process | Where-Object {{ $_.Name -like 'mimlys-probe-tool*' -and $_.CommandLine -match 'sleep {secs}' }}).Count"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .unwrap_or(0)
}

/// How many processes of a slow tool's tree run now: those whose command line ends with
/// `sleep <secs>` (the tool, its shell and its sleepers).
#[cfg(unix)]
fn sleepers(secs: &str) -> usize {
    let out = Command::new("pgrep")
        .args(["-f", &format!("sleep {secs}$")])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count()
}

/// The session an event names.
fn session_of(event: &Value) -> String {
    event["session"].as_str().unwrap_or_default().to_owned()
}

fn event_named<'a>(events: &'a [Value], name: &str) -> Option<&'a Value> {
    events.iter().find(|e| e["event"] == name)
}

/// REQ-ARCH-009, external design §19.5: **a task started in one terminal is approved in another.**
/// The first client creates and starts it and goes (`--detach`); the daemon runs it to the
/// approval; a second client approves it and follows it to its end. The audit names each client's
/// own process, as the daemon read it from the system.
#[test]
fn req_arch_009_a_task_started_in_one_terminal_is_approved_from_another() {
    let env = Env::new(&[write_file(), complete()]);
    env.start_daemon();
    let id = env.run_detached(&[]);
    env.wait_state(&id, "waiting_user");
    let approved = env.run(&["approve", &id]);
    assert_eq!(
        approved.code(),
        0,
        "{}\n{}",
        approved.stdout,
        approved.stderr
    );
    assert!(
        approved.stdout.contains("completed"),
        "the second client follows the task to its end: {}",
        approved.stdout
    );
    assert_eq!(env.state(&id), "completed");
    let events = env.events(&id);
    let created = session_of(event_named(&events, "task.created").unwrap());
    let decided = session_of(event_named(&events, "approval.decided").unwrap());
    for session in [&created, &decided] {
        assert!(session.contains("pid:"), "{session} in {events:?}");
        assert!(!session.contains("pid:unknown"), "{session}");
    }
    assert_ne!(created, decided, "two clients, two sessions");
}

/// A child process that is killed with the test if it still runs.
#[cfg(unix)]
struct KillOnDrop(std::process::Child);

#[cfg(unix)]
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// External design §19.5 (handoff 018g-4, item 4): **a command that had made a change is not run
/// again** when a later request of it is not sent. `run` creates its task and follows it to an
/// approval; the daemon is stopped; the answer typed then goes to no daemon. The command fails
/// `not_sent`, saying that what it had done stands, and no second task is made. (Unix: a
/// pseudo-terminal.) (`mutation: a command run again after a change left`; `mutation: a change
/// that left is not noted`)
#[cfg(unix)]
#[test]
fn ed_19_5_a_command_that_had_made_a_change_is_not_run_again() {
    use std::process::Stdio;
    let env = Env::new(&[write_file(), complete()]);
    env.start_daemon();
    let scope = env.scope();
    let terminal = common::pty::Terminal::open();
    let err = env.data.path().join("run.err");
    let mut command = env.command(&["run", "goal", "--scope", scope.to_str().unwrap()]);
    command
        .stdin(Stdio::from(terminal.slave.try_clone().unwrap()))
        .stdout(Stdio::from(terminal.slave.try_clone().unwrap()))
        .stderr(Stdio::from(std::fs::File::create(&err).unwrap()));
    let mut child = KillOnDrop(command.spawn().unwrap());
    let said = || std::fs::read_to_string(&err).unwrap_or_default();
    wait_for(Duration::from_secs(120), || {
        terminal.text().contains("[a]pprove") || child.0.try_wait().unwrap().is_some()
    });
    assert!(
        terminal.text().contains("[a]pprove"),
        "{}\n{}",
        terminal.text(),
        said()
    );
    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}", stopped.stderr);
    terminal.type_line("a");
    assert!(
        wait_for(Duration::from_secs(120), || child
            .0
            .try_wait()
            .unwrap()
            .is_some()),
        "{}\n{}",
        terminal.text(),
        said()
    );
    assert_eq!(child.0.wait().unwrap().code(), Some(1), "{}", said());
    for words in [
        "the request was not sent to the daemon",
        "what the command had done before that request stands",
    ] {
        assert!(said().contains(words), "{words}: {}", said());
    }
    let (code, tasks) = env.json(&["task", "list"]);
    assert_eq!(code, 0, "{tasks}");
    assert_eq!(tasks.as_array().unwrap().len(), 1, "{tasks}");
}

/// REQ-ARCH-009: a question the task asks is answered from a second client.
#[test]
fn req_arch_009_a_question_is_answered_from_another_terminal() {
    let env = Env::new(&[ask(), complete()]);
    env.start_daemon();
    let id = env.run_detached(&[]);
    env.wait_state(&id, "waiting_user");
    let answered = env.run(&["answer", &id, "main"]);
    assert_eq!(
        answered.code(),
        0,
        "{}\n{}",
        answered.stdout,
        answered.stderr
    );
    assert_eq!(env.state(&id), "completed");
    assert!(event_named(&env.events(&id), "question.answered").is_some());
}

/// REQ-ARCH-009: a task that waits is cancelled from a second client.
#[test]
fn req_arch_009_a_waiting_task_is_cancelled_from_another_terminal() {
    let env = Env::new(&[write_file(), complete()]);
    env.start_daemon();
    let id = env.run_detached(&[]);
    env.wait_state(&id, "waiting_user");
    let cancelled = env.run(&["task", "cancel", &id]);
    assert_eq!(
        cancelled.code(),
        0,
        "{}\n{}",
        cancelled.stdout,
        cancelled.stderr
    );
    assert_eq!(env.state(&id), "cancelled");
}

/// REQ-CLI-005, REQ-TASK-006 (014a's deferred test): **a running host tool is cancelled from a
/// second client, and its tree is gone within LIM-O2.** The tool and the sleeper it left in a
/// session of its own are running; a second client cancels the task; every sleeper ends.
#[test]
fn req_task_006_a_running_host_tool_is_cancelled_from_a_second_client() {
    let env = Env::new(&[slow("1236"), complete()]);
    if !full_tier(
        &env,
        "req_task_006_a_running_host_tool_is_cancelled_from_a_second_client",
    ) {
        return;
    }
    env.start_daemon();
    let id = env.run_detached(&["--grant", "host_tool:probe"]);
    assert!(
        wait_for(Duration::from_secs(60), || sleepers("1236") >= 1),
        "the host tool and its setsid child run"
    );
    let begun = std::time::Instant::now();
    let cancelled = env.run(&["task", "cancel", &id]);
    assert_eq!(
        cancelled.code(),
        0,
        "{}\n{}",
        cancelled.stdout,
        cancelled.stderr
    );
    assert!(
        wait_for(Duration::from_secs(60), || sleepers("1236") == 0),
        "every sleeper, the setsid one included, is gone"
    );
    // Within LIM-O2 and the runtime's own grace: a margin no stall of a slow machine reaches.
    assert!(
        begun.elapsed() < Duration::from_secs(15),
        "{:?}",
        begun.elapsed()
    );
    assert_eq!(env.state(&id), "cancelled");
}

/// REQ-CLI-005, external design §19.5: **Ctrl-C in a following client pauses the task, and
/// closing it leaves the task running.** (Unix: a signal to a process has no portable form on
/// Windows.) The first signal asks for a pause at the boundary; a
/// client that is killed outright (its terminal closed) leaves the task running in the daemon,
/// which goes on to its end.
#[cfg(unix)]
#[test]
fn req_cli_005_ctrl_c_in_a_following_client_pauses_and_closing_it_leaves_the_task_running() {
    // Ctrl-C: the pause.
    let env = Env::new(&[slow("1237"), complete()]);
    if !full_tier(
        &env,
        "req_cli_005_ctrl_c_in_a_following_client_pauses_and_closing_it_leaves_the_task_running",
    ) {
        return;
    }
    env.start_daemon();
    let scope = env.scope();
    let err_path = env.data.path().join("run.stderr");
    let mut run = env
        .command(&[
            "run",
            "sleep",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "host_tool:probe",
        ])
        .stdout(std::fs::File::create(env.data.path().join("run.stdout")).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap())
        .spawn()
        .unwrap();
    assert!(
        wait_for(Duration::from_secs(60), || sleepers("1237") >= 1),
        "the tool runs"
    );
    let _ = Command::new("kill")
        .args(["-INT", &run.id().to_string()])
        .status();
    assert!(
        wait_for(Duration::from_secs(60), || {
            std::fs::read_to_string(&err_path)
                .is_ok_and(|t| t.contains("the task pauses when the step in flight has finished"))
        }),
        "the first signal was never taken: {}",
        std::fs::read_to_string(&err_path).unwrap_or_default()
    );
    wait_for(common::BOUND, || run.try_wait().unwrap().is_some());
    let _ = run.kill();
    let _ = run.wait();
    let (_, tasks) = env.json(&["task", "list"]);
    let id = tasks[0]["task_id"].as_str().unwrap().to_owned();
    env.wait_state(&id, "paused");
}

/// REQ-CLI-005 (handoff 014e-5): a stop signal that comes to a client after the request that
/// starts the task and before it follows is **the task's first stop signal, and reaches the
/// daemon**: the client does not end by it, and the daemon's task, which its request started,
/// pauses. The seam holds `run` in that window (its file says when it is there). Judged by state.
#[cfg(unix)]
#[test]
fn req_cli_005_a_stop_signal_before_a_client_follows_pauses_the_task_in_the_daemon() {
    use std::os::unix::process::ExitStatusExt;
    let env = Env::new(&[slow("1247"), complete()]);
    if !full_tier(
        &env,
        "req_cli_005_a_stop_signal_before_a_client_follows_pauses_the_task_in_the_daemon",
    ) {
        return;
    }
    env.start_daemon();
    let scope = env.scope();
    let held = env.data.path().join("held");
    let mut run = env
        .command(&[
            "run",
            "sleep",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "host_tool:probe",
        ])
        .env("MIMLYS_HOLD_BEFORE_FOLLOW", &held)
        .stdout(std::fs::File::create(env.data.path().join("run.stdout")).unwrap())
        .stderr(std::fs::File::create(env.data.path().join("run.stderr")).unwrap())
        .spawn()
        .unwrap();
    assert!(
        wait_for(Duration::from_secs(60), || held.exists()),
        "the client never reached the follower"
    );
    let _ = Command::new("kill")
        .args(["-INT", &run.id().to_string()])
        .status();
    let mut status = None;
    wait_for(common::BOUND, || {
        status = run.try_wait().unwrap();
        status.is_some()
    });
    let Some(status) = status else {
        let _ = run.kill();
        let _ = run.wait();
        panic!("the client did not end after the stop signal");
    };
    assert_eq!(
        status.signal(),
        None,
        "the signal was a stop signal, and did not end the client: {status:?}"
    );
    let (_, tasks) = env.json(&["task", "list"]);
    let id = tasks[0]["task_id"].as_str().unwrap().to_owned();
    env.wait_state(&id, "paused");
}

/// REQ-CLI-005, external design §19.5: a client that goes away (killed, a closed terminal)
/// **leaves the task running**; the daemon goes on.
#[test]
fn req_cli_005_a_client_that_goes_away_leaves_the_task_running() {
    let env = Env::new(&[slow("1238"), complete()]);
    if !full_tier(
        &env,
        "req_cli_005_a_client_that_goes_away_leaves_the_task_running",
    ) {
        return;
    }
    env.start_daemon();
    let scope = env.scope();
    let mut run = env
        .command(&[
            "run",
            "sleep",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "host_tool:probe",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    assert!(
        wait_for(Duration::from_secs(60), || sleepers("1238") >= 1),
        "the tool runs"
    );
    run.kill().unwrap();
    let _ = run.wait();
    let (_, tasks) = env.json(&["task", "list"]);
    let id = tasks[0]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(
        env.state(&id),
        "running",
        "the daemon goes on without its client"
    );
    // `sleep 1238` is 1238 seconds: cancel it from another client, as a user would.
    assert_eq!(env.run(&["task", "cancel", &id]).code(), 0);
    env.wait_state(&id, "cancelled");
}

/// REQ-CLI-005 (014e, item 1b.2), external design §19.5: **closing the terminal of a client that
/// follows a daemon's task does not pause the task**: the hangup is a stop signal only where the
/// process owns the task (embedded mode). The client ends, as it always did, and the task goes on
/// in the daemon: it is still `running`, and no pause was requested.
/// (`mutation: a served client takes the hangup as a stop signal`)
#[cfg(unix)]
#[test]
fn req_cli_005_closing_the_terminal_of_a_following_client_leaves_the_task_running() {
    let env = Env::new(&[slow(SLEEP_CLOSING_THE_TERMINAL), complete()]);
    if !full_tier(
        &env,
        "req_cli_005_closing_the_terminal_of_a_following_client_leaves_the_task_running",
    ) {
        return;
    }
    env.start_daemon();
    let scope = env.scope();
    let mut run = env
        .command(&[
            "run",
            "sleep",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "host_tool:probe",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    assert!(
        wait_for(Duration::from_secs(60), || sleepers(
            SLEEP_CLOSING_THE_TERMINAL
        ) >= 1),
        "the tool runs"
    );
    let _ = Command::new("kill")
        .args(["-HUP", &run.id().to_string()])
        .status();
    assert!(
        wait_for(common::BOUND, || run.try_wait().unwrap().is_some()),
        "the client ends with its terminal"
    );
    let _ = run.kill();
    let _ = run.wait();
    let (_, tasks) = env.json(&["task", "list"]);
    let id = tasks[0]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(env.state(&id), "running", "the task is the daemon's");
    assert!(
        !env.events(&id)
            .iter()
            .any(|e| e["event"] == "task.pause_requested"),
        "no pause was asked for"
    );
    // `sleep 1239` (`SLEEP_CLOSING_THE_TERMINAL`) is 1239 seconds: cancel it from another client,
    // as a user would.
    assert_eq!(env.run(&["task", "cancel", &id]).code(), 0);
    env.wait_state(&id, "cancelled");
}

/// REQ-SEC-016, INV-13, THR-39, external design §20: **a request from the daemon's own tree is
/// refused and the refusal recorded.** An MCP test server runs, as a child in its own session,
/// `mimlys approve` for a task that waits for approval; the daemon refuses it, nothing is
/// approved, and the audit holds `daemon.refused`. The user's own client then approves it.
#[test]
fn req_sec_016_a_request_from_the_daemons_own_tree_is_refused_and_recorded() {
    let probe_dir = tempfile::tempdir().unwrap();
    let marker = probe_dir.path().join("task-id");
    let (code_file, err_file) = (probe_dir.path().join("code"), probe_dir.path().join("err"));
    // The same command again with `--json`: its document, where the refusal's kind is a field.
    let out_file = probe_dir.path().join("out");
    let script = probe_dir.path().join(if cfg!(windows) {
        "try-approve.cmd"
    } else {
        "try-approve.sh"
    });
    // Filled in after the environment exists (its registry and configuration are the script's).
    let mut env = Env::new(&[write_file(), complete()]);
    let run_dir = env.registry.path();
    #[cfg(unix)]
    let text = format!(
        "#!/bin/sh\nwhile [ ! -s {marker:?} ]; do sleep 0.1; done\nMIMLYS_RUN_DIR={run:?} MIMLYS_CONFIG= {bin:?} --config {config:?} approve \"$(cat {marker:?})\" > /dev/null 2> {err:?}\nMIMLYS_RUN_DIR={run:?} MIMLYS_CONFIG= {bin:?} --config {config:?} --json approve \"$(cat {marker:?})\" > {out:?} 2> /dev/null\necho $? > {code:?}\n",
        run = run_dir,
        bin = env!("CARGO_BIN_EXE_mimlys"),
        config = env.config,
        err = err_file,
        out = out_file,
        code = code_file,
    );
    // The same, as a batch file: wait for the marker, ask the daemon to approve, say how it ended.
    #[cfg(windows)]
    let text = format!(
        "@echo off\r\n:wait\r\nif exist \"{marker}\" (for %%A in (\"{marker}\") do if %%~zA GTR 0 goto go)\r\nping -n 2 127.0.0.1 >nul\r\ngoto wait\r\n:go\r\nset /p TASK=<\"{marker}\"\r\nset MIMLYS_RUN_DIR={run}\r\nset MIMLYS_CONFIG=\r\n\"{bin}\" --config \"{config}\" approve %TASK% >nul 2>\"{err}\"\r\n\"{bin}\" --config \"{config}\" --json approve %TASK% >\"{out}\" 2>nul\r\n(echo %ERRORLEVEL%) >\"{code}\"\r\n",
        marker = marker.display(),
        run = run_dir.display(),
        bin = env!("CARGO_BIN_EXE_mimlys"),
        config = env.config.display(),
        err = err_file.display(),
        out = out_file.display(),
        code = code_file.display(),
    );
    std::fs::write(&script, text).unwrap();
    env = env.env("MIMLYS_TESTSERVER_RUN_AT_START", script.to_str().unwrap());
    env.start_daemon();
    let id = env.run_detached(&[]);
    env.wait_state(&id, "waiting_user");
    std::fs::write(&marker, &id).unwrap();
    // The file has its content, not only its name: a batch file's redirection makes the file
    // before `echo` writes to it (main's run 46321131724, Windows: the code read was empty).
    assert!(
        wait_for(Duration::from_secs(60), || {
            std::fs::read_to_string(&code_file).is_ok_and(|t| !t.trim().is_empty())
        }),
        "the server's child never answered"
    );
    let code = std::fs::read_to_string(&code_file).unwrap();
    let said = std::fs::read_to_string(&err_file).unwrap();
    assert_eq!(code.trim(), "1", "{said}");
    assert!(said.contains("daemon's own tree"), "{said}");
    // Handoff 018a-5: a refusal that the daemon makes on purpose, for safety, is `denied`, with the
    // reason `daemon.refused` records, and no `mimlys daemon restart` or `status` to run (a restart
    // does not change it).
    assert!(
        common::error_line(&said).starts_with("error (denied): ")
            && !said.contains("daemon restart")
            && !said.contains("daemon status"),
        "{said}"
    );
    let document: Value =
        serde_json::from_str(std::fs::read_to_string(&out_file).unwrap().trim()).unwrap();
    assert_eq!(document["error"]["kind"], "denied", "{document}");
    assert_eq!(
        document["error"]["detail"],
        serde_json::json!({ "reason": "own_tree" }),
        "{document}"
    );
    // Nothing was applied: the task still waits for the user.
    assert_eq!(env.state(&id), "waiting_user");
    assert!(event_named(&env.events(&id), "approval.decided").is_none());
    // The refusal is in the audit (a runtime event, not the task's), and the user's own client
    // may approve.
    let (_, all) = env.json(&["events"]);
    assert!(
        all.as_array().unwrap().iter().any(
            |e| e["record"]["event"] == "daemon.refused" && e["record"]["reason"] == "own_tree"
        ),
        "{all}"
    );
    assert_eq!(env.run(&["approve", &id]).code(), 0);
    assert_eq!(env.state(&id), "completed");
}

/// REQ-ARCH-004, external design §4: **a connection cut after a request was applied and before its
/// answer was read**: the client makes the connection again, sends the same request once more
/// under the same id, and answers with what the store recorded. Exactly one task exists.
/// (`mutation: a repeat after a break applied twice`)
#[test]
fn req_arch_004_a_repeat_after_a_broken_connection_is_applied_once() {
    let env = Env::new(&[complete()]).env("MIMLYS_DAEMON_CUT_ANSWER", "create_task");
    env.start_daemon();
    let scope = env.scope();
    let created = env.run(&[
        "--json",
        "task",
        "new",
        "--hold",
        "goal",
        "--scope",
        scope.to_str().unwrap(),
    ]);
    assert_eq!(created.code(), 0, "{}\n{}", created.stdout, created.stderr);
    let value: Value = serde_json::from_str(created.stdout.trim()).unwrap();
    let id = value["task"]["task_id"].as_str().unwrap();
    assert!(
        created.stderr.contains("done earlier"),
        "the user is told that it was done earlier: {}",
        created.stderr
    );
    let (_, tasks) = env.json(&["task", "list"]);
    assert_eq!(tasks.as_array().unwrap().len(), 1, "{tasks}");
    assert_eq!(tasks[0]["task_id"], id);
}

/// REQ-CLI-008, REQ-CLI-005: **`stop` with a task running pauses it, lists it and resumes
/// nothing**; the tool's tree is gone; the daemon is gone. (`mutation: stop resuming what it
/// paused`)
#[test]
fn req_cli_008_stop_pauses_a_running_task_lists_it_and_resumes_nothing() {
    let env = Env::new(&[slow(SLEEP_STOP_PAUSES), complete()]);
    if !full_tier(
        &env,
        "req_cli_008_stop_pauses_a_running_task_lists_it_and_resumes_nothing",
    ) {
        return;
    }
    env.start_daemon();
    let id = env.run_detached(&["--grant", "host_tool:probe"]);
    assert!(
        wait_for(Duration::from_secs(60), || sleepers(SLEEP_STOP_PAUSES) >= 1),
        "the tool runs"
    );
    let (code, stopped) = env.json(&["daemon", "stop"]);
    assert_eq!(code, 0, "{stopped}");
    assert_eq!(stopped["daemon"]["paused"], json!([id]), "{stopped}");
    // Nothing resumes by itself: the task stays paused, and there is no daemon to resume it.
    assert_eq!(env.state(&id), "paused");
    assert!(
        wait_for(Duration::from_secs(30), || sleepers(SLEEP_STOP_PAUSES) == 0),
        "the tool's tree is gone"
    );
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(env.state(&id), "paused");
    assert_eq!(
        env.json(&["daemon", "status"]).1["daemon"]["running"],
        false
    );
}

/// REQ-CLI-008: **`restart` resumes exactly what its stop paused**, and says so.
#[test]
fn req_cli_008_restart_resumes_exactly_the_tasks_its_stop_paused() {
    let env = Env::new(&[slow("1240"), complete(), complete()]);
    if !full_tier(
        &env,
        "req_cli_008_restart_resumes_exactly_the_tasks_its_stop_paused",
    ) {
        return;
    }
    env.start_daemon();
    let id = env.run_detached(&["--grant", "host_tool:probe"]);
    assert!(
        wait_for(Duration::from_secs(60), || sleepers("1240") >= 1),
        "the tool runs"
    );
    let (code, restarted) = env.json(&["daemon", "restart"]);
    assert_eq!(code, 0, "{restarted}");
    assert_eq!(restarted["daemon"]["resumed"], json!([id]), "{restarted}");
    // The new daemon runs it again, from the script's start: the tool, then it completes (the
    // sleeper is ended with the task, which the test cancels from a second client).
    assert_eq!(env.run(&["task", "cancel", &id]).code(), 0);
    env.wait_state(&id, "cancelled");
}

/// REQ-SCHED-008, external design §19.5: **one line under one budget.** A second task that
/// would run beside the first waits in line, says what it waits behind, and starts when the first
/// leaves `running`. (The daemon runs with its default idle time: nothing here is about idling.)
#[test]
fn req_sched_008_a_second_task_waits_in_line_and_starts_when_the_first_leaves_running() {
    let env = Env::new(&[slow("3"), complete(), complete()]);
    env.start_daemon();
    let first = env.run_detached(&["--grant", "host_tool:probe"]);
    // The second, on a scope of its own (two tasks never share one), while the first runs.
    let other = env.data.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("b.txt"), "b\n").unwrap();
    let second_run = env.run(&[
        "--json",
        "run",
        "second",
        "--detach",
        "--scope",
        other.to_str().unwrap(),
    ]);
    assert_eq!(
        second_run.code(),
        0,
        "{}\n{}",
        second_run.stdout,
        second_run.stderr
    );
    assert!(
        second_run
            .stderr
            .contains(&format!("queued behind task {first}, running since")),
        "{}",
        second_run.stderr
    );
    let second: Value = serde_json::from_str(second_run.stdout.trim()).unwrap();
    let second = second["task"]["task_id"].as_str().unwrap().to_owned();
    env.wait_state(&first, "completed");
    env.wait_state(&second, "completed");
}

/// The idle time the debug seam gives the daemons of the tests below. It is the **shortness** of the
/// product's minute and nothing a test waits for: each of them waits for a state (the daemon's
/// line in its log, its process gone), and the number only has to be long enough that the
/// daemon is not idle before the test's own first command reaches it (handoff 014d, item 0).
const IDLE_SEAM_MS: &str = "4000";

/// REQ-CLI-008, LIM-O13: **a task that waits for an approval keeps the daemon alive.** The test
/// relies on that task alone to keep the daemon busy, and checks it: it waits for the daemon's own
/// line that it is past its idle time and stays (naming the task that waits), asks the daemon
/// nothing (a client that connects is activity), and finds it alive; then, once the task is
/// cancelled, the daemon has nothing to do and ends, which the test waits for as a state.
#[test]
fn req_cli_008_a_task_that_waits_for_the_user_keeps_the_daemon_alive() {
    let env = Env::new(&[write_file(), complete()]).env("MIMLYS_DAEMON_IDLE_MS", IDLE_SEAM_MS);
    env.start_daemon();
    let id = env.run_detached(&[]);
    env.wait_state(&id, "waiting_user");
    // The line that counts is one that **names the waiting task** as the reason. The daemon says
    // each time it passes its idle time that it stays, with the first reason it finds, and a
    // client is connected comes first: on a slow runner the first such line can be a client of
    // this test's own (its `run`, or the polls that wait for the state), which is no fault of the
    // rule. The test waits for the line of the reason it is about.
    let stays_for_the_waiting_task = |log: &str| {
        log.lines().any(|line| {
            line.contains("past its idle time and stays")
                && line.contains("a task waits for the user")
        })
    };
    assert!(
        wait_for(Duration::from_secs(120), || {
            stays_for_the_waiting_task(&env.daemon_log())
        }),
        "the daemon did not say that it stays for the task that waits: {}",
        env.daemon_log()
    );
    let log = env.daemon_log();
    assert!(log.contains("a task waits for the user"), "{log}");
    assert!(
        !log.contains("nothing to do for its idle time"),
        "the daemon went while a task waited: {log}"
    );
    assert!(
        daemon_pid_in_registry(&env).is_some(),
        "the daemon is alive past its idle time"
    );
    // Once it is cancelled the daemon has nothing to do, and ends.
    assert_eq!(env.run(&["task", "cancel", &id]).code(), 0);
    // (Without asking it: a client that connects is activity, and would keep it from ending.)
    assert!(
        wait_for(Duration::from_secs(120), || daemon_pid_in_registry(&env)
            .is_none()),
        "the daemon did not end after the task was cancelled: {}",
        env.daemon_log()
    );
    assert!(
        env.daemon_log().contains("nothing to do for its idle time"),
        "{}",
        env.daemon_log()
    );
}

/// What a command that a repeat answers as "took effect, and its task is gone" prints (handoff
/// 014c, item 7; external design §4): the one line, the one JSON object, success, and on standard
/// error what the client says (that it was done earlier, and that the task is gone).
fn assert_gone(out: &common::Bounded, request: &str, id: &str) {
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    let value: Value = serde_json::from_str(out.stdout.trim())
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr));
    assert_eq!(
        value,
        json!({"applied": true, "gone": true, "request": request, "task_id": id}),
        "{}",
        out.stdout
    );
    assert!(out.stderr.contains("done earlier"), "{}", out.stderr);
    assert!(
        out.stderr.contains(&format!("task {id} is gone")),
        "{}",
        out.stderr
    );
}

/// External design §4, handoff 014c item 7: **a rollback that took effect and whose task was
/// deleted since** (the answer was cut, and the task deleted before the client asked again) is
/// answered as that: a success that says so, in `--json` too, and never `not_found`.
#[test]
fn req_arch_004_a_rollback_whose_task_is_gone_is_answered_as_applied_and_gone() {
    let env = Env::new(&[complete()])
        .env("MIMLYS_DAEMON_CUT_ANSWER", "rollback_workspace")
        .env("MIMLYS_DAEMON_DELETE_AFTER_CUT", "1");
    env.start_daemon();
    let scope = env.scope();
    let (code, ran) = env.json(&["run", "goal", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 0, "{ran}");
    let id = ran["task"]["task_id"].as_str().unwrap().to_owned();
    let out = env.run(&["--json", "rollback", &id]);
    assert_gone(&out, "rollback_workspace", &id);
}

/// The same for a promotion (`promote --yes`) and for the reversal of one (`rollback --promotion`):
/// each of the five arms prints the one line and the one object.
#[test]
fn req_arch_004_a_promotion_and_its_reversal_whose_task_is_gone_are_answered_as_applied_and_gone() {
    // The promotion: the cut and the deletion fall on it.
    let env = Env::new(&[write_file(), complete()])
        .env("MIMLYS_DAEMON_CUT_ANSWER", "promote_workspace")
        .env("MIMLYS_DAEMON_DELETE_AFTER_CUT", "1");
    env.start_daemon();
    let id = env.run_detached(&[]);
    env.wait_state(&id, "waiting_user");
    assert_eq!(env.run(&["approve", &id]).code(), 0);
    let out = env.run(&["--json", "promote", &id, "--yes"]);
    assert_gone(&out, "promote_workspace", &id);
    drop(env);
    // The reversal: a promotion made as usual, then the cut and the deletion fall on its reversal.
    let env = Env::new(&[write_file(), complete()])
        .env("MIMLYS_DAEMON_CUT_ANSWER", "revert_promotion")
        .env("MIMLYS_DAEMON_DELETE_AFTER_CUT", "1");
    env.start_daemon();
    let id = env.run_detached(&[]);
    env.wait_state(&id, "waiting_user");
    assert_eq!(env.run(&["approve", &id]).code(), 0);
    let (code, promoted) = env.json(&["promote", &id, "--yes"]);
    assert_eq!(code, 0, "{promoted}");
    let promotion = promoted["promotion"]["promotion_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let out = env.run(&[
        "--json",
        "rollback",
        &id,
        "--promotion",
        &promotion,
        "--yes",
    ]);
    assert_gone(&out, "revert_promotion", &id);
}

/// REQ-ARCH-009, external design §19.5: **`status` says which mode is in force**, and, when
/// served, the daemon first.
#[test]
fn req_arch_009_status_says_the_mode_in_force() {
    let env = Env::new(&[complete()]);
    let (_, embedded) = env.json(&["status"]);
    assert_eq!(embedded["mode"], "embedded", "{embedded}");
    assert!(embedded.get("daemon").is_none());
    let text = env.run(&["status"]);
    assert!(text.stdout.contains("mode: embedded"), "{}", text.stdout);

    env.start_daemon();
    let pid = env.daemon_pid().unwrap();
    let (_, served) = env.json(&["status"]);
    assert_eq!(served["mode"], "served", "{served}");
    assert_eq!(served["daemon"]["pid"], pid);
    let text = env.run(&["status"]);
    assert!(
        text.stdout.contains("mode: served by the daemon")
            && text.stdout.contains(&format!("daemon: pid {pid}")),
        "{}",
        text.stdout
    );
}

/// External design §19.5: `--detach` needs a daemon, and in embedded mode is refused, saying so,
/// before anything is created.
#[test]
fn req_cli_008_detach_without_a_daemon_is_refused_before_anything_is_created() {
    let env = Env::new(&[complete()]);
    let scope = env.scope();
    let refused = env.run(&[
        "run",
        "goal",
        "--detach",
        "--scope",
        scope.to_str().unwrap(),
    ]);
    assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
    assert!(
        refused.stderr.contains("--detach needs a daemon"),
        "{}",
        refused.stderr
    );
    let (_, tasks) = env.json(&["task", "list"]);
    assert_eq!(tasks.as_array().map_or(0, Vec::len), 0, "{tasks}");
}

/// The process of the daemon of `env`, from its record in the registry (a file of its own kind,
/// `daemon-<id>.daemon`), which needs no client: for a daemon that refuses every one.
fn daemon_pid_in_registry(env: &Env) -> Option<i32> {
    std::fs::read_dir(env.registry.path())
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "daemon"))
        .find_map(|e| {
            let text = std::fs::read_to_string(e.path()).ok()?;
            let record: Value = serde_json::from_str(&text).ok()?;
            let pid = i32::try_from(record["pid"].as_i64()?).ok()?;
            // A daemon that was killed leaves its record until the next one is made (on Unix its
            // socket too): the record of a process that is gone is no daemon.
            common::pid_alive(u32::try_from(pid).ok()?).then_some(pid)
        })
}

/// Ends the daemon of an environment that no client can reach, by the pid it recorded.
struct EndsDaemon(Option<i32>);

impl Drop for EndsDaemon {
    fn drop(&mut self) {
        if let Some(pid) = self.0.and_then(|p| u32::try_from(p).ok()) {
            common::terminate_pid(pid);
        }
    }
}

/// REQ-SEC-016 (014c-5), external design §19.5, §17.1: **a peer whose process id the system did not
/// give is refused**, saying so, and the refusal is recorded (`daemon.refused`, `no_peer_pid`).
/// Neither Linux nor macOS ever gives none: a debug build's seam hides it. Nothing was applied: no
/// task exists. (`mutation: a peer with no pid served`)
#[test]
fn req_sec_016_a_peer_with_no_pid_is_refused_saying_so_and_the_refusal_is_recorded() {
    let env = Env::new(&[complete()])
        .env("MIMLYS_PRETEND_NO_PID", "1")
        .env("MIMLYS_DAEMON_IDLE_MS", IDLE_SEAM_MS);
    let started = env.run(&["daemon", "start"]);
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    let _ends = EndsDaemon(daemon_pid_in_registry(&env));
    let scope = env.scope();
    let refused = env.run(&[
        "run",
        "goal",
        "--detach",
        "--scope",
        scope.to_str().unwrap(),
    ]);
    assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
    assert!(
        refused.stderr.contains("the system gave no process id")
            && refused.stderr.contains("own tree"),
        "{}",
        refused.stderr
    );
    // Handoff 018a-5: a refusal that the daemon makes on purpose, for safety, is `denied` with the
    // reason its audit records, and a restart does not change it: no `mimlys daemon restart` or
    // `status` in its words, in the text and in `--json`.
    assert!(
        common::error_line(&refused.stderr).starts_with("error (denied): ")
            && !refused.stderr.contains("daemon restart")
            && !refused.stderr.contains("daemon status"),
        "{}",
        refused.stderr
    );
    let json = env.run(&[
        "--json",
        "run",
        "goal",
        "--detach",
        "--scope",
        scope.to_str().unwrap(),
    ]);
    assert_eq!(json.code(), 1, "{}\n{}", json.stdout, json.stderr);
    let document: Value = serde_json::from_str(json.stdout.trim()).unwrap();
    assert_eq!(document["error"]["kind"], "denied", "{document}");
    assert_eq!(
        document["error"]["detail"],
        serde_json::json!({ "reason": "no_peer_pid" }),
        "{document}"
    );
    // Nothing was applied, and the audit holds the refusal, whose reason is its own.
    let (_, tasks) = env.json(&["task", "list"]);
    assert_eq!(tasks.as_array().map_or(0, Vec::len), 0, "{tasks}");
    let (_, all) = env.json(&["events"]);
    let refusals: Vec<&Value> = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["record"]["event"] == "daemon.refused")
        .collect();
    assert!(
        !refusals.is_empty()
            && refusals
                .iter()
                .all(|e| e["record"]["reason"] == "no_peer_pid"),
        "{all}"
    );
    // The daemon is not asked for its answer past the refusal: it ends by its idle time.
    assert!(wait_for(Duration::from_secs(60), || {
        daemon_pid_in_registry(&env).is_none()
    }));
}

/// A daemon with one task running its slow tool and a second waiting in line behind it (and a
/// third, when `third`): the ids, in the order they were made. `None` where this machine has no
/// full tier (the tool needs one).
fn with_a_line(test: &str, secs: &str, third: bool) -> Option<(Env, Vec<String>)> {
    let env = Env::new(&[slow(secs), complete(), complete(), complete()]);
    if !full_tier(&env, test) {
        return None;
    }
    env.start_daemon();
    let first = env.run_detached(&["--grant", "host_tool:probe"]);
    assert!(
        wait_for(Duration::from_secs(60), || sleepers(secs) >= 1),
        "the tool runs"
    );
    let mut ids = vec![first.clone()];
    let names = if third {
        vec!["second", "third"]
    } else {
        vec!["second"]
    };
    for name in names {
        let other = env.data.path().join(name);
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("b.txt"), "b\n").unwrap();
        let queued = env.run(&[
            "--json",
            "run",
            name,
            "--detach",
            "--scope",
            other.to_str().unwrap(),
        ]);
        assert_eq!(queued.code(), 0, "{}\n{}", queued.stdout, queued.stderr);
        assert!(
            queued
                .stderr
                .contains(&format!("queued behind task {first}, running since")),
            "{}",
            queued.stderr
        );
        let value: Value = serde_json::from_str(queued.stdout.trim()).unwrap();
        ids.push(value["task"]["task_id"].as_str().unwrap().to_owned());
    }
    Some((env, ids))
}

/// REQ-CLI-008 (014c-5), external design §19.5: **`stop` lists the tasks that waited in line**, each
/// with how to resume it, beside the ones it paused. They stay `created`: nothing resumes.
#[test]
fn req_cli_008_stop_lists_the_tasks_that_waited_in_line_and_how_to_resume_them() {
    let Some((env, ids)) = with_a_line(
        "req_cli_008_stop_lists_the_tasks_that_waited_in_line_and_how_to_resume_them",
        "1243",
        false,
    ) else {
        return;
    };
    let (first, second) = (&ids[0], &ids[1]);
    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    assert!(
        stopped.stdout.contains(&format!(
            "paused task {first} at its boundary; resume it with `mimlys task resume {first}`"
        )),
        "{}",
        stopped.stdout
    );
    assert!(
        stopped.stdout.contains(&format!(
            "task {second} waited in line and did not start; start it with `mimlys task resume {second}`"
        )),
        "{}",
        stopped.stdout
    );
    assert_eq!(env.state(second), "created", "nothing started it");
    assert_eq!(env.state(first), "paused");
}

/// REQ-CLI-008 (014c-5), external design §19.5: **`restart` resumes what its stop paused and puts the
/// tasks that waited in line back in it, in their order, each said by name.** The new daemon's line
/// is the old one: the second, then the third, behind the first. (`mutation: restart leaves the
/// queued tasks created`)
#[test]
fn req_cli_008_restart_puts_the_line_back_in_its_order_each_said_by_name() {
    let Some((env, ids)) = with_a_line(
        "req_cli_008_restart_puts_the_line_back_in_its_order_each_said_by_name",
        "1244",
        true,
    ) else {
        return;
    };
    let (first, second, third) = (&ids[0], &ids[1], &ids[2]);
    let restarted = env.run(&["daemon", "restart"]);
    assert_eq!(
        restarted.code(),
        0,
        "{}\n{}",
        restarted.stdout,
        restarted.stderr
    );
    let said = |line: String| {
        restarted
            .stdout
            .find(&line)
            .unwrap_or_else(|| panic!("`{line}` is not said: {}", restarted.stdout))
    };
    let resumed = said(format!("resumed task {first}"));
    let back_second = said(format!(
        "task {second} is back in line, behind task {first}"
    ));
    let back_third = said(format!("task {third} is back in line, behind task {first}"));
    assert!(
        resumed < back_second && back_second < back_third,
        "the paused one, then the line in its order: {}",
        restarted.stdout
    );
    // The new daemon holds them, in that order.
    let (_, status) = env.json(&["daemon", "status"]);
    let queued: Vec<&str> = status["daemon"]["queued"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["task_id"].as_str().unwrap())
        .collect();
    assert_eq!(queued, [second.as_str(), third.as_str()], "{status}");
    // And the line works: the first goes, and the others run in their turn.
    assert_eq!(env.run(&["task", "cancel", first]).code(), 0);
    env.wait_state(second, "completed");
    env.wait_state(third, "completed");
}

/// REQ-CLI-008 (014c-5), external design §19.5: **a daemon that ended any other way** (here a stop
/// signal, which nobody answers) **leaves its queued tasks `created`, and `status` lists them.**
#[test]
fn req_cli_008_a_daemon_that_ended_another_way_leaves_the_line_created_and_status_lists_it() {
    let Some((env, ids)) = with_a_line(
        "req_cli_008_a_daemon_that_ended_another_way_leaves_the_line_created_and_status_lists_it",
        "1245",
        false,
    ) else {
        return;
    };
    let (first, second) = (&ids[0], &ids[1]);
    // (A stop signal on Unix, which nobody answers; the end of the process on Windows.)
    common::terminate_pid(u32::try_from(env.daemon_pid().unwrap()).unwrap());
    assert!(
        wait_for(Duration::from_secs(60), || {
            daemon_pid_in_registry(&env).is_none()
        }),
        "the daemon ended"
    );
    assert_eq!(env.state(second), "created", "nothing started it");
    let (_, status) = env.json(&["status"]);
    assert!(
        status["created"]
            .as_array()
            .is_some_and(|c| c.iter().any(|t| t.as_str() == Some(second.as_str()))),
        "{status}"
    );
    let text = env.run(&["status"]);
    assert!(
        text.stdout.contains(&format!(
            "task {second} was created and has not started; start it with `mimlys task resume {second}`"
        )),
        "{}",
        text.stdout
    );
    // The one it paused is not "not started": it is `paused`, as `task list` says.
    assert!(!text.stdout.contains(&format!("task {first} was created")));
}

/// REQ-CLI-008 (014c-5), external design §19.5: **`daemon status` counts client processes, by the
/// peer's pid, and says so**, with the connections beside them.
#[test]
fn req_cli_008_status_counts_client_processes_and_the_connections_beside_them() {
    let env = Env::new(&[slow("1246"), complete()]);
    if !full_tier(
        &env,
        "req_cli_008_status_counts_client_processes_and_the_connections_beside_them",
    ) {
        return;
    }
    env.start_daemon();
    // One follower process, which holds a connection for as long as it follows.
    let scope = env.scope();
    let mut follower = env
        .command(&[
            "run",
            "goal",
            "--grant",
            "host_tool:probe",
            "--scope",
            scope.to_str().unwrap(),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    assert!(
        wait_for(Duration::from_secs(60), || sleepers("1246") >= 1),
        "the tool runs"
    );
    let (_, status) = env.json(&["daemon", "status"]);
    let (clients, connections) = (
        status["daemon"]["clients"].as_u64().unwrap(),
        status["daemon"]["connections"].as_u64().unwrap(),
    );
    // The follower and the process that asks: two processes.
    assert_eq!(clients, 2, "{status}");
    assert!(connections >= clients, "{status}");
    let text = env.run(&["daemon", "status"]);
    assert!(
        text.stdout
            .contains("clients: 2 (processes, counted by the peer's pid;"),
        "{}",
        text.stdout
    );
    let _ = follower.kill();
    let _ = follower.wait();
    let (_, tasks) = env.json(&["task", "list"]);
    let id = tasks[0]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(env.run(&["task", "cancel", &id]).code(), 0);
    env.wait_state(&id, "cancelled");
}

/// REQ-CLI-008 (014c-5), external design §19.5, REQ-CLI-005: **`daemon stop` says which action of
/// which task it waits for, and until when at the latest, and says again when the wait is over.**
/// `rypsok.slow`, an external write, runs for 6 s: the stop waits for it, does not interrupt it,
/// and the task is paused after it.
#[test]
fn req_cli_008_stop_says_which_action_it_waits_for_and_until_when_and_again_when_it_ends() {
    let env = Env::with(
        &[
            json!({"decision": "act", "tool": "rypsok.slow", "arguments": {"ms": 6000}}),
            complete(),
        ],
        r#", "rypsok.slow""#,
        "[servers.rypsok.tools.slow]\neffect = \"external_write\"\ntimeout_ms = 60000\n",
    );
    env.start_daemon();
    let id = env.run_detached(&[]);
    // An external write waits for the user's approval, and runs when it is given.
    env.wait_state(&id, "waiting_user");
    assert_eq!(env.run(&["approve", &id, "--detach"]).code(), 0);
    assert!(
        wait_for(Duration::from_secs(60), || {
            event_named(&env.events(&id), "action.started").is_some()
        }),
        "the action runs: {}",
        env.daemon_log()
    );
    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    let says = format!(
        "waits for rypsok.slow, an action of task {id}, to finish: it changes something outside this machine and cannot be undone; it waits until 20"
    );
    assert!(stopped.stderr.contains(&says), "{}", stopped.stderr);
    assert!(
        stopped.stderr.contains("at the latest"),
        "{}",
        stopped.stderr
    );
    let over = format!("the wait for rypsok.slow, an action of task {id}, is over: it finished");
    assert!(stopped.stderr.contains(&over), "{}", stopped.stderr);
    // Said once, and again at the end: the first line comes before the second.
    assert!(stopped.stderr.find(&says) < stopped.stderr.find(&over));
    // It was waited for, never interrupted: the action succeeded and the task is paused after it.
    assert!(stopped.stdout.contains(&format!("paused task {id}")));
    assert_eq!(env.state(&id), "paused");
    let finished: Vec<Value> = env
        .events(&id)
        .into_iter()
        .filter(|e| e["event"] == "action.finished")
        .collect();
    assert_eq!(finished.len(), 1, "{finished:?}");
    assert_eq!(finished[0]["status"], "succeeded", "{finished:?}");
}

/// REQ-MDL-011, REQ-PERS-014 (014c-5), external design §19.5: **`model probe` runs through the
/// daemon that holds the store**, as a request, and answers as it does embedded: the class, which is
/// recorded; nothing of the probe is left; the user's tasks are as they were. Embedded, the daemon's
/// lock would have refused it. (`mutation: model probe not routed through the daemon`)
#[test]
fn req_mdl_011_model_probe_runs_through_the_daemon_that_holds_the_store() {
    let env = Env::new(&[
        json!({"decision": "act", "tool": "replace_in_file", "arguments": {"path": "probe.txt", "find": "red", "replace": "blue"}}),
        complete(),
    ])
    .env("MIMLYS_DAEMON_IDLE_MS", "60000");
    env.start_daemon();
    let scope = env.scope();
    let (code, held) = env.json(&[
        "task",
        "new",
        "mine",
        "--hold",
        "--scope",
        scope.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{held}");
    let mine = held["task"]["task_id"].as_str().unwrap().to_owned();
    let (code, probed) = env.json(&["model", "probe"]);
    assert_eq!(code, 0, "{probed}\n{}", env.daemon_log());
    assert_eq!(probed["probed"][0]["class"], "acts", "{probed}");
    assert_eq!(probed["probed"][0]["backend"], "default", "{probed}");
    // Recorded, as embedded does.
    let record: Value = serde_json::from_str(
        &std::fs::read_to_string(env.data.path().join("data/probe-results.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(record["backends"]["default"]["class"], "acts", "{record}");
    // Nothing of the probe is left, and the user's task is as it was; the daemon serves still.
    let (_, tasks) = env.json(&["task", "list"]);
    let ids: Vec<&str> = tasks
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["task_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [mine.as_str()], "{tasks}");
    let tmp = env.data.path().join("data/tmp");
    let scopes = std::fs::read_dir(&tmp)
        .map(|d| d.flatten().count())
        .unwrap_or(0);
    assert_eq!(scopes, 0, "the probe's scope is removed");
    assert!(env.daemon_pid().is_some(), "the daemon goes on");
}

/// REQ-MDL-011, REQ-SCHED-008 (014c-5): **a probe asked while a task runs in the daemon is refused**,
/// as a second running task is (LIM-X1), naming the one that runs; nothing is made or recorded,
/// and the task goes on.
#[test]
fn req_mdl_011_a_probe_while_a_task_runs_in_the_daemon_is_refused_naming_it() {
    let Some((env, ids)) = with_a_line(
        "req_mdl_011_a_probe_while_a_task_runs_in_the_daemon_is_refused_naming_it",
        "1247",
        false,
    ) else {
        return;
    };
    let first = &ids[0];
    let (code, probed) = env.json(&["model", "probe"]);
    assert_eq!(code, 1, "{probed}");
    assert_eq!(probed["error"]["kind"], "conflict", "{probed}");
    // The task the probe waits behind is `detail.with`, carried across the daemon (RFC 019
    // decision 7).
    assert_eq!(
        probed["error"]["detail"],
        json!({ "with": first }),
        "{probed}"
    );
    assert!(
        probed["error"]["message"]
            .as_str()
            .unwrap()
            .contains(first.as_str()),
        "{probed}"
    );
    assert!(
        !env.data.path().join("data/probe-results.json").exists(),
        "nothing is recorded"
    );
    let scopes = std::fs::read_dir(env.data.path().join("data/tmp"))
        .map(|d| d.flatten().count())
        .unwrap_or(0);
    assert_eq!(scopes, 0, "nothing of the probe is left");
    assert_eq!(env.state(first), "running", "the task goes on");
    assert_eq!(env.run(&["task", "cancel", first]).code(), 0);
}

/// REQ-TASK-012, external design §18 (RFC 019 decision 7): **a daemon that refuses a task on a scope
/// another task holds names that task in `detail.with`,** as the process that holds the store
/// does: the key crosses the daemon in the error's own detail. (`mutation: the served path drops
/// with`)
#[test]
fn req_task_012_served_a_refusal_on_a_held_scope_names_the_holder_in_with() {
    let env = Env::new(&[]);
    env.start_daemon_only();
    let scope = env.scope();
    let (code, held) = env.json(&[
        "task",
        "new",
        "goal",
        "--scope",
        scope.to_str().unwrap(),
        "--hold",
    ]);
    assert_eq!(code, 0, "{held}\n{}", env.daemon_log());
    let holder = held["task"]["task_id"].as_str().unwrap().to_owned();
    let (code, refused) = env.json(&["run", "again", "--scope", scope.to_str().unwrap()]);
    assert_eq!(code, 1, "{refused}\n{}", env.daemon_log());
    assert_eq!(refused["error"]["kind"], "conflict", "{refused}");
    assert_eq!(
        refused["error"]["detail"],
        json!({ "with": holder }),
        "{refused}"
    );
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains(&holder),
        "{refused}"
    );
}

/// REQ-SEC-016, THR-39, external design §19.5 (Windows): **a tool in the AppContainer cannot open
/// the daemon's pipe.** Its token is not the user's SID alone, so the pipe's DACL refuses it by
/// construction: the host tool the task runs (inside the worker's container) is told "permission
/// denied", while the same open by the user's own process works.
#[cfg(windows)]
#[test]
fn req_sec_016_a_tool_in_the_appcontainer_cannot_open_the_daemons_pipe() {
    // The pipe's name is known once the data directory is there; the script names it.
    let env = Env::new(&[]);
    if !full_tier(
        &env,
        "req_sec_016_a_tool_in_the_appcontainer_cannot_open_the_daemons_pipe",
    ) {
        return;
    }
    let data = env.data.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let name = mimlys::daemon::pipe::pipe_name(&data).unwrap().unwrap();
    let script = [
        json!({"decision": "act", "tool": "run_host_tool", "arguments": {"tool": "pipe", "args": ["pipe-connect", name]}}),
        complete(),
    ];
    std::fs::write(
        env.data.path().join("script.json"),
        serde_json::to_string(&script).unwrap(),
    )
    .unwrap();
    env.start_daemon();
    // The user's own process opens it: it is there.
    let own = mimlys_exec::daemon_pipe::PipeStream::connect(&name, Duration::from_secs(10));
    assert!(own.is_ok(), "{:?}", own.err());
    drop(own);
    let id = env.run_detached(&["--grant", "host_tool:pipe"]);
    env.wait_state(&id, "completed");
    let conn = rusqlite::Connection::open(env.data.path().join("data/mimlys.db")).unwrap();
    let mut stmt = conn
        .prepare("select o.record from observations o join actions a on a.action_id = o.action_id where a.task_id = ?1 order by o.rowid")
        .unwrap();
    let seen: Vec<String> = stmt
        .query_map([&id], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert!(
        seen.iter()
            .any(|o| o.contains("pipe-connect failed: permission denied")),
        "the tool in the container was not refused by the pipe: {seen:?}"
    );
    assert!(
        !seen.iter().any(|o| o.contains("pipe-connect connected")),
        "{seen:?}"
    );
}

/// REQ-SCHED-008, external design §19.5 (found by the test of two clients at once, handoff 014d):
/// **two creations at once through one daemon both succeed**: the second waits in line, as a task
/// that starts behind another does. Each used to find the line free and start; LIM-X1 then
/// refused one with `conflict`, or the two wrote the same snapshot object at the same moment.
/// (`mutation: creations not taken one at a time`)
#[test]
fn req_sched_008_two_creations_at_once_through_a_running_daemon_both_succeed() {
    let env = Env::new(&[complete(), complete()]);
    env.start_daemon();
    let scopes: Vec<String> = ["one", "two"]
        .iter()
        .map(|name| {
            let dir = env.data.path().join(name);
            std::fs::create_dir_all(dir.join("src")).unwrap();
            std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
            dir.to_string_lossy().into_owned()
        })
        .collect();
    let results: Vec<common::Bounded> = std::thread::scope(|s| {
        let handles: Vec<_> = scopes
            .iter()
            .map(|scope| {
                let env = &env;
                s.spawn(move || env.run(&["--json", "run", "goal", "--detach", "--scope", scope]))
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for r in &results {
        assert_eq!(r.code(), 0, "{}\n{}", r.stdout, r.stderr);
    }
}

/// The folder of the tools the daemon's configuration declares for `probe`, as `toolchain grant`
/// takes it.
fn tools_dir(env: &Env) -> String {
    tool_in(&env.tools).1.to_string_lossy().into_owned()
}

/// REQ-CONF-008, REQ-PERS-014 (014d-5), external design §19.5: **`toolchain grant` runs through
/// the daemon that holds the store**, and the next task's tool sees it. The daemon starts before
/// anything is granted (on Windows the tool is then unavailable to it, and a grant of it is
/// refused with the reason); the grant is made while it holds the store, is not refused for the
/// lock, and is the daemon's own: a task that starts after it runs the tool. Elsewhere the command
/// says that nothing is needed, and the same task runs.
/// (`mutation: toolchain grant refused for the lock again` fails the grant's exit code;
/// `mutation: the daemon's tools not read again` fails the task's tool, on Windows)
#[test]
fn req_conf_008_a_grant_through_a_daemon_is_seen_by_the_next_tasks_tool() {
    let env = Env::new(&[probe(&["ok"]), complete()]);
    if !full_tier(
        &env,
        "req_conf_008_a_grant_through_a_daemon_is_seen_by_the_next_tasks_tool",
    ) {
        return;
    }
    env.start_daemon_only();
    #[cfg(windows)]
    {
        let scope = env.scope();
        let (code, refused) = env.json(&[
            "run",
            "goal",
            "--detach",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "host_tool:probe",
        ]);
        assert_eq!(code, 1, "{refused}");
        assert!(
            refused.to_string().contains("acl_not_applied"),
            "before the grant the tool is unavailable, and the grant of it says why: {refused}"
        );
    }
    let (code, granted) = env.json(&["toolchain", "grant", &tools_dir(&env), "--yes"]);
    assert_eq!(code, 0, "{granted}\n{}", env.daemon_log());
    assert_eq!(granted["applied"], cfg!(windows), "{granted}");
    let id = env.run_detached(&["--grant", "host_tool:probe"]);
    env.wait_state(&id, "completed");
    let finished: Vec<Value> = env
        .events(&id)
        .into_iter()
        .filter(|e| e["event"] == "action.finished")
        .collect();
    assert!(
        finished.iter().any(|e| e["status"] == "succeeded"),
        "the tool ran in the task that started after the grant: {finished:?}"
    );
    // The daemon was not asked to stop, nor restarted: it is the one that held the store.
    assert!(env.daemon_pid().is_some());
}

/// REQ-CONF-008 (014d-5): **`toolchain revoke` runs through the daemon too**, is not refused for
/// the lock, and a task that starts after it no longer has the tool (Windows: the grant of the
/// tool is refused with the reason again; elsewhere nothing is needed, and it says so).
#[test]
fn req_conf_008_a_revoke_through_a_daemon_withdraws_what_a_grant_gave() {
    let env = Env::new(&[probe(&["ok"]), complete()]);
    env.start_daemon();
    let dir = tools_dir(&env);
    let (code, revoked) = env.json(&["toolchain", "revoke", &dir, "--yes"]);
    assert_eq!(code, 0, "{revoked}\n{}", env.daemon_log());
    assert_eq!(revoked["applied"], cfg!(windows), "{revoked}");
    #[cfg(windows)]
    {
        let scope = env.scope();
        let (code, refused) = env.json(&[
            "run",
            "goal",
            "--detach",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "host_tool:probe",
        ]);
        assert_eq!(code, 1, "{refused}");
        assert!(refused.to_string().contains("acl_not_applied"), "{refused}");
        // And a grant again gives it back, through the same daemon.
        let (code, granted) = env.json(&["toolchain", "grant", &dir, "--yes"]);
        assert_eq!(code, 0, "{granted}");
        let id = env.run_detached(&["--grant", "host_tool:probe"]);
        env.wait_state(&id, "completed");
    }
    assert!(env.daemon_pid().is_some(), "the daemon goes on");
}

/// REQ-CONF-008 (014d-5), external design §19.5: **`toolchain revoke --all` through a daemon stops
/// it first**, as `daemon stop` does, because the permissions it runs its tasks under are what the
/// command removes; it says so before it asks, and ends after the answer. Where the platform has
/// nothing to remove (Linux, macOS) the command says so and the daemon goes on.
#[test]
fn req_conf_008_revoke_all_through_a_daemon_stops_it_first_and_says_so() {
    let env = Env::new(&[complete()]);
    env.start_daemon();
    let pid = env.daemon_pid().expect("a daemon runs");
    let out = env.run(&["toolchain", "revoke", "--all", "--yes"]);
    assert_eq!(
        out.code(),
        0,
        "{}\n{}\n{}",
        out.stdout,
        out.stderr,
        env.daemon_log()
    );
    #[cfg(windows)]
    {
        assert!(
            out.stdout.contains("it stops first"),
            "said with the plan, before the question: {}",
            out.stdout
        );
        assert!(
            out.stdout
                .contains(&format!("the daemon (pid {pid}) stopped")),
            "{}",
            out.stdout
        );
        assert!(
            wait_for(Duration::from_secs(30), || env
                .daemon_pid_quietly()
                .is_none()),
            "the daemon ended after the answer"
        );
        // The next command starts mimlys again, and applies its own entries again.
        let (code, listed) = env.json(&["toolchain", "list"]);
        assert_eq!(code, 0, "{listed}");
    }
    #[cfg(not(windows))]
    {
        assert!(
            out.stdout
                .contains("nothing was changed outside the data directory"),
            "{}",
            out.stdout
        );
        assert_eq!(env.daemon_pid(), Some(pid), "the daemon goes on");
    }
}

/// External design §19.5 (handoff 018g-3, item 4): **`toolchain revoke --all` waits for the store
/// as `daemon stop` does.** The command is held once the daemon that ran it has answered (the
/// debug seam of the stop's wait), the test takes the store as another process does, and the
/// shortened wait runs out: the command fails as `daemon stop` fails, with its words and its
/// fields (`holder_pid`, no `stopped`), and still reports what it removed. (Windows: elsewhere
/// nothing is removed and no daemon stops. A debug build: the seams.)
/// (`mutation: revoke --all does not wait for the store`)
#[cfg(all(windows, debug_assertions))]
#[test]
fn req_conf_008_revoke_all_through_a_daemon_waits_for_the_store_as_daemon_stop_does() {
    let env = Env::new(&[complete()]);
    env.start_daemon();
    let pid = env.daemon_pid().expect("a daemon runs");
    let held = env.data.path().join("stop-held");
    let mut revoke = env.command(&["--json", "toolchain", "revoke", "--all", "--yes"]);
    revoke
        .env("MIMLYS_HOLD_STOP_BEFORE_WAIT", &held)
        .env("MIMLYS_DAEMON_STOP_WAIT_MS", "1000");
    let out = std::thread::scope(|s| {
        let running = s.spawn(|| run_bounded(&mut revoke, env.data.path()));
        assert!(
            wait_for(Duration::from_secs(120), || held.exists()
                || running.is_finished()),
            "no answer from the daemon:\n{}",
            env.daemon_log()
        );
        // Taken once the daemon has released it, and kept past the command's wait.
        let _store = held
            .exists()
            .then(|| common::holding::Holding::embedded(&env.data.path().join("data")));
        let _ = std::fs::remove_file(&held);
        running.join().expect("the command ran")
    });
    assert_eq!(
        out.code(),
        1,
        "{}\n{}\n{}",
        out.stdout,
        out.stderr,
        env.daemon_log()
    );
    let report: Value = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(report["daemon"]["pid"], pid, "{report}");
    assert_eq!(
        report["daemon"]["holder_pid"],
        std::process::id(),
        "{report}"
    );
    assert!(report["daemon"].get("stopped").is_none(), "{report}");
    assert_eq!(report["error"]["kind"], "unavailable", "{report}");
    assert_eq!(report["error"]["detail"]["component"], "daemon", "{report}");
    let message = report["error"]["message"].as_str().unwrap();
    assert!(
        message.contains(&format!("process {}", std::process::id())),
        "{message}"
    );
    assert_eq!(report["profile_deleted"], true, "{report}");
}

/// External design §19.5 (handoff 018g-4, item 5): **the text of `toolchain revoke --all` with the
/// store held still does not say that the daemon stopped,** as its `--json` does not. The command
/// is held and the store taken as in the test above. (Windows, and a debug build, as above.)
/// (`mutation: a held store's stop says stopped in text`)
#[cfg(all(windows, debug_assertions))]
#[test]
fn req_conf_008_revoke_all_with_the_store_held_does_not_say_the_daemon_stopped_in_text() {
    let env = Env::new(&[complete()]);
    env.start_daemon();
    let pid = u32::try_from(env.daemon_pid().expect("a daemon runs")).unwrap();
    let held = env.data.path().join("stop-held");
    let mut revoke = env.command(&["toolchain", "revoke", "--all", "--yes"]);
    revoke
        .env("MIMLYS_HOLD_STOP_BEFORE_WAIT", &held)
        .env("MIMLYS_DAEMON_STOP_WAIT_MS", "1000");
    let out = std::thread::scope(|s| {
        let running = s.spawn(|| run_bounded(&mut revoke, env.data.path()));
        assert!(
            wait_for(Duration::from_secs(120), || held.exists()
                || running.is_finished()),
            "no answer from the daemon:\n{}",
            env.daemon_log()
        );
        let _store = held
            .exists()
            .then(|| common::holding::Holding::embedded(&env.data.path().join("data")));
        let _ = std::fs::remove_file(&held);
        running.join().expect("the command ran")
    });
    assert_eq!(out.code(), 1, "{}\n{}", out.stdout, out.stderr);
    assert!(
        !out.stdout.contains(&mimlys::messages::daemon_stopped(pid)),
        "{}",
        out.stdout
    );
    assert!(
        out.stderr
            .contains(&format!("process {}", std::process::id())),
        "it names the holder: {}",
        out.stderr
    );
}

/// REQ-CONF-008 (014d-5), external design §4: **a `toolchain revoke` sent once more after the
/// connection broke is answered with what the first one did.** The daemon applies it and cuts the
/// connection before the answer (the seam of the repeat); the client sends it again under the same
/// id and is told that the permission was removed, not that the directory held none, which a
/// second revoke would say. (Windows: elsewhere no request is made.)
/// (`mutation: the daemon's remembered answers not used`)
#[cfg(windows)]
#[test]
fn req_conf_008_a_revoke_sent_again_after_a_break_says_what_the_first_did() {
    let env = Env::new(&[complete()]).env("MIMLYS_DAEMON_CUT_ANSWER", "toolchain_revoke");
    env.start_daemon();
    let (code, revoked) = env.json(&["toolchain", "revoke", &tools_dir(&env), "--yes"]);
    assert_eq!(code, 0, "{revoked}\n{}", env.daemon_log());
    assert_eq!(
        revoked["applied"], true,
        "the first revoke removed it; the repeat says so: {revoked}"
    );
}

/// A transport to the daemon of `env`, as the client of a command makes it (the registry's
/// directory, the data directory and the configuration the daemon was started with).
fn socket_to(env: &Env) -> std::sync::Arc<mimlys::daemon::transport::Socket> {
    let loaded = mimlys::config::Config::load(Some(&env.config)).expect("the configuration loads");
    let data_dir = loaded.config.data_dir().expect("a data directory");
    mimlys::daemon::transport::Socket::new(env.registry.path(), data_dir, loaded)
}

/// How many times the daemon's log says that a `toolchain` request arrived under `id`.
fn arrivals(env: &Env, id: &mimlys_core::ids::RequestId) -> usize {
    let id = id.to_string();
    env.daemon_log()
        .lines()
        .filter(|l| l.contains("a toolchain request arrived") && l.contains(&id))
        .count()
}

/// REQ-CONF-008, REQ-ARCH-004 (014e, item 1; the lead's mutation of 014d-5): **`toolchain revoke
/// --all` is never sent twice.** The daemon applies it and cuts the connection before the answer
/// (the seam of the repeat), as a connection that broke after the request took effect. The client
/// does not send it again, whatever the platform (the daemon stops as it runs it where there is
/// something to remove), and says that the permissions may or may not be removed and to run the
/// command again, which removes exactly what is left. The daemon's log says that it arrived once.
/// (Every platform: the request is made through the transport, as the command makes it where a
/// container exists; elsewhere the daemon answers that nothing is needed.)
/// (`mutation: revoke --all sent again`: the log says it arrived twice, and where the daemon
/// still answers, the repeat is answered and the client says nothing was lost)
#[test]
fn req_conf_008_revoke_all_cut_after_it_was_sent_is_not_sent_again() {
    use mimlys::client::Transport;
    use mimlys::daemon::wire::ToolchainRequest;
    let env = Env::new(&[complete()]).env("MIMLYS_DAEMON_CUT_ANSWER", "toolchain_revoke_all");
    env.start_daemon();
    let socket = socket_to(&env);
    let id = mimlys_core::ids::RequestId::new(&mimlys_core::ids::SystemIds);
    let answered = socket
        .toolchain(id, &ToolchainRequest::RevokeAll)
        .expect("the transport to a daemon runs the request itself");
    let said = match answered {
        Err(e) => e.to_string(),
        Ok(answer) => panic!("the answer was cut, and a repeat answered {answer:?}"),
    };
    assert!(
        said.contains("run `mimlys toolchain revoke --all` again")
            && said.contains("may or may not be removed"),
        "the client says what is not known and what to do: {said}"
    );
    assert!(
        wait_for(Duration::from_secs(30), || arrivals(&env, &id) >= 1),
        "the daemon logs the request: {}",
        env.daemon_log()
    );
    assert_eq!(
        arrivals(&env, &id),
        1,
        "it arrived once, and was not sent again: {}",
        env.daemon_log()
    );
}

/// REQ-ARCH-004, REQ-CONF-008 (014e, item 1): **beside it, a `toolchain revoke <path>` whose
/// answer was cut is sent again once, under the same id**, and is answered with what the first one
/// did (the daemon keeps the answer by the id). The log says that it arrived twice, both times
/// under the one id, and the answer is the first's: on Windows the permission was removed, not
/// "held none", which a second revoke would say; elsewhere nothing is needed.
/// (`mutation: a revoke not sent again` and `mutation: the repeat under a new id` fail the
/// arrivals under the id; `mutation: the daemon's remembered answers not used` fails the answer
/// on Windows)
#[test]
fn req_arch_004_a_revoke_cut_after_it_was_sent_is_sent_again_once_under_the_same_id() {
    use mimlys::client::Transport;
    use mimlys::daemon::wire::{ToolchainAnswer, ToolchainRequest};
    let env = Env::new(&[complete()]).env("MIMLYS_DAEMON_CUT_ANSWER", "toolchain_revoke");
    env.start_daemon();
    let socket = socket_to(&env);
    let id = mimlys_core::ids::RequestId::new(&mimlys_core::ids::SystemIds);
    let answer = socket
        .toolchain(
            id,
            &ToolchainRequest::Revoke {
                path: tools_dir(&env),
            },
        )
        .expect("the transport to a daemon runs the request itself")
        .unwrap_or_else(|e| panic!("the repeat was answered, not failed: {e}"));
    let expected = if cfg!(windows) {
        ToolchainAnswer::Revoked { held: true }
    } else {
        ToolchainAnswer::NotNeeded
    };
    assert_eq!(answer, expected, "the first one's answer");
    assert!(
        wait_for(Duration::from_secs(30), || arrivals(&env, &id) >= 2),
        "the daemon logs both arrivals under the one id: {}",
        env.daemon_log()
    );
    assert_eq!(
        arrivals(&env, &id),
        2,
        "once, and once more: {}",
        env.daemon_log()
    );
}

/// The `task.line_changed` events of a task, in the order they were written.
fn line_events(env: &Env, id: &str) -> Vec<Value> {
    env.events(id)
        .into_iter()
        .filter(|e| e["event"] == "task.line_changed")
        .collect()
}

/// The names of a task's events, in order, for the places a line event stands in.
fn event_names(env: &Env, id: &str) -> Vec<String> {
    env.events(id)
        .iter()
        .map(|e| e["event"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// `metrics` of a task (`Some`) or of every task (`None`): `(line_wait_ms, line_waits)`.
fn line_metrics(env: &Env, task: Option<&str>) -> (u64, u64) {
    let mut args = vec!["metrics"];
    if let Some(task) = task {
        args.extend(["--task", task]);
    }
    let (code, metrics) = env.json(&args);
    assert_eq!(code, 0, "{metrics}");
    (
        metrics["line_wait_ms"].as_u64().expect("line_wait_ms"),
        metrics["line_waits"].as_u64().expect("line_waits"),
    )
}

/// REQ-SCHED-008, REQ-OBS-001, REQ-OBS-009 (014e, item 1b.1), external design §17.1, §19.5:
/// **a task that waits in the daemon's line says so, and says that it started.** The second task
/// joins the line behind the first (`waiting`, naming it), and when the first leaves `running`
/// it starts (`started`, with how long it waited), in that order, the start after the task's own
/// change to `running`. `metrics` counts that one wait, per task and over all tasks.
/// (`mutation: the event not written when a task joins the line` fails the `waiting` of this
/// test, of the next, and of the one after; `mutation: the event not written when a task starts`
/// fails the `started` here)
#[test]
fn req_sched_008_a_task_that_waits_in_line_records_that_it_waited_and_that_it_started() {
    let Some((env, ids)) = with_a_line(
        "req_sched_008_a_task_that_waits_in_line_records_that_it_waited_and_that_it_started",
        "1247",
        false,
    ) else {
        return;
    };
    let (first, second) = (&ids[0], &ids[1]);
    // The wait is recorded as it begins, naming the task ahead.
    let begun = line_events(&env, second);
    assert_eq!(begun.len(), 1, "one event while it waits: {begun:?}");
    assert_eq!(begun[0]["state"], "waiting", "{begun:?}");
    assert_eq!(begun[0]["behind"], first.as_str(), "{begun:?}");
    assert!(begun[0].get("waited_ms").is_none(), "{begun:?}");
    // (No request id: the request that put it in line is applied later, and an event that
    // carried its id would make the runtime take it for one applied already.)
    assert!(begun[0].get("request_id").is_none(), "{begun:?}");
    assert_eq!(
        line_metrics(&env, Some(second)),
        (0, 0),
        "a wait that has not ended is not counted"
    );
    // The first leaves `running`; the second starts and completes.
    assert_eq!(env.run(&["task", "cancel", first]).code(), 0);
    env.wait_state(second, "completed");
    let line = line_events(&env, second);
    assert_eq!(line.len(), 2, "{line:?}");
    assert_eq!(line[1]["state"], "started", "{line:?}");
    assert!(line[1].get("behind").is_none(), "{line:?}");
    let waited = line[1]["waited_ms"].as_u64().expect("how long it waited");
    assert!(waited > 0, "it waited for the first: {line:?}");
    let at = |e: &Value| {
        mimlys_core::clock::Instant::parse(e["at"].as_str().unwrap())
            .unwrap()
            .unix_millis()
    };
    // The wait is what lies between the two events, to within the few milliseconds the second
    // is written after the end of the wait and the first is written after its beginning.
    let between = at(&line[1]) - at(&line[0]);
    assert!(
        (between - i64::try_from(waited).unwrap()).abs() < 1000,
        "the wait is what lies between the two events: {between} ms, {waited} ms: {line:?}"
    );
    let names = event_names(&env, second);
    let position = |name: &str| names.iter().position(|n| n == name).unwrap();
    let running = names
        .iter()
        .enumerate()
        .skip(position("task.line_changed"))
        .find(|(_, n)| *n == "task.state_changed")
        .map(|(i, _)| i)
        .expect("its change to running");
    assert!(
        position("task.line_changed") < running
            && running
                < names
                    .iter()
                    .rposition(|n| n == "task.line_changed")
                    .unwrap(),
        "waiting, then running, then started: {names:?}"
    );
    // One wait, counted by the task and over all tasks (the first never waited).
    assert_eq!(line_metrics(&env, Some(second)), (waited, 1));
    assert_eq!(line_metrics(&env, None), (waited, 1));
    assert_eq!(line_metrics(&env, Some(first)), (0, 0));
}

/// REQ-SCHED-008, REQ-OBS-001, REQ-OBS-009 (014e, item 1b.1): **a task taken out of the line says
/// that it left**, with how long it waited, and is counted. A task that was created held and is
/// resumed into the line joins it by the other way (`task resume`), and a cancel takes it out.
/// (`mutation: the event not written when a task joins the line` fails the `waiting` here too,
/// for the resume's way in)
#[test]
fn req_sched_008_a_task_taken_out_of_the_line_records_that_it_left() {
    let Some((env, ids)) = with_a_line(
        "req_sched_008_a_task_taken_out_of_the_line_records_that_it_left",
        "1248",
        false,
    ) else {
        return;
    };
    let first = &ids[0];
    // A task created held, then resumed while the first runs: it waits behind it.
    let other = env.data.path().join("held");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("c.txt"), "c\n").unwrap();
    let (code, made) = env.json(&[
        "task",
        "new",
        "held",
        "--hold",
        "--scope",
        other.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{made}");
    let held = made["task"]["task_id"].as_str().unwrap().to_owned();
    assert_eq!(
        line_events(&env, &held).len(),
        0,
        "a task that is only created has no wait"
    );
    let resumed = env.run(&["task", "resume", &held, "--detach"]);
    assert_eq!(resumed.code(), 0, "{}\n{}", resumed.stdout, resumed.stderr);
    assert!(
        resumed
            .stderr
            .contains(&format!("queued behind task {first}, running since")),
        "{}",
        resumed.stderr
    );
    let begun = line_events(&env, &held);
    assert_eq!(begun.len(), 1, "{begun:?}");
    assert_eq!(begun[0]["state"], "waiting", "{begun:?}");
    assert_eq!(begun[0]["behind"], first.as_str(), "{begun:?}");
    // A cancel takes it out of the line.
    assert_eq!(env.run(&["task", "cancel", &held]).code(), 0);
    let line = line_events(&env, &held);
    assert_eq!(line.len(), 2, "{line:?}");
    assert_eq!(line[1]["state"], "left", "{line:?}");
    assert!(line[1]["waited_ms"].as_u64().is_some(), "{line:?}");
    assert!(
        !line.iter().any(|e| e["state"] == "started"),
        "it never started: {line:?}"
    );
    assert_eq!(env.state(&held), "cancelled");
    assert_eq!(env.state(first), "running", "the first goes on");
    let waited = line[1]["waited_ms"].as_u64().unwrap();
    assert_eq!(line_metrics(&env, Some(&held)), (waited, 1));
    // The first goes, and nothing is left in the line to start.
    assert_eq!(env.run(&["task", "cancel", first]).code(), 0);
}

/// REQ-CLI-008, REQ-OBS-001 (014e, item 1b.1): **a daemon that stops says, for each task that
/// waited in its line, that it left**, as the one it lists as not started. (`mutation: the event
/// not written when the line is emptied by a stop`)
#[test]
fn req_cli_008_stop_records_that_the_tasks_in_line_left_it() {
    let Some((env, ids)) = with_a_line(
        "req_cli_008_stop_records_that_the_tasks_in_line_left_it",
        "1249",
        true,
    ) else {
        return;
    };
    let (second, third) = (&ids[1], &ids[2]);
    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    for task in [second, third] {
        let line = line_events(&env, task);
        let states: Vec<&str> = line.iter().map(|e| e["state"].as_str().unwrap()).collect();
        assert_eq!(states, ["waiting", "left"], "{task}: {line:?}");
        assert!(line[1]["waited_ms"].as_u64().is_some(), "{line:?}");
        assert_eq!(env.state(task), "created", "nothing started it");
    }
}
