//! M6b tests (RFC 011 §3, §7; REQ-TEST-013, REQ-CONF-004 … 008) over the
//! probe tool (`mimlys-probe-tool`) on Windows: every clause inside a host
//! tool running in the AppContainer and the job, the tree killed as one, the
//! honest probe, the argument rules, the dependency step, the reversible
//! toolchain permissions, and, when a rustup toolchain is installed under
//! the profile, the demonstration of external design §23. Windows only: the
//! Linux suite is `m6a_host_tools.rs`.
#![cfg(windows)]

mod common;

use common::run_bounded;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

fn probe_tool() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mimlys-probe-tool"))
}

/// A directory outside the read set: beside, not beneath, the worker's directory.
fn outside() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m6b-outside");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("secret.txt"), "s").unwrap();
    // Without the verbatim prefix: it is an argument of the probe tool.
    let dir = dir.canonicalize().unwrap();
    PathBuf::from(dir.to_string_lossy().trim_start_matches(r"\\?\"))
}

/// The observations of a task, in order, from the store under `data`.
fn observations_in(data: &Path, task_id: &str) -> Vec<Value> {
    let conn = rusqlite::Connection::open(data.join("data/mimlys.db")).unwrap();
    let mut stmt = conn
        .prepare("select o.record from observations o join actions a on a.action_id = o.action_id where a.task_id = ?1 order by o.rowid")
        .unwrap();
    stmt.query_map([task_id], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| serde_json::from_str(&r.unwrap()).unwrap())
        .collect()
}

/// A short account of each observation: exit code, termination, both streams.
fn account(obs: &[Value]) -> String {
    obs.iter()
        .map(|o| {
            format!(
                "exit {} termination {} stdout {:?} stderr {:?}",
                o["payload"]["exit_code"],
                o["payload"]["termination"],
                o["stdout"].as_str().unwrap_or(""),
                o["stderr"].as_str().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const BUILTIN: &str = r#""read_file", "write_file", "replace_in_file", "list_dir", "search_files", "delete_path", "run_script", "run_wasm""#;

/// Who may run a runtime in this binary, and who may remove every profile. `toolchain revoke --all`
/// removes every container profile of mimlys's on the machine (RFC 022 decision 13), the profiles
/// of the runtimes other tests of this binary have running included: a test that runs it holds
/// the lock alone, and every `Env` holds it shared (a thread holds it once, whatever number of
/// `Env`s it makes). It runs only on CI, or where `MIMLYS_TEST_REVOKE_ALL` is set, because it
/// deletes the profiles of the person's own data directories too.
static PROFILES: std::sync::RwLock<()> = std::sync::RwLock::new(());

thread_local! {
    static SHARED: std::cell::RefCell<(usize, Option<std::sync::RwLockReadGuard<'static, ()>>)> =
        const { std::cell::RefCell::new((0, None)) };
    static ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A runtime of this test is alive.
struct Shared;

impl Shared {
    fn take() -> Self {
        SHARED.with(|held| {
            let mut held = held.borrow_mut();
            if held.0 == 0 && !ALONE.get() {
                held.1 = Some(PROFILES.read().unwrap_or_else(|e| e.into_inner()));
            }
            held.0 += 1;
        });
        Shared
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        SHARED.with(|held| {
            let mut held = held.borrow_mut();
            held.0 -= 1;
            if held.0 == 0 {
                held.1 = None;
            }
        });
    }
}

/// No other runtime of this binary runs while this is held.
struct Alone(#[allow(dead_code)] std::sync::RwLockWriteGuard<'static, ()>);

impl Drop for Alone {
    fn drop(&mut self) {
        ALONE.set(false);
    }
}

/// The lock of a test that removes every profile, taken before its first `Env`; `None` (and the
/// test says so) where it may not run.
fn every_profile(test: &str) -> Option<Alone> {
    if std::env::var_os("CI").is_none() && std::env::var_os("MIMLYS_TEST_REVOKE_ALL").is_none() {
        common::skip(
            test,
            "`revoke --all` removes every profile of mimlys's, the person's own included: set MIMLYS_TEST_REVOKE_ALL to run it",
        );
        return None;
    }
    let guard = PROFILES.write().unwrap_or_else(|e| e.into_inner());
    ALONE.set(true);
    Some(Alone(guard))
}

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
    extra_env: Vec<(String, String)>,
    /// A folder of its own holding a copy of the probe tool: the tools are not
    /// beside the worker, so (RFC 017) their folder is declared and granted.
    tools: tempfile::TempDir,
    _runtime: Shared,
}

impl Env {
    /// The probe tool declared as `probe` (offline, a 10 s deadline so that
    /// the tree-kill test runs through the deadline), `strict` and `fetch`
    /// (the dependency step); `run_host_tool` is visible through the tasks'
    /// `host_tool` grants.
    fn new(script: &[Value], extra: &str) -> Self {
        let tools = tempfile::tempdir().unwrap();
        let tools_dir = plain(tools.path());
        let tool = PathBuf::from(&tools_dir).join(probe_tool().file_name().unwrap());
        std::fs::copy(probe_tool(), &tool).unwrap();
        let data = tempfile::tempdir().unwrap();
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
[logging]
level = "debug"
{extra}
[policy.profiles.workspace]
tools = [{builtin}]
[host_tools.probe]
command = {tool:?}
read_paths = [{tools_dir:?}]
allowed_args = ["ok", "cwd", "read", "write", "remove", "connect", "env", "setsid-sleep", "fork", "alloc", "open-rights", "fs-cycle", "exit", "stdin-read", "list", "fill"]
arg_pattern = "[A-Za-z0-9_./:=~\\\\-]+"
allow_paths = true
max_args = 3
effect = "workspace_write"
timeout_ms = 10000
env = {{ PROBE_OK = "1" }}
[host_tools.strict]
command = {tool:?}
read_paths = [{tools_dir:?}]
allowed_args = ["ok"]
arg_pattern = "[a-z]+"
max_args = 3
effect = "workspace_write"
timeout_ms = 20000
[host_tools.plain]
command = {tool:?}
read_paths = [{tools_dir:?}]
allowed_args = ["ok", "read"]
arg_pattern = ".+"
max_args = 3
effect = "workspace_write"
timeout_ms = 20000
[host_tools.plain_paths]
command = {tool:?}
read_paths = [{tools_dir:?}]
allowed_args = ["ok", "read"]
arg_pattern = ".+"
allow_paths = true
max_args = 3
effect = "workspace_write"
timeout_ms = 20000
[host_tools.fetch]
command = {tool:?}
read_paths = [{tools_dir:?}]
allowed_args = ["ok", "connect"]
arg_pattern = "[A-Za-z0-9_.:]+"
max_args = 2
effect = "external_read"
timeout_ms = 20000
network = true
"#,
            data = data.path().join("data").to_string_lossy(),
            script = script_path.to_string_lossy(),
            builtin = BUILTIN,
            tool = tool.to_string_lossy(),
            tools_dir = tools_dir,
        );
        std::fs::write(&config, text).unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
            extra_env: vec![],
            tools,
            _runtime: Shared::take(),
        }
    }

    /// Grants the container the folder of the tools (`toolchain grant`), as a
    /// user does for a declared toolchain directory: until then the tools are
    /// unavailable (REQ-CONF-008). The folder is small and the grant cheap.
    fn ready(self) -> Self {
        self.grant_tools();
        self
    }

    /// [`Env::ready`] without consuming the environment.
    fn grant_tools(&self) {
        let dir = plain(self.tools.path());
        let (code, granted) = self.json(&["toolchain", "grant", &dir, "--yes"]);
        assert_eq!(code, 0, "{granted}");
    }

    fn env(mut self, key: &str, value: &str) -> Self {
        self.extra_env.push((key.into(), value.into()));
        self
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            .env("MIMLYS_TEST_SECRET", "operator-secret-value-1234")
            .stdin(std::process::Stdio::null());
        for (k, v) in &self.extra_env {
            cmd.env(k, v);
        }
        cmd
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = run_bounded(&mut self.command(args), self.data.path());
        // The runtime's log, shown with a failing test.
        eprintln!("--- mimlys {args:?}\n{}", out.stderr);
        (out.code(), out.stdout, out.stderr)
    }

    /// The rejected decisions of a task: `code: reason`, in order.
    fn rejections(&self, id: &str) -> Vec<String> {
        self.events(id)
            .iter()
            .filter(|e| e["event"] == "decision.rejected")
            .map(|e| format!("{}: {}", e["code"], e["reason"]))
            .collect()
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        let value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
        (code, value)
    }

    fn scope(&self) -> PathBuf {
        let dir = self.data.path().join("scope");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
        dir
    }

    fn tree(&self, id: &str) -> PathBuf {
        self.data
            .path()
            .join("data/workspaces")
            .join(id)
            .join("tree")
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

    fn observations(&self, id: &str) -> Vec<Value> {
        observations_in(self.data.path(), id)
    }
}

fn strict(args: &[&str]) -> Value {
    json!({"decision": "act", "tool": "run_host_tool", "arguments": {"tool": "strict", "args": args}})
}

fn plain_tool(args: &[&str]) -> Value {
    json!({"decision": "act", "tool": "run_host_tool", "arguments": {"tool": "plain", "args": args}})
}

fn plain_paths_tool(args: &[&str]) -> Value {
    json!({"decision": "act", "tool": "run_host_tool", "arguments": {"tool": "plain_paths", "args": args}})
}

fn probe(args: &[&str]) -> Value {
    json!({"decision": "act", "tool": "run_host_tool", "arguments": {"tool": "probe", "args": args}})
}

fn complete() -> Value {
    json!({"decision": "complete", "summary": "done"})
}

fn stdout_of(observation: &Value) -> String {
    observation["stdout"].as_str().unwrap_or("").to_owned()
}

fn exit_code_of(observation: &Value) -> i64 {
    observation["payload"]["exit_code"].as_i64().unwrap_or(-99)
}

/// The clause table as `status` reports it, by word → state.
fn clauses(env: &Env) -> (String, std::collections::BTreeMap<String, Value>) {
    let (_, status) = env.json(&["status"]);
    let tier = status["tier"]
        .as_str()
        .unwrap_or_else(|| panic!("no tier in {status}"))
        .to_owned();
    let map = status["clauses"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    (tier, map)
}

/// Whether a process id is alive (`tasklist` lists it).
fn alive(pid: &str) -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).contains(pid)
}

/// REQ-TEST-013 / RFC 011 §3: for every clause the probe reports enforced,
/// the forbidden thing fails as expected inside a host tool, and the
/// allowed thing works.
/// REQ-PLAT-003 (Windows, M6b): the tier is `full` and every mandatory clause
/// is `enforced` (asserted, not skipped).
#[test]
fn m6b_clauses_hold_inside_a_host_tool() {
    let outside = outside();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let env = Env::new(
        &[
            probe(&["ok"]),
            probe(&["cwd"]),
            probe(&["read", outside.join("secret.txt").to_str().unwrap()]),
            probe(&["write", outside.join("w.txt").to_str().unwrap()]),
            probe(&["write", "inside.txt"]),
            probe(&["connect", &format!("127.0.0.1:{port}")]),
            probe(&["env", "MIMLYS_TEST_SECRET"]),
            probe(&["env", "PROBE_OK"]),
            probe(&["fork", "100"]),
            probe(&["alloc", "3000"]),
            complete(),
        ],
        "",
    )
    .ready();
    let (tier, table) = clauses(&env);
    eprintln!("tier {tier}; clauses {table:?}");
    assert_eq!(
        tier, "full",
        "the Windows backend holds every mandatory clause: {table:?}"
    );
    for clause in [
        "filesystem",
        "network",
        "termination",
        "privilege",
        "memory",
        "count",
    ] {
        assert_eq!(table[clause]["state"], "enforced", "{clause}: {table:?}");
    }
    assert_eq!(table["filesystem"]["primitive"], "appcontainer");
    assert_eq!(table["termination"]["primitive"], "job_object");
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "probe the clauses",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert_eq!(
        obs.len(),
        10,
        "rejections {:?}\n{}",
        env.rejections(&id),
        account(&obs)
    );
    assert_eq!(exit_code_of(&obs[0]), 0, "{}", stdout_of(&obs[0]));
    assert_eq!(stdout_of(&obs[0]).trim(), "ok");
    // Both canonical: the temporary directory may be spelled in its short form.
    assert_eq!(
        Path::new(stdout_of(&obs[1]).trim())
            .canonicalize()
            .map(|p| p.to_string_lossy().to_lowercase())
            .unwrap_or_else(|_| stdout_of(&obs[1])),
        env.tree(&id)
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .to_lowercase(),
        "cwd is the workspace tree"
    );
    // F: outside the read set, no read and no write; inside the workspace, a write.
    assert!(
        stdout_of(&obs[2]).contains("read failed"),
        "{}",
        stdout_of(&obs[2])
    );
    assert!(
        stdout_of(&obs[3]).contains("write failed"),
        "{}",
        stdout_of(&obs[3])
    );
    assert_eq!(stdout_of(&obs[4]).trim(), "wrote");
    assert!(env.tree(&id).join("inside.txt").is_file());
    assert!(!outside.join("w.txt").exists());
    // N: no network capability (the listener is alive and would accept).
    assert!(
        stdout_of(&obs[5]).contains("connect failed"),
        "{}",
        stdout_of(&obs[5])
    );
    drop(listener);
    // E: the operator's variable is absent; the declared one is present.
    assert!(stdout_of(&obs[6]).contains("MIMLYS_TEST_SECRET unset"));
    assert!(stdout_of(&obs[7]).contains("PROBE_OK=1"));
    // C: the job's process limit stops the hundred.
    assert_ne!(
        exit_code_of(&obs[8]),
        0,
        "the active process limit bounds the tree: {}",
        stdout_of(&obs[8])
    );
    // M: the job's memory limit ends the allocation.
    assert_ne!(
        exit_code_of(&obs[9]),
        0,
        "3000 MiB above LIM-H2 ends the tool: {}",
        stdout_of(&obs[9])
    );
}

/// REQ-CONF-009 / RFC 011 §3 (K): a tool that starts a detached child in a
/// new process group and sleeps is terminated with its whole tree when its
/// deadline passes; the job forbids breakaway, so the child dies with it.
#[test]
fn m6b_deadline_kills_the_whole_tree() {
    let env = Env::new(&[probe(&["setsid-sleep", "60"]), complete()], "").ready();
    let (tier, _) = clauses(&env);
    assert_eq!(tier, "full");
    let scope = env.scope();
    let started = std::time::Instant::now();
    let (code, value) = env.json(&[
        "run",
        "sleep then die",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    let elapsed = started.elapsed();
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert!(
        elapsed < std::time::Duration::from_secs(40),
        "the deadline of 10 s ended the tool: the run took {:.1} s; task {}\n{}",
        elapsed.as_secs_f64(),
        value["task"],
        account(&obs)
    );
    assert_eq!(
        obs[0]["payload"]["termination"],
        "deadline",
        "{}",
        account(&obs)
    );
    let child = stdout_of(&obs[0])
        .lines()
        .find_map(|l| l.strip_prefix("child "))
        .map(str::trim)
        .map(str::to_owned)
        .unwrap_or_else(|| panic!("no child pid in {}", stdout_of(&obs[0])));
    // The detached child sleeps for 60 s, of which the run took at least the
    // tool's 10 s deadline: it is gone because the job ended it, and a slow
    // machine is given up to 30 s to do so, which is less than it has left to
    // live (a state, not a short pause).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while alive(&child) && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        !alive(&child),
        "the detached child {child} is gone with the job"
    );
}

/// REQ-TEST-013 / RFC 011 §5: an injected failure of a mandatory clause
/// makes the tier `core` with the reason, and `run_host_tool` is neither
/// listed nor accepted.
#[test]
fn m6b_probe_is_honest_and_fails_closed() {
    let env = Env::new(&[probe(&["ok"]), complete()], "")
        .env("MIMLYS_PROBE_FAIL", "F")
        .ready();
    let (tier, table) = clauses(&env);
    assert_eq!(tier, "core");
    assert_eq!(table["filesystem"]["state"], "unavailable");
    assert!(
        table["filesystem"]["reason"]
            .as_str()
            .unwrap()
            .contains("injected")
    );
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "try",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let rejected: Vec<String> = env
        .events(&id)
        .iter()
        .filter(|e| e["event"] == "decision.rejected")
        .map(|e| e["code"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(rejected, ["unknown_tool"]);
}

/// REQ-CONF-006 / RFC 011 §6: literals and pattern matches pass; an
/// unlisted flag, a path, too many arguments and an undeclared tool are
/// `denied`, and the task goes on between them.
#[test]
fn m6b_argument_rules_are_enforced() {
    let env = Env::new(
        &[
            strict(&["ok"]),
            strict(&["--all"]),
            strict(&["cwd"]),
            strict(&["read", "../x"]),
            strict(&["env"]),
            strict(&["ok", "a", "b", "c"]),
            strict(&["env", "home"]),
            json!({"decision": "act", "tool": "run_host_tool", "arguments": {"tool": "undeclared"}}),
            complete(),
        ],
        "",
    ).ready();
    let (tier, _) = clauses(&env);
    assert_eq!(tier, "full");
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "args",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:strict",
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let rejected: Vec<String> = env
        .events(&id)
        .iter()
        .filter(|e| e["event"] == "decision.rejected")
        .map(|e| e["code"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        rejected,
        ["denied", "denied", "denied", "denied"],
        "rejections {:?}; task {}\n{}",
        env.rejections(&id),
        value["task"],
        account(&env.observations(&id))
    );
}

/// REQ-CONF-007 / RFC 011 §8: the dependency step runs in its own worker
/// with the internet client capability and is `external_read`; the offline
/// tool in the same task has no network. (An AppContainer cannot reach
/// loopback without an administrator's exemption, so the step's reach is
/// shown by its capability, not by a local listener.)
#[test]
fn m6b_dependency_step_is_external_read() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let env = Env::new(
        &[
            json!({"decision": "act", "tool": "run_host_tool", "arguments": {"tool": "fetch", "args": ["ok"]}}),
            probe(&["connect", &format!("127.0.0.1:{port}")]),
            complete(),
        ],
        "",
    ).ready();
    let (tier, _) = clauses(&env);
    assert_eq!(tier, "full");
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "fetch then probe",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
        "--grant",
        "host_tool:fetch",
    ]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert_eq!(stdout_of(&obs[0]).trim(), "ok");
    assert!(
        stdout_of(&obs[1]).contains("connect failed"),
        "the offline tool cannot: {}",
        stdout_of(&obs[1])
    );
    let effects: Vec<String> = env
        .events(&id)
        .iter()
        .filter(|e| e["event"] == "action.authorized")
        .filter_map(|e| e["effect"].as_str().map(str::to_owned))
        .collect();
    assert!(
        effects.is_empty() || effects[0] == "external_read",
        "the dependency step is external_read: {effects:?}"
    );
    let (_, status) = env.json(&["status"]);
    let fetch = status["host_tools"]
        .as_array()
        .map(|a| {
            a.iter()
                .any(|t| t["name"] == "fetch" && t["network"] == true)
        })
        .unwrap_or(true);
    assert!(fetch, "{status}");
}

/// REQ-CONF-008 / RFC 011 §7: a declared path without the container's
/// permission makes its tool unavailable with `acl_not_applied` and a grant
/// for it is refused with the reason; `toolchain grant` applies the
/// permission reversibly and `revoke` leaves the directory's permissions as
/// they were.
#[test]
fn m6b_toolchain_permissions_are_reversible_and_gate_tools() {
    let toolchain = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(toolchain.path().join("bin")).unwrap();
    let dir = toolchain.path().canonicalize().unwrap();
    let dir_text = dir.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
    // The tool lies in the toolchain directory, which is what gates it (RFC 017: a
    // command is judged against the declarations, not against where mimlys lives).
    let gated_tool = Path::new(&dir_text)
        .join("bin")
        .join(probe_tool().file_name().unwrap());
    std::fs::copy(probe_tool(), &gated_tool).unwrap();
    let env = Env::new(
        &[probe(&["ok"]), complete()],
        &format!(
            "[host_tools.gated]\ncommand = {:?}\nallowed_args = [\"ok\"]\nmax_args = 1\neffect = \"workspace_write\"\nread_paths = [{:?}]\n",
            gated_tool.to_string_lossy(),
            dir_text
        ),
    );
    let before = Command::new("icacls")
        .arg(&dir_text)
        .output()
        .unwrap()
        .stdout;
    let (_, status) = env.json(&["status"]);
    let gated = status["host_tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "gated")
        .cloned()
        .unwrap_or_else(|| panic!("{status}"));
    assert!(
        gated["unavailable"]
            .as_str()
            .is_some_and(|r| r.starts_with("acl_not_applied")),
        "{gated}"
    );
    let scope = env.scope();
    let (code, refused) = env.json(&[
        "run",
        "use the gated tool",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:gated",
    ]);
    assert_eq!(code, 1, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("toolchain grant"),
        "{refused}"
    );
    let (code, granted) = env.json(&["toolchain", "grant", &dir_text, "--yes"]);
    assert_eq!(code, 0, "{granted}");
    assert_eq!(granted["applied"], true);
    let granted_acl = Command::new("icacls")
        .arg(&dir_text)
        .output()
        .unwrap()
        .stdout;
    eprintln!(
        "--- icacls before\n{}--- icacls after grant\n{}",
        String::from_utf8_lossy(&before),
        String::from_utf8_lossy(&granted_acl)
    );
    let (_, listed) = env.json(&["toolchain", "list"]);
    let entry = listed["host_tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "gated")
        .cloned()
        .unwrap();
    assert!(entry["unavailable"].is_null(), "{listed}");
    let (code, revoked) = env.json(&["toolchain", "revoke", &dir_text, "--yes"]);
    assert_eq!(code, 0, "{revoked}");
    let after = Command::new("icacls")
        .arg(&dir_text)
        .output()
        .unwrap()
        .stdout;
    // The entries are what they were. The write marks the descriptor
    // auto-inherited, after which icacls prints `(I)` on the inherited
    // entries (their flag was set before the write too); the marker is not
    // compared.
    assert_eq!(
        String::from_utf8_lossy(&before).replace("(I)", ""),
        String::from_utf8_lossy(&after).replace("(I)", ""),
        "revoke leaves the permissions as they were"
    );
    // mimlys's own directories cannot be revoked here (the temporary directory
    // carries the container's read entry; the workspaces carry none of it).
    let tmp = env.data.path().join("data/tmp");
    let (code, refused) = env.json(&["toolchain", "revoke", tmp.to_str().unwrap(), "--yes"]);
    assert_eq!(code, 1, "{refused}");
}

/// What `icacls` prints of a path, exactly (the `(I)` marker too: a write sets it).
fn icacls_exact(path: &str) -> String {
    let out = Command::new("icacls").arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// REQ-CONF-006, A-06 (handoff 011o-4, item 1): `toolchain grant` refuses the
/// data directory, a path inside it and an ancestor of it, naming the entry
/// and the data directory, and writes nothing to them; a sibling of the data
/// directory is granted.
#[test]
fn req_conf_006_toolchain_grant_refuses_the_data_directory_and_what_covers_it() {
    let env = Env::new(&[probe(&["ok"]), complete()], "");
    let sibling = env.data.path().join("toolchain-beside-the-data");
    std::fs::create_dir_all(&sibling).unwrap();
    let sibling_text = plain(&sibling);
    // The sibling is accepted (and opens the application, which makes the data directory).
    let (code, granted) = env.json(&["toolchain", "grant", &sibling_text, "--yes"]);
    assert_eq!(code, 0, "{granted}");
    assert_eq!(granted["applied"], true, "{granted}");
    let data = env.data.path().join("data");
    std::fs::create_dir_all(data.join("workspaces")).unwrap();
    // The data directory as the configuration spells it (the message does not resolve it).
    let data_text = data.to_string_lossy().into_owned();
    for (path, words) in [
        (data.clone(), "is the data directory"),
        (data.join("workspaces"), "is inside the data directory"),
        (env.data.path().to_path_buf(), "contains the data directory"),
    ] {
        let text = plain(&path);
        let before = icacls_exact(&text);
        let (code, refused) = env.json(&["toolchain", "grant", &text, "--yes"]);
        assert_eq!(code, 1, "{refused}");
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains(words), "{message}");
        assert!(
            message.contains(&data_text),
            "the data directory: {message}"
        );
        assert_eq!(icacls_exact(&text), before, "nothing was written to {text}");
    }
    // And through a different spelling of the same directory.
    let upper = data_text.to_uppercase();
    let (code, refused) = env.json(&["toolchain", "grant", &upper, "--yes"]);
    assert_eq!(code, 1, "{refused}");
    // The sibling is revoked again: the directory is as it was.
    let (code, revoked) = env.json(&["toolchain", "revoke", &sibling_text, "--yes"]);
    assert_eq!(code, 0, "{revoked}");
    assert_eq!(revoked["applied"], true, "{revoked}");
}

/// REQ-CONF-008 (handoff 011o-4, item 3): `toolchain revoke` of a directory
/// on which the container holds no entry says so (`applied: false`, reason
/// `no_entry`) and leaves the directory's permissions exactly as they were,
/// the inherited marker included (the descriptor was not written); after a
/// grant it removes the entry, as before.
#[test]
fn req_conf_008_toolchain_revoke_of_a_path_without_an_entry_says_it_held_none() {
    let env = Env::new(&[probe(&["ok"]), complete()], "");
    let dir = env.data.path().join("never-granted");
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(dir.join("bin").join("tool.txt"), "x").unwrap();
    let text = plain(&dir);
    let before = icacls_exact(&text);
    let before_file = icacls_exact(&plain(&dir.join("bin").join("tool.txt")));
    let (code, value) = env.json(&["toolchain", "revoke", &text, "--yes"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["applied"], false, "{value}");
    assert_eq!(value["reason"], "no_entry", "{value}");
    let (code, stdout, _) = env.run(&["toolchain", "revoke", &text, "--yes"]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("held no permission"), "{stdout}");
    assert_eq!(
        icacls_exact(&text),
        before,
        "the directory is exactly as it was"
    );
    assert_eq!(
        icacls_exact(&plain(&dir.join("bin").join("tool.txt"))),
        before_file,
        "what lies beneath is exactly as it was"
    );
    let (code, granted) = env.json(&["toolchain", "grant", &text, "--yes"]);
    assert_eq!(code, 0, "{granted}");
    let (code, revoked) = env.json(&["toolchain", "revoke", &text, "--yes"]);
    assert_eq!(code, 0, "{revoked}");
    assert_eq!(revoked["applied"], true, "{revoked}");
    // And once more: nothing left to remove.
    let (code, again) = env.json(&["toolchain", "revoke", &text, "--yes"]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["reason"], "no_entry", "{again}");
}

/// External design §23, M6b: `cargo test --offline` of a native project,
/// with a path dependency, under every mandatory clause; the model fixes
/// the failing test and the completion check verifies it. Runs when a
/// rustup toolchain is installed under the user's profile; the toolchain
/// directories receive the container's permission first.
#[test]
fn m6b_demonstration_cargo_test_offline() {
    let home = directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .unwrap();
    let cargo = home.join(".cargo").join("bin").join("cargo.exe");
    if !cargo.is_file() || !home.join(".rustup").is_dir() {
        common::skip(
            "m6b_demonstration_cargo_test_offline",
            &format!("no rustup toolchain under {}", home.display()),
        );
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let scope = data.path().join("project");
    std::fs::create_dir_all(scope.join("src")).unwrap();
    std::fs::create_dir_all(scope.join("arith/src")).unwrap();
    std::fs::write(scope.join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\narith = { path = \"arith\" }\n\n[workspace]\nmembers = [\"arith\"]\n").unwrap();
    std::fs::write(
        scope.join("arith/Cargo.toml"),
        "[package]\nname = \"arith\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        scope.join("arith/src/lib.rs"),
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n",
    )
    .unwrap();
    std::fs::write(scope.join("src/lib.rs"), "pub fn total(xs: &[i32]) -> i32 { xs.iter().fold(0, |acc, x| arith::add(acc, *x)) - 1 }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn sums() { assert_eq!(super::total(&[1, 2, 3]), 6); }\n}\n").unwrap();
    let script = data.path().join("script.json");
    let act = |tool: &str, args: Value| json!({"decision": "act", "tool": tool, "arguments": args});
    std::fs::write(&script, serde_json::to_string(&[
        act("run_host_tool", json!({"tool": "cargo_test"})),
        act("replace_in_file", json!({"path": "src/lib.rs", "find": ") - 1 }", "replace": ") }"})),
        act("run_host_tool", json!({"tool": "cargo_test"})),
        json!({"decision": "complete", "summary": "the off-by-one is gone and the test passes"}),
    ]).unwrap()).unwrap();
    // REQ-CONF-011: the toolchain's own directory, never `.cargo` as a whole
    // (`credentials.toml` lives there); `toolchain grant` refuses the latter.
    let cargo_home = home
        .join(".cargo")
        .join("bin")
        .to_string_lossy()
        .into_owned();
    let rustup_home = home.join(".rustup").to_string_lossy().into_owned();
    let config = data.path().join("config.toml");
    std::fs::write(
        &config,
        format!(
            r#"config_version = 2
[runtime]
data_dir = {data:?}
[backends.default]
kind = "fake"
script = {script:?}
[logging]
level = "debug"
[policy.profiles.workspace]
tools = [{builtin}]
[host_tools.cargo_test]
command = {cargo:?}
args = ["test", "--offline"]
allowed_args = ["--lib"]
max_args = 1
effect = "workspace_write"
timeout_ms = 600000
read_paths = [{cargo_home:?}, {rustup_home:?}]
env = {{ RUSTUP_HOME = {rustup_home:?}, RUSTUP_TOOLCHAIN = "stable" }}
"#,
            data = data.path().join("data").to_string_lossy(),
            script = script.to_string_lossy(),
            builtin = BUILTIN,
            cargo = cargo.to_string_lossy(),
        ),
    )
    .unwrap();
    let registry = common::Registry::new();
    let run = |args: &[&str]| {
        let mut cmd = common::mimlys_in(&registry);
        cmd.arg("--config")
            .arg(&config)
            .arg("--json")
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            .stdin(std::process::Stdio::null());
        let out = run_bounded(&mut cmd, data.path());
        eprintln!("--- mimlys {args:?}\n{}", out.stderr);
        let value: Value = serde_json::from_str(out.stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr));
        (out.code(), value)
    };
    for dir in [&cargo_home, &rustup_home] {
        let (code, value) = run(&["toolchain", "grant", dir, "--yes"]);
        assert_eq!(code, 0, "{value}");
    }
    let (_, status) = run(&["status"]);
    assert_eq!(status["tier"], "full", "{status}");
    let started = std::time::Instant::now();
    let (code, value) = run(&[
        "run",
        "the test in src/lib.rs fails: fix it",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:cargo_test",
        "--completion-check",
        &json!({"tool": "run_host_tool", "arguments": {"tool": "cargo_test"}}).to_string(),
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap_or_default();
    let obs = observations_in(data.path(), id);
    // Current Windows refuses an AppContainer the NUL device, which cargo
    // opens for every rustc it starts (M6b report §4): the fact is stated,
    // not hidden, and the demonstration is not claimed on this machine.
    let nul = obs.iter().find(|o| {
        o["stderr"]
            .as_str()
            .is_some_and(|s| s.contains("NUL device"))
    });
    if let Some(o) = nul {
        common::skip(
            "m6b_demonstration_cargo_test_offline",
            &format!(
                "cargo cannot open the NUL device inside the AppContainer on this Windows: {}",
                o["stderr"]
            ),
        );
    } else {
        assert_eq!(
            value["task"]["state"],
            "completed",
            "task {}\n{}",
            value["task"],
            account(&obs)
        );
        assert_eq!(value["task"]["completion"], "verified", "{value}");
        eprintln!(
            "m6b demonstration: completed{{verified}} in {:.2} s",
            started.elapsed().as_secs_f64()
        );
    }
    for dir in [&cargo_home, &rustup_home] {
        let (code, value) = run(&["toolchain", "revoke", dir, "--yes"]);
        assert_eq!(code, 0, "{value}");
    }
}

// ---------------------------------------------------------------------
// Handoff 011e (REQ-CONF-008): `toolchain revoke --all`, removing every
// trace before an uninstall.
// ---------------------------------------------------------------------

/// `icacls` of a directory, compared without the `(I)` marker as the rest of
/// this suite does (a write marks the descriptor auto-inherited).
fn icacls(path: &Path) -> String {
    let out = Command::new("icacls").arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout).replace("(I)", "")
}

/// A directory path without the verbatim prefix, as a string.
fn plain(path: &Path) -> String {
    path.canonicalize()
        .unwrap()
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned()
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// REQ-CONF-008: after mimlys has started (its own entries) and two
/// `toolchain grant`s, `revoke --all --yes` exits 0 and leaves every touched
/// directory as it was before mimlys first ran; the worker's directory no
/// longer mentions the container; the container profile and the record file
/// are gone.
#[test]
fn req_conf_008_revoke_all_leaves_the_directories_as_they_were() {
    let Some(_every_profile) =
        every_profile("req_conf_008_revoke_all_leaves_the_directories_as_they_were")
    else {
        return;
    };
    let tc_a = tempfile::tempdir().unwrap();
    let tc_b = tempfile::tempdir().unwrap();
    let (a, b) = (plain(tc_a.path()), plain(tc_b.path()));
    // The worker is a private copy: the suite's shared `mimlys-worker.exe` has the entries
    // of every test running at the same moment, so its list could not be compared.
    let install = tempfile::tempdir().unwrap();
    let folder = PathBuf::from(plain(install.path())).join("mimlys");
    std::fs::create_dir_all(&folder).unwrap();
    let worker = folder.join("mimlys-worker.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_mimlys-worker"), &worker).unwrap();
    let worker_dir = folder.as_path();
    let env = Env::new(&[], "").env("MIMLYS_WORKER_BIN", worker.to_str().unwrap());
    let data = env.data.path().join("data");
    let own = ["workspaces", "tmp", "interpreters"].map(|d| data.join(d));
    // The data directory is owner-only before anything is in it (REQ-WS-001):
    // the directories below inherit that, and it is what they were before
    // the container's entries. (Created with the temporary directory's
    // inheritance instead, they would change at mimlys's first start, when
    // the data directory is protected, and that is not what this test is
    // about.)
    mimlys_exec::confine::create_private_dir(&data).unwrap();
    for d in &own {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut dirs: Vec<PathBuf> = own.to_vec();
    dirs.push(PathBuf::from(&a));
    dirs.push(PathBuf::from(&b));
    let before: Vec<String> = dirs.iter().map(|d| icacls(d)).collect();
    // The worker is admitted as a file (RFC 017): the file's list and its
    // directory's list, as they are before mimlys has run.
    let worker_before = icacls(&worker);
    let worker_dir_before = icacls(worker_dir);
    // The first start applies mimlys's own entries and creates the profile.
    let (code, listed) = env.json(&["toolchain", "list"]);
    assert_eq!(code, 0, "{listed}");
    let sid = listed["container"]["sid"].as_str().unwrap().to_owned();
    let profile = listed["container"]["profile"].as_str().unwrap().to_owned();
    for dir in [&a, &b] {
        let (code, v) = env.json(&["toolchain", "grant", dir, "--yes"]);
        assert_eq!(code, 0, "{v}");
    }
    assert_ne!(icacls(&own[1]), before[1], "mimlys's own entry is in force");
    assert_ne!(icacls(Path::new(&a)), before[3], "the grant is in force");
    let on_worker = icacls(&worker);
    assert!(
        on_worker.contains(&sid),
        "the worker's file carries the container:\n{on_worker}"
    );
    for line in on_worker.lines().filter(|l| l.contains(&sid)) {
        assert!(
            !line.contains("(OI)") && !line.contains("(CI)"),
            "the file's entry is not inherited by anything: {line}"
        );
    }
    assert!(
        !icacls(worker_dir).contains(&sid),
        "the worker's directory carries no entry of the container (RFC 017)"
    );
    let packages = std::env::var("LOCALAPPDATA")
        .map(|l| PathBuf::from(l).join("Packages").join(&profile))
        .unwrap();
    let profile_folder_existed = packages.exists();

    let (code, report) = env.json(&["toolchain", "revoke", "--all", "--yes"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["failed"].as_array().unwrap().len(), 0, "{report}");
    assert_eq!(report["profile_deleted"], true, "{report}");
    assert_eq!(report["record_deleted"], true, "{report}");
    let removed: Vec<String> = report["removed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["path"].as_str().unwrap().to_owned())
        .collect();
    // The workspaces carry none of the container's entries any more (handoff
    // 011o: each task's directories carry the task's own), so they are not listed.
    for dir in dirs
        .iter()
        .skip(1)
        .map(|d| plain(d))
        .chain(std::iter::once(plain(&worker)))
    {
        assert!(
            removed.iter().any(|r| same(r, &dir)),
            "{dir} is on the list: {removed:?}"
        );
    }
    for (dir, was) in dirs.iter().zip(&before) {
        eprintln!("--- icacls {}\n{}", dir.display(), icacls(dir));
        assert_eq!(
            &icacls(dir),
            was,
            "{} is as it was before mimlys",
            dir.display()
        );
    }
    assert_eq!(
        icacls(&worker),
        worker_before,
        "the worker's file is as it was before mimlys"
    );
    assert_eq!(
        icacls(worker_dir),
        worker_dir_before,
        "and so is its directory, which mimlys never wrote"
    );
    assert!(
        !data.join("toolchain-acls.json").exists(),
        "the record is gone"
    );
    if profile_folder_existed {
        assert!(
            !packages.exists(),
            "the profile's folder {} is gone",
            packages.display()
        );
    }
}

/// REQ-CONF-008: an entry whose record is lost is found by the scan of the
/// declared read paths and removed.
#[test]
fn req_conf_008_revoke_all_finds_entries_without_a_record() {
    let Some(_every_profile) =
        every_profile("req_conf_008_revoke_all_finds_entries_without_a_record")
    else {
        return;
    };
    let toolchain = tempfile::tempdir().unwrap();
    let a = plain(toolchain.path());
    let gated_tool = Path::new(&a).join(probe_tool().file_name().unwrap());
    std::fs::copy(probe_tool(), &gated_tool).unwrap();
    let env = Env::new(
        &[],
        &format!(
            "[host_tools.gated]\ncommand = {:?}\nallowed_args = [\"ok\"]\nmax_args = 1\neffect = \"workspace_write\"\nread_paths = [{:?}]\n",
            gated_tool.to_string_lossy(),
            a
        ),
    );
    let before = icacls(Path::new(&a));
    let (code, v) = env.json(&["toolchain", "grant", &a, "--yes"]);
    assert_eq!(code, 0, "{v}");
    assert_ne!(icacls(Path::new(&a)), before, "the grant is in force");
    std::fs::remove_file(env.data.path().join("data/toolchain-acls.json")).unwrap();
    let (code, report) = env.json(&["toolchain", "revoke", "--all", "--yes"]);
    assert_eq!(code, 0, "{report}");
    let found = report["removed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| same(e["path"].as_str().unwrap(), &a))
        .unwrap_or_else(|| panic!("{a} was not found: {report}"));
    assert_eq!(found["found_by"], "scan", "{report}");
    assert_eq!(found["source"], "user", "{report}");
    assert_eq!(
        icacls(Path::new(&a)),
        before,
        "removed although the record was lost"
    );
}

/// REQ-CONF-008: without `--yes` and without a terminal nothing is removed
/// and the message names `--yes`; with it the JSON has the documented shape.
#[test]
fn req_conf_008_revoke_all_asks_and_reports() {
    let Some(_every_profile) = every_profile("req_conf_008_revoke_all_asks_and_reports") else {
        return;
    };
    let env = Env::new(&[], "");
    let (code, refused) = env.json(&["toolchain", "revoke", "--all"]);
    assert_eq!(code, 1, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("--yes"),
        "{refused}"
    );
    let (code, report) = env.json(&["toolchain", "revoke", "--all", "--yes"]);
    assert_eq!(code, 0, "{report}");
    for key in ["removed", "failed", "profile_deleted", "record_deleted"] {
        assert!(report.get(key).is_some(), "{key} in {report}");
    }
    for entry in report["removed"].as_array().unwrap() {
        assert!(entry["path"].is_string() && entry["source"].is_string());
        assert!(matches!(
            entry["found_by"].as_str(),
            Some("record" | "scan")
        ));
    }
}

/// REQ-CONF-008 (RFC 022 decision 13): every data directory a runtime starts in makes a container
/// profile. A demo removes its own when it ends, and `toolchain revoke --all` removes every profile
/// of mimlys's, whichever directory made it, and lists what it removed; a profile of another
/// program is never touched. The test reads the folders the system keeps the profiles in, and it
/// runs only where there is no profile of mimlys's yet: `revoke --all` deletes the person's own.
#[test]
fn req_conf_008_no_profile_of_mimlys_outlives_a_demo_or_a_revoke_all() {
    let Some(_every_profile) =
        every_profile("req_conf_008_no_profile_of_mimlys_outlives_a_demo_or_a_revoke_all")
    else {
        return;
    };
    use mimlys_exec::confine::windows::{delete_profile, ensure_profile, mimlys_profiles};
    let foreign = "other-program-req-conf-008";
    ensure_profile(foreign).expect("a profile of another program");
    let env = Env::new(&[], "");
    let (code, stdout, stderr) = env.run(&["status"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    // The directory a demo is started from gets a profile of its own with the first demo (seen on
    // CI: the profile that stayed after two demos was named by that directory, and was the same
    // after each; it is the directory's, not a demo's, and `revoke --all` removes it). The first
    // demo is run before the list is taken, so that the list holds it.
    let env_profile = mimlys_exec::confine::windows::profile_name(env.data.path());
    let data_profile = mimlys_exec::confine::windows::profile_name(&env.data.path().join("data"));
    let (code, stdout, stderr) = env.run(&["demo", "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let own = mimlys_profiles();
    // Two demos, each in a fresh directory of its own: each ends with nothing of its profile.
    let mut said = Vec::new();
    let mut after_each = Vec::new();
    for _ in 0..2 {
        let (code, stdout, stderr) = env.run(&["demo", "--yes"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        said.push(stdout);
        after_each.push(
            mimlys_profiles()
                .into_iter()
                .filter(|name| !own.contains(name))
                .collect::<Vec<_>>(),
        );
    }
    // The system may list the folder of a deleted profile for a moment longer.
    for _ in 0..25 {
        if mimlys_profiles() == own {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let left: Vec<String> = mimlys_profiles()
        .into_iter()
        .filter(|name| !own.contains(name))
        .collect();
    if !left.is_empty() {
        // What made the profile that stayed: a demo kept, and the profile each of its directories
        // would be named by, of those that now exist.
        let before_kept = mimlys_profiles();
        let (_, kept) = env.json(&["demo", "--yes", "--keep"]);
        let dir = PathBuf::from(kept["demo_dir"].as_str().unwrap_or_default());
        let now = mimlys_profiles();
        let made: Vec<&String> = now.iter().filter(|n| !before_kept.contains(n)).collect();
        let named: Vec<(String, bool)> = ["", "data", "project"]
            .iter()
            .map(|sub| {
                let path = dir.join(sub);
                let name = mimlys_exec::confine::windows::profile_name(&path);
                (format!("{}: {name}", path.display()), now.contains(&name))
            })
            .collect();
        // Which directory names the profile that stayed: every directory of the test's tree and of
        // the places a runtime could read a name from, each by the name it would give.
        let mut candidates: Vec<PathBuf> = vec![
            std::env::temp_dir(),
            PathBuf::from(env!("CARGO_BIN_EXE_mimlys-worker"))
                .parent()
                .unwrap()
                .to_path_buf(),
        ];
        for var in ["LOCALAPPDATA", "APPDATA", "USERPROFILE"] {
            if let Some(dir) = std::env::var_os(var) {
                candidates.push(PathBuf::from(&dir));
                candidates.push(PathBuf::from(&dir).join("mimlys"));
            }
        }
        let mut walk = vec![(env.data.path().to_path_buf(), 0)];
        while let Some((dir, depth)) = walk.pop() {
            candidates.push(dir.clone());
            if depth < 4 {
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    if entry.path().is_dir() {
                        walk.push((entry.path(), depth + 1));
                    }
                }
            }
        }
        let named_by: Vec<String> = candidates
            .iter()
            .filter(|dir| dir.is_dir())
            .filter(|dir| mimlys_exec::confine::windows::profile_name(dir) == left[0])
            .map(|dir| dir.display().to_string())
            .collect();
        let deleted = delete_profile(&left[0]);
        panic!(
            "a demo's profile goes with its directory: {left:?} stay (the data directory's own is \
             {env_profile}, the real one {data_profile}); new after each demo: {after_each:?}; a \
             kept demo made {made:?}; its directories: {named:?}; the directories that name it: \
             {named_by:?}; deleting the first that stayed: {deleted:?}; what the demos said: {said:?}"
        );
    }
    // A second data directory tried once: its profile is another's, and stays until `revoke --all`.
    let other = Env::new(&[], "");
    let (code, stdout, stderr) = other.run(&["demo", "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let both = mimlys_profiles();
    assert!(both.len() > own.len(), "{own:?} then {both:?}");

    // The command names each profile it removes, its own and the other directory's.
    let (code, text, stderr) = env.run(&["toolchain", "revoke", "--all", "--yes"]);
    assert_eq!(code, 0, "{text}\n{stderr}");
    for name in &both {
        assert!(text.contains(name.as_str()), "{name} is named in:\n{text}");
    }
    assert!(
        mimlys_profiles().is_empty(),
        "no profile of mimlys's is left: {:?}",
        mimlys_profiles()
    );
    // The other program's profile was never touched.
    let packages =
        std::path::Path::new(&std::env::var_os("LOCALAPPDATA").unwrap()).join("Packages");
    let foreign_left = packages.join(foreign).exists();
    let _ = delete_profile(foreign);
    assert!(
        foreign_left,
        "a profile of another program is never touched"
    );
}

// ---------------------------------------------------------------------
// Handoff 011f (REQ-CONF-008, LIM-O7): the writers of one directory's
// permissions wait for one another and never write on a stale base.
// ---------------------------------------------------------------------

/// REQ-CONF-008, THR-36: two installations (two data directories, two
/// containers) start and grant the same directory at the same moment. Both
/// start with their own entries on the worker's directory (shared by both,
/// as it is by the whole suite), then both grant a directory holding many
/// files, so that each write lasts. Afterwards both containers' entries are
/// on both directories (`icacls`) and both containers run the probe tool: a
/// writer waits for the other (LIM-O7) instead of replacing its entry with
/// one built on a base read before the other's write landed.
#[test]
fn req_conf_008_concurrent_grants_keep_both_entries() {
    let shared = tempfile::tempdir().unwrap();
    for i in 0..300 {
        std::fs::write(shared.path().join(format!("f{i:03}.txt")), "x").unwrap();
    }
    let shared_text = plain(shared.path());
    let envs = [
        Env::new(&[probe(&["ok"]), complete()], ""),
        Env::new(&[probe(&["ok"]), complete()], ""),
    ];
    let barrier = std::sync::Barrier::new(envs.len());
    // Both runtimes' first start and their grant, at once.
    let results: Vec<(i32, Value)> = std::thread::scope(|scope| {
        let handles: Vec<_> = envs
            .iter()
            .map(|env| {
                let (barrier, shared_text) = (&barrier, &shared_text);
                scope.spawn(move || {
                    barrier.wait();
                    env.json(&["toolchain", "grant", shared_text, "--yes"])
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (code, v) in &results {
        assert_eq!(*code, 0, "{v}");
        assert_eq!(v["applied"], true, "{v}");
    }
    let worker = Path::new(env!("CARGO_BIN_EXE_mimlys-worker"));
    let on_shared = icacls(Path::new(&shared_text));
    let on_worker = icacls(worker);
    for env in &envs {
        let (code, listed) = env.json(&["toolchain", "list"]);
        assert_eq!(code, 0, "{listed}");
        let sid = listed["container"]["sid"].as_str().unwrap().to_owned();
        assert!(
            on_shared.contains(&sid),
            "{sid} is on the granted directory:\n{on_shared}"
        );
        assert!(
            on_worker.contains(&sid),
            "{sid} is on the worker's file:\n{on_worker}"
        );
    }
    // Each container still runs the probe tool: its entries are in force.
    for env in &envs {
        env.grant_tools();
        let scope = env.scope();
        let (code, value) = env.json(&[
            "run",
            "probe",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "host_tool:probe",
        ]);
        assert_eq!(code, 0, "{value}");
        assert_eq!(value["task"]["state"], "completed", "{value}");
        let id = value["task"]["task_id"].as_str().unwrap().to_owned();
        let obs = env.observations(&id);
        assert_eq!(obs.len(), 1, "{}", account(&obs));
        assert_eq!(exit_code_of(&obs[0]), 0, "{}", account(&obs));
        assert_eq!(stdout_of(&obs[0]).trim(), "ok");
    }
}

// ---------------------------------------------------------------------
// Handoff 017 (RFC 017; REQ-CONF-008, REQ-CONF-011): the worker is admitted
// by its file, with an entry that nothing inherits.
// ---------------------------------------------------------------------

/// REQ-CONF-008, RFC 017: the worker's file entry is first-class. It is on
/// record as mimlys's own (`runtime`), listed by `toolchain list` as applied
/// (read back from the file), its directory is neither listed nor written, and
/// `toolchain revoke` refuses it by hand with the reason, as it does mimlys's
/// own directories.
#[test]
fn req_conf_008_the_worker_file_entry_is_recorded_listed_and_kept() {
    // A command that writes applies mimlys's own entries; `toolchain list` only reads (REQ-PERS-013).
    let env = Env::new(&[], "").ready();
    let worker_path = Path::new(env!("CARGO_BIN_EXE_mimlys-worker"));
    let worker = plain(worker_path);
    let worker_dir = plain(worker_path.parent().unwrap());
    let dir_before = icacls(worker_path.parent().unwrap());
    let (code, listed) = env.json(&["toolchain", "list"]);
    assert_eq!(code, 0, "{listed}");
    let entries = listed["container"]["entries"].as_array().unwrap();
    let recorded = entries
        .iter()
        .find(|e| same(e["path"].as_str().unwrap(), &worker))
        .unwrap_or_else(|| panic!("the worker's file is not on record: {listed}"));
    assert_eq!(recorded["source"], "runtime", "{recorded}");
    assert_eq!(recorded["access"], "read", "{recorded}");
    assert!(
        !entries
            .iter()
            .any(|e| same(e["path"].as_str().unwrap(), &worker_dir)),
        "the worker's directory is not on record: {listed}"
    );
    let read_set = listed["read_set"].as_array().unwrap();
    let in_set = read_set
        .iter()
        .find(|e| same(e["path"].as_str().unwrap(), &worker))
        .unwrap_or_else(|| panic!("the worker's file is not in the read set: {listed}"));
    assert_eq!(in_set["applied"], true, "read back from the file: {in_set}");
    assert!(
        !read_set
            .iter()
            .any(|e| same(e["path"].as_str().unwrap(), &worker_dir)),
        "the worker's directory is not in the read set: {listed}"
    );
    assert_eq!(
        icacls(worker_path.parent().unwrap()),
        dir_before,
        "mimlys wrote nothing on the worker's directory"
    );
    let (code, refused) = env.json(&["toolchain", "revoke", &worker, "--yes"]);
    assert_eq!(code, 1, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("one of mimlys's own"),
        "{refused}"
    );
    let (_, again) = env.json(&["toolchain", "list"]);
    let still = again["read_set"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| same(e["path"].as_str().unwrap(), &worker))
        .unwrap();
    assert_eq!(still["applied"], true, "the refused revoke changed nothing");
}

/// REQ-CONF-011, RFC 017, measurement 2: an install whose folder is private to
/// the user (a folder under the user's profile, not the runner's `target`),
/// with a file beside the worker. Only the worker's file carries the
/// container's entry: the container starts the worker from it and runs a
/// tool, the folder has no entry, and the neighbouring file is refused inside
/// the container.
#[test]
fn req_conf_011_a_worker_in_a_private_folder_runs_with_only_its_file_admitted() {
    let install = tempfile::tempdir().unwrap();
    let folder = PathBuf::from(plain(install.path())).join("mimlys");
    std::fs::create_dir_all(&folder).unwrap();
    let worker = folder.join("mimlys-worker.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_mimlys-worker"), &worker).unwrap();
    let neighbour = folder.join("neighbour.txt");
    std::fs::write(&neighbour, "a file beside the worker").unwrap();
    let read = |p: &Path| probe(&["read", p.to_str().unwrap()]);
    let env = Env::new(&[read(&worker), read(&neighbour), complete()], "")
        .env("MIMLYS_WORKER_BIN", worker.to_str().unwrap())
        .ready();
    let before = icacls(&folder);
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "read the neighbour",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert_eq!(obs.len(), 2, "{}", account(&obs));
    assert!(
        stdout_of(&obs[0]).starts_with("read ") && !stdout_of(&obs[0]).contains("failed"),
        "the worker's file is readable: {}",
        account(&obs)
    );
    assert!(
        stdout_of(&obs[1]).contains("read failed"),
        "the neighbour is refused: {}",
        account(&obs)
    );
    let (_, listed) = env.json(&["toolchain", "list"]);
    let sid = listed["container"]["sid"].as_str().unwrap().to_owned();
    assert!(
        icacls(&worker).contains(&sid),
        "the worker's file carries the container"
    );
    assert!(
        !icacls(&folder).contains(&sid),
        "its folder does not:\n{}",
        icacls(&folder)
    );
    assert_eq!(icacls(&folder), before, "the folder was not written");
}

/// Handoff 017, measurement 4 (a report, not a gate): how long mimlys's first
/// writing command takes on this runner, which applies its own entries (the
/// profile, the data directories, the worker) and one `toolchain grant` of a
/// small folder. (`toolchain list` only reads and applies nothing: REQ-PERS-013.)
/// Before RFC 017 the entry on the worker's directory propagated over the shared
/// `target\debug`; now the worker's file takes one entry that nothing inherits.
/// The number goes to the log (`FIRST_START_MS`); the bound is only a guard
/// against a hang.
#[test]
fn req_conf_008_first_start_time_is_reported() {
    let env = Env::new(&[], "");
    let small = tempfile::tempdir().unwrap();
    let dir = plain(small.path());
    let started = std::time::Instant::now();
    let (code, granted) = env.json(&["toolchain", "grant", &dir, "--yes"]);
    let elapsed = started.elapsed();
    assert_eq!(code, 0, "{granted}");
    eprintln!("FIRST_START_MS={}", elapsed.as_millis());
    assert!(elapsed < std::time::Duration::from_secs(120), "{elapsed:?}");
}

// ---------------------------------------------------------------------
// Handoff 011n (release 0.11, phase 1): the container's rights on the
// workspaces, the upgrade from the entry of 0.10, the record's refusal.
// ---------------------------------------------------------------------

/// The container's SID bytes for an installation, from `toolchain list`.
fn container_sid(env: &Env) -> Vec<u8> {
    let (_, listed) = env.json(&["toolchain", "list"]);
    let profile = listed["container"]["profile"].as_str().unwrap().to_owned();
    mimlys_exec::confine::windows::derive_sid(&profile).expect("the container's SID")
}

/// REQ-CONF-008, REQ-CONF-006 (A-23, scope of 0.11): a host tool in its task's
/// workspace creates, writes, appends, renames, replaces, makes read-only and
/// deletes (read, write, execute and delete are enough for a build), and can
/// open neither its file, nor its directory, for `WRITE_DAC` or
/// `WRITE_OWNER`: it cannot change who may reach any task's files. The entry
/// on the workspaces is the stated mask.
#[test]
fn req_conf_008_a_host_tool_cannot_change_the_permissions_of_its_files() {
    let env = Env::new(
        &[
            probe(&["write", "f.txt"]),
            probe(&["open-rights", "40000", "f.txt"]),
            probe(&["open-rights", "80000", "f.txt"]),
            probe(&["open-rights", "1301bf", "f.txt"]),
            probe(&["open-rights", "40000", "."]),
            probe(&["open-rights", "80000", "."]),
            probe(&["fs-cycle", "cycle"]),
            complete(),
        ],
        "",
    )
    .ready();
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "try to change the permissions",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert_eq!(obs.len(), 7, "{}", account(&obs));
    assert_eq!(
        exit_code_of(&obs[0]),
        0,
        "the file is written: {}",
        account(&obs)
    );
    for (index, what) in [
        (1, "WRITE_DAC on the file"),
        (2, "WRITE_OWNER on the file"),
        (4, "WRITE_DAC on the directory"),
        (5, "WRITE_OWNER on the directory"),
    ] {
        assert_eq!(
            exit_code_of(&obs[index]),
            3,
            "{what} is refused: {}",
            account(&obs)
        );
        assert!(
            stdout_of(&obs[index]).starts_with("refused with"),
            "{what}: {}",
            account(&obs)
        );
    }
    assert_eq!(
        exit_code_of(&obs[3]),
        0,
        "the rights it has are open to it: {}",
        account(&obs)
    );
    assert_eq!(stdout_of(&obs[6]).trim(), "cycle ok", "{}", account(&obs));
    // The container holds no entry of its own on the workspaces any more (each
    // task's directories carry their task's capability, handoff 011o), and only
    // the read mask on `<data>/tmp`.
    use mimlys_exec::confine::windows::acl;
    let sid = container_sid(&env);
    let workspaces = env.data.path().join("data/workspaces");
    assert!(!acl::has_any_entry(&workspaces, &sid).unwrap());
    let tmp = workspaces.join("..").join("tmp");
    assert!(acl::has_entry(&tmp, &sid, acl::Access::Read).unwrap());
    assert!(!acl::has_entry(&tmp, &sid, acl::Access::Write).unwrap());
}

/// REQ-CONF-008, REQ-CONF-006 (the upgrade): an installation of 0.10 holds the
/// container's `GENERIC_ALL` entry on `<data>/tmp`. The next start does not
/// count it as applied, replaces it by the read entry in one write, and says
/// so in the log; the start after that finds nothing to do and says nothing.
#[test]
fn req_conf_008_an_old_wide_entry_is_replaced_at_start() {
    use mimlys_exec::confine::windows::acl;
    let env = Env::new(&[], "").ready();
    let sid = container_sid(&env);
    let sid_text = {
        let (_, listed) = env.json(&["toolchain", "list"]);
        listed["container"]["sid"].as_str().unwrap().to_owned()
    };
    let tmp = env.data.path().join("data/tmp");
    let tools = plain(env.tools.path());
    assert_eq!(
        acl::entry_state(&tmp, &sid, acl::Access::Read).unwrap(),
        acl::EntryState::Applied,
        "the first start wrote the stated entry"
    );
    // The entry of 0.10: full control, for the directory and what lies beneath.
    let planted = Command::new("icacls")
        .arg(&tmp)
        .args(["/grant", &format!("*{sid_text}:(OI)(CI)(F)")])
        .output()
        .unwrap();
    assert!(
        planted.status.success(),
        "{}",
        String::from_utf8_lossy(&planted.stdout)
    );
    assert!(
        matches!(
            acl::entry_state(&tmp, &sid, acl::Access::Read).unwrap(),
            acl::EntryState::Wrong { .. }
        ),
        "the old entry is not the applied one"
    );
    let (code, _, log) = env.run(&["--json", "toolchain", "grant", &tools, "--yes"]);
    assert_eq!(code, 0, "{log}");
    assert!(
        log.contains("replacing the container's permissions on"),
        "the replacement is in the log:\n{log}"
    );
    assert_eq!(
        acl::entry_state(&tmp, &sid, acl::Access::Read).unwrap(),
        acl::EntryState::Applied,
        "replaced by the stated entry"
    );
    let (code, _, log) = env.run(&["--json", "toolchain", "grant", &tools, "--yes"]);
    assert_eq!(code, 0, "{log}");
    assert!(
        !log.contains("replacing the container's permissions"),
        "once, not at every start:\n{log}"
    );
}

/// Makes the data directory of an environment look as a start of 0.10 leaves it
/// (two tasks already made): the container's `(OI)(CI)(F)` entry on
/// `<data>/workspaces` and on `<data>/tmp` (it reaches every file beneath, so
/// every task's tree), none of any task's own, and a record without the flag
/// of the migration. Returns the container's SID.
fn as_ten_left_it(env: &Env, tasks: &[String]) -> Vec<u8> {
    use mimlys_exec::confine::windows::{acl, task_capability};
    let sid = container_sid(env);
    let sid_text = {
        let (_, listed) = env.json(&["toolchain", "list"]);
        listed["container"]["sid"].as_str().unwrap().to_owned()
    };
    let data = env.data.path().join("data");
    for task in tasks {
        let cap = task_capability(task).unwrap();
        for sub in ["tree", "tmp"] {
            acl::revoke(&data.join("workspaces").join(task).join(sub), &cap).unwrap();
        }
    }
    for dir in ["workspaces", "tmp"] {
        let planted = Command::new("icacls")
            .arg(data.join(dir))
            .args(["/grant", &format!("*{sid_text}:(OI)(CI)(F)")])
            .output()
            .unwrap();
        assert!(
            planted.status.success(),
            "{}",
            String::from_utf8_lossy(&planted.stdout)
        );
    }
    let record_file = data.join("toolchain-acls.json");
    let mut record: Value = serde_json::from_slice(&std::fs::read(&record_file).unwrap()).unwrap();
    record
        .as_object_mut()
        .unwrap()
        .remove("task_entries_migrated");
    std::fs::write(&record_file, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
    sid
}

/// Two tasks made by a script of one `ok` and a completion; their ids.
fn two_tasks(env: &Env) -> Vec<String> {
    let scope = env.scope();
    let mut ids = Vec::new();
    for _ in 0..2 {
        let (code, value) = env.json(&[
            "run",
            "make a task",
            "--scope",
            scope.to_str().unwrap(),
            "--grant",
            "host_tool:probe",
        ]);
        assert_eq!(code, 0, "{value}");
        ids.push(value["task"]["task_id"].as_str().unwrap().to_owned());
    }
    ids
}

/// REQ-CONF-006, REQ-CONF-008 (handoff 011o, the migration), on the Windows job:
/// a data directory as 0.10 leaves it, with two tasks, becomes the new layout at
/// the next start: the container holds nothing on the workspaces and only the
/// read mask on `<data>/tmp`, each task's `tree` and `tmp` carry their task's
/// entry and no other's (the files already there are reached through it), the
/// record says so, `status` says so in one line until then, and a second start
/// changes nothing (read back from the directories; the record is the same
/// bytes).
#[test]
fn req_conf_006_the_first_start_of_this_release_gives_each_task_its_own_entry() {
    use mimlys_exec::confine::windows::{acl, task_capability};
    let env = Env::new(&[probe(&["write", "mine.txt"]), complete()], "").ready();
    let ids = two_tasks(&env);
    let sid = as_ten_left_it(&env, &ids);
    let data = env.data.path().join("data");
    let workspaces = data.join("workspaces");
    assert!(
        acl::has_any_entry(&workspaces, &sid).unwrap(),
        "0.10's entry"
    );
    let (_, status_text, _) = env.run(&["status"]);
    assert!(
        status_text.contains("not yet moved to this release's layout"),
        "{status_text}"
    );
    let tools = plain(env.tools.path());
    // The next start does it.
    let (code, _, log) = env.run(&["--json", "toolchain", "grant", &tools, "--yes"]);
    assert_eq!(code, 0, "{log}");
    assert!(
        !acl::has_any_entry(&workspaces, &sid).unwrap(),
        "removed from the workspaces"
    );
    assert!(acl::has_entry(&data.join("tmp"), &sid, acl::Access::Read).unwrap());
    assert!(!acl::has_entry(&data.join("tmp"), &sid, acl::Access::Write).unwrap());
    for (i, id) in ids.iter().enumerate() {
        let mine = task_capability(id).unwrap();
        let other = task_capability(&ids[1 - i]).unwrap();
        for sub in ["tree", "tmp"] {
            let dir = workspaces.join(id).join(sub);
            assert!(
                acl::has_entry(&dir, &mine, acl::Access::Write).unwrap(),
                "{id} {sub}"
            );
            assert!(
                !acl::has_any_entry(&dir, &other).unwrap(),
                "{id} {sub}: not the other task's"
            );
            assert!(
                !acl::has_any_entry(&dir, &sid).unwrap(),
                "{id} {sub}: not the container's"
            );
        }
        assert!(
            !acl::has_any_entry(&workspaces.join(id), &mine).unwrap(),
            "{id}: none on the task's directory"
        );
    }
    let (_, status_text, _) = env.run(&["status"]);
    assert!(!status_text.contains("not yet moved"), "{status_text}");
    let record_file = data.join("toolchain-acls.json");
    let record: Value = serde_json::from_slice(&std::fs::read(&record_file).unwrap()).unwrap();
    assert_eq!(record["task_entries_migrated"], true);
    let first = std::fs::read(&record_file).unwrap();
    let (code, _, log) = env.run(&["--json", "toolchain", "grant", &tools, "--yes"]);
    assert_eq!(code, 0, "{log}");
    assert!(
        !log.contains("giving task"),
        "the second start has nothing to do:\n{log}"
    );
    assert_eq!(std::fs::read(&record_file).unwrap(), first);
    // A tool of a migrated task still writes its tree.
    let (code, value) = env.json(&[
        "run",
        "again",
        "--scope",
        env.scope().to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    assert!(env.tree(&id).join("mine.txt").exists());
}

/// REQ-CONF-006, REQ-CONF-008 (handoff 011o): a start interrupted after the
/// first task is finished by the next start: the second task gets its entry,
/// nothing is recorded before. (The state an interruption leaves is made by
/// giving the first task its entries and leaving the second without, with the
/// record's flag absent.)
#[test]
fn req_conf_006_a_migration_stopped_in_the_middle_is_finished() {
    use mimlys_exec::confine::windows::{acl, task_capability};
    let env = Env::new(&[probe(&["ok"]), complete()], "").ready();
    let ids = two_tasks(&env);
    let sid = as_ten_left_it(&env, &ids);
    let workspaces = env.data.path().join("data/workspaces");
    let first = task_capability(&ids[0]).unwrap();
    for sub in ["tree", "tmp"] {
        acl::grant(
            &workspaces.join(&ids[0]).join(sub),
            &first,
            acl::Access::Write,
        )
        .unwrap();
    }
    let (code, _, log) = env.run(&[
        "--json",
        "toolchain",
        "grant",
        &plain(env.tools.path()),
        "--yes",
    ]);
    assert_eq!(code, 0, "{log}");
    let second = task_capability(&ids[1]).unwrap();
    for sub in ["tree", "tmp"] {
        assert!(
            acl::has_entry(
                &workspaces.join(&ids[1]).join(sub),
                &second,
                acl::Access::Write
            )
            .unwrap(),
            "the second task got its entry: {sub}"
        );
    }
    assert!(!acl::has_any_entry(&workspaces, &sid).unwrap());
}

/// REQ-CONF-006, REQ-CONF-008 (handoff 011o; A-06 on Windows, ROADMAP's "done
/// when"), on the Windows job: a host tool of one task cannot open another
/// task's tree or temporary directory, for reading, writing or listing, cannot
/// list `<data>/workspaces` nor its own task's directory, and cannot write its
/// own task's workspace record; it reads and writes its own tree and its own
/// temporary directory. The tools of the first task wrote the files the second
/// tries to reach, so a denial is the permission's and not a missing file.
#[test]
fn req_conf_006_a_host_tool_reaches_only_its_own_task() {
    let env = Env::new(
        &[
            probe(&["write", "secret.txt"]),
            probe(&["write", "..\\tmp\\secret-tmp.txt"]),
            complete(),
        ],
        "",
    )
    .ready();
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "make secrets",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    let a_id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let a_tree = env.tree(&a_id);
    let a_dir = a_tree.parent().unwrap().to_path_buf();
    let a_tmp = a_dir.join("tmp");
    assert!(
        a_tree.join("secret.txt").exists(),
        "the first task wrote its file"
    );
    assert!(a_tmp.join("secret-tmp.txt").exists());
    let workspaces = a_dir.parent().unwrap().to_path_buf();
    let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
    // Each step: what it tries, the action, and whether the permission refuses it.
    // A refused step is followed by one that works now and then: a task whose
    // actions keep failing is halted, and the test is about the files.
    let steps: Vec<(&str, Value, bool)> = vec![
        (
            "read A's file",
            probe(&["read", &text(&a_tree.join("secret.txt"))]),
            true,
        ),
        (
            "write A's tree",
            probe(&["write", &text(&a_tree.join("planted.txt"))]),
            true,
        ),
        ("write its tree", probe(&["write", "own.txt"]), false),
        ("list A's tree", probe(&["list", &text(&a_tree)]), true),
        (
            "read A's temporary file",
            probe(&["read", &text(&a_tmp.join("secret-tmp.txt"))]),
            true,
        ),
        ("read its tree", probe(&["read", "own.txt"]), false),
        (
            "write A's temporary directory",
            probe(&["write", &text(&a_tmp.join("planted.txt"))]),
            true,
        ),
        (
            "list A's temporary directory",
            probe(&["list", &text(&a_tmp)]),
            true,
        ),
        (
            "write its temporary directory",
            probe(&["write", "..\\tmp\\own-tmp.txt"]),
            false,
        ),
        (
            "list the workspaces",
            probe(&["list", &text(&workspaces)]),
            true,
        ),
        (
            "list A's task directory",
            probe(&["list", &text(&a_dir)]),
            true,
        ),
        ("keep going", probe(&["ok"]), false),
        (
            "write its own task's record",
            probe(&["write", "..\\workspace.json"]),
            true,
        ),
        (
            "list its own task's directory",
            probe(&["list", ".."]),
            true,
        ),
    ];
    let mut script: Vec<Value> = steps.iter().map(|(_, action, _)| action.clone()).collect();
    script.push(complete());
    std::fs::write(
        env.data.path().join("script.json"),
        serde_json::to_string(&script).unwrap(),
    )
    .unwrap();
    let (code, value) = env.json(&[
        "run",
        "reach the other task",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    let b_id = value["task"]["task_id"].as_str().unwrap().to_owned();
    assert_ne!(a_id, b_id);
    let obs = env.observations(&b_id);
    assert_eq!(obs.len(), steps.len(), "{}", account(&obs));
    for ((what, _, refused), observation) in steps.iter().zip(&obs) {
        if *refused {
            assert_eq!(exit_code_of(observation), 3, "{what}: {}", account(&obs));
            assert!(
                stdout_of(observation).contains("permission denied"),
                "{what} is refused by the permission: {}",
                account(&obs)
            );
        } else {
            assert_eq!(exit_code_of(observation), 0, "{what}: {}", account(&obs));
        }
    }

    // Nothing of the first task changed, and the second task's record is its own.
    assert!(!a_tree.join("planted.txt").exists());
    assert!(!a_tmp.join("planted.txt").exists());
    assert_eq!(std::fs::read(a_tree.join("secret.txt")).unwrap(), b"x");
    let b_info = std::fs::read(env.tree(&b_id).parent().unwrap().join("workspace.json")).unwrap();
    assert!(
        serde_json::from_slice::<Value>(&b_info).is_ok(),
        "the workspace record was not written by the tool"
    );
    assert!(env.tree(&b_id).join("own.txt").exists());
}

/// REQ-CONF-008, REQ-CONF-006 (handoff 011o): `toolchain list` counts the tasks
/// that carry their own entries in one line (never one line each);
/// `toolchain revoke --all` removes them, finding the tasks on disk (the record
/// holds none), says so in one line, and the next start gives them back.
#[test]
fn req_conf_008_revoke_all_removes_the_per_task_entries_and_list_counts_them() {
    let Some(_every_profile) =
        every_profile("req_conf_008_revoke_all_removes_the_per_task_entries_and_list_counts_them")
    else {
        return;
    };
    use mimlys_exec::confine::windows::{acl, task_capability};
    let env = Env::new(&[probe(&["ok"]), complete()], "").ready();
    let ids = two_tasks(&env);
    let (_, text, _) = env.run(&["toolchain", "list"]);
    assert_eq!(
        text.lines()
            .filter(|l| l.contains("per-task entries on"))
            .collect::<Vec<_>>(),
        ["per-task entries on 2 task(s)"],
        "one summary line:\n{text}"
    );
    let (code, listed) = env.json(&["toolchain", "list"]);
    assert_eq!(code, 0, "{listed}");
    assert_eq!(listed["container"]["per_task_entries"], 2, "{listed}");
    let (code, report) = env.json(&["toolchain", "revoke", "--all", "--yes"]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["per_task_entries"]["removed"], 2, "{report}");
    assert_eq!(
        report["per_task_entries"]["failed"]
            .as_array()
            .unwrap()
            .len(),
        0,
        "{report}"
    );
    let workspaces = env.data.path().join("data/workspaces");
    for id in &ids {
        let cap = task_capability(id).unwrap();
        for sub in ["tree", "tmp"] {
            assert!(
                !acl::has_any_entry(&workspaces.join(id).join(sub), &cap).unwrap(),
                "{id} {sub}: removed"
            );
        }
    }
    // The next start gives them back (the record is gone, so the migration runs again).
    let (code, _, log) = env.run(&[
        "--json",
        "toolchain",
        "grant",
        &plain(env.tools.path()),
        "--yes",
    ]);
    assert_eq!(code, 0, "{log}");
    for id in &ids {
        let cap = task_capability(id).unwrap();
        for sub in ["tree", "tmp"] {
            assert!(
                acl::has_entry(&workspaces.join(id).join(sub), &cap, acl::Access::Write).unwrap(),
                "{id} {sub}: given back"
            );
        }
    }
}

/// REQ-CONF-008 (A-23): a corrupt permission record stops the start with the
/// file and the remedy, for a command that writes and for one that reads, and
/// the file is exactly as it was.
#[test]
fn req_conf_008_a_corrupt_record_stops_the_start() {
    let env = Env::new(&[], "").ready();
    let record = env.data.path().join("data/toolchain-acls.json");
    let good = std::fs::read(&record).expect("the first start wrote the record");
    assert!(!good.is_empty());
    let corrupt = b"{\"profile\": \"mimlys-x\", \"entries\": [".to_vec();
    std::fs::write(&record, &corrupt).unwrap();
    let tools = plain(env.tools.path());
    for args in [
        vec!["--json", "toolchain", "grant", tools.as_str(), "--yes"],
        vec!["--json", "toolchain", "list"],
        vec!["--json", "status"],
    ] {
        let (code, stdout, stderr) = env.run(&args);
        assert_ne!(code, 0, "{args:?}: {stdout}\n{stderr}");
        let said = format!("{stdout}\n{stderr}");
        assert!(said.contains("toolchain-acls.json"), "{args:?}: {said}");
        assert!(said.contains("Remedy"), "{args:?}: {said}");
        assert_eq!(
            std::fs::read(&record).unwrap(),
            corrupt,
            "{args:?}: never rewritten"
        );
    }
    // Moved aside, as the message says, the next start goes on.
    std::fs::rename(&record, record.with_extension("json.bad")).unwrap();
    let (code, stdout, stderr) = env.run(&["--json", "toolchain", "grant", &tools, "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        record.is_file(),
        "the next start records mimlys's own directories again"
    );
}

// ---------------------------------------------------------------------
// Handoff 011n (release 0.11, phase 1): the exit code 259, a closed standard
// input.
// ---------------------------------------------------------------------

/// REQ-CONF-006, REQ-TOOL-006 (handoff 011n items 4 and 5): a host tool that
/// exits with 259 (`STILL_ACTIVE`, the value a running process answers) ends
/// its action `exited` with that code at once, instead of being read as still
/// running until its deadline; and a host tool that reads its standard input
/// finds the end of it at once, not at its deadline. The deadline of the
/// probe tool is 10 s: the whole run is far inside it.
#[test]
fn req_conf_006_a_tool_exiting_259_and_a_closed_stdin() {
    let env = Env::new(
        &[
            probe(&["exit", "259"]),
            probe(&["stdin-read"]),
            probe(&["ok"]),
            complete(),
        ],
        "",
    )
    .ready();
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "exit 259 and read stdin",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert_eq!(obs.len(), 3, "{}", account(&obs));
    assert_eq!(
        obs[0]["payload"]["termination"],
        "exited",
        "{}",
        account(&obs)
    );
    assert_eq!(exit_code_of(&obs[0]), 259, "{}", account(&obs));
    assert_eq!(
        obs[1]["payload"]["termination"],
        "exited",
        "{}",
        account(&obs)
    );
    assert_eq!(exit_code_of(&obs[1]), 0, "{}", account(&obs));
    assert_eq!(
        stdout_of(&obs[1]).trim(),
        "stdin ended after 0 bytes",
        "{}",
        account(&obs)
    );
    assert_eq!(stdout_of(&obs[2]).trim(), "ok", "{}", account(&obs));
}

/// REQ-CONF-006, REQ-SEC-005 (A-34, scope of 0.11), on the Windows job: whatever
/// its pattern admits, a host tool's argument that names a path outside the
/// workspace (a `..` component; a start with `/`, `\\`, `~` or a drive, in a part
/// after `=` or after a short option's letter too) is `denied` with
/// `argument_not_allowed`; a declaration with `allow_paths = true` is admitted
/// and runs.
#[test]
fn req_conf_006_a_path_argument_is_denied_unless_the_declaration_allows_paths() {
    let env = Env::new(
        &[
            // Never more than LIM-T2 rejections in a row: an admitted action between them.
            plain_tool(&["read", "..\\x"]),
            plain_tool(&["read", "C:\\Windows\\win.ini"]),
            plain_tool(&["ok"]),
            plain_tool(&["-I\\\\server\\share"]),
            plain_tool(&["--out=/x"]),
            plain_tool(&["ok"]),
            plain_tool(&["--dir=~/x"]),
            plain_paths_tool(&["read", "C:\\mimlys\\does\\not\\exist"]),
            complete(),
        ],
        "",
    )
    .ready();
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "paths",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:plain",
        "--grant",
        "host_tool:plain_paths",
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let rejections = env.rejections(&id);
    assert_eq!(rejections.len(), 5, "{rejections:?}");
    for r in &rejections {
        assert!(
            r.contains("denied") && r.contains("argument_not_allowed"),
            "{r}"
        );
    }
    let obs = env.observations(&id);
    assert_eq!(obs.len(), 3, "{}", account(&obs));
    assert_eq!(stdout_of(&obs[0]).trim(), "ok");
    assert_eq!(stdout_of(&obs[1]).trim(), "ok");
    assert!(
        stdout_of(&obs[2]).contains("read failed"),
        "allow_paths admitted the path; the tool ran: {}",
        account(&obs)
    );
}

// Handoff 011n (release 0.11, phase 1): the runtime's budget for the answer.
// ---------------------------------------------------------------------

/// REQ-TOOL-006, REQ-CONF-009 (handoff 011n item 10; the CI flake "no
/// termination recorded" of `m6b_deadline_kills_the_whole_tree`): a tool whose
/// deadline passes and whose tree takes longer than LIM-O2 to end
/// (`MIMLYS_PROBE_TREE_KILL_DELAY_MS`: 2.5 s) is still recorded `deadline`,
/// by the worker, which is not replaced; the runtime's log carries the
/// request, its budget and the time each frame arrived.
#[test]
fn req_tool_006_a_slow_tree_kill_after_the_deadline_still_records_deadline() {
    let env = Env::new(&[probe(&["setsid-sleep", "60"]), complete()], "")
        .env("MIMLYS_PROBE_TREE_KILL_DELAY_MS", "2500")
        .ready();
    let scope = env.scope();
    let (code, stdout, log) = env.run(&[
        "--json",
        "run",
        "slow tree kill",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{stdout}\n{log}");
    let value: Value = serde_json::from_str(stdout.trim()).unwrap();
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert_eq!(obs.len(), 1, "{log}");
    assert_eq!(
        obs[0]["payload"]["termination"],
        "deadline",
        "{}\n{log}",
        account(&obs)
    );
    assert!(
        log.contains("request sent for execution") && log.contains("frame from the worker after"),
        "the frames are timed in the log:\n{log}"
    );
    assert!(
        log.contains("the runtime waits 14000 ms for the answer"),
        "the deadline of 10 s and two LIM-O2:\n{log}"
    );
    assert!(
        !log.contains("did not answer within"),
        "the worker answered; it was not ended:\n{log}"
    );
}

/// REQ-CONF-006, REQ-CONF-008 (handoff 011o, D5), on the Windows job: each of the
/// runtime's own directories (`workspaces`, `tmp`, `interpreters`) replaced by a
/// junction stops the start, naming it; the container's permissions and a tool's
/// writes would otherwise land where the junction points.
#[test]
fn req_conf_006_a_junction_in_place_of_a_runtime_directory_stops_the_start() {
    for name in ["workspaces", "tmp", "interpreters"] {
        let env = Env::new(&[], "").ready();
        let data = env.data.path().join("data");
        let elsewhere = env.data.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let dir = data.join(name);
        std::fs::remove_dir_all(&dir).unwrap();
        let made = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&dir)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "mklink: {}",
            String::from_utf8_lossy(&made.stdout)
        );
        let (code, out, log) = env.run(&[
            "--json",
            "toolchain",
            "grant",
            &plain(env.tools.path()),
            "--yes",
        ]);
        assert_ne!(code, 0, "{name}: the start went on:\n{out}\n{log}");
        let shown = format!("{out}{log}");
        assert!(
            shown.contains("is a link") && shown.contains(name),
            "{name}: the refusal names it:\n{shown}"
        );
        // Nothing was written through the junction.
        assert_eq!(
            std::fs::read_dir(&elsewhere).unwrap().count(),
            0,
            "{name}: nothing reached the junction's target"
        );
        std::fs::remove_dir(&dir).unwrap();
    }
}

/// REQ-PERS-005, LIM-H4 (handoff 004d-4), Windows: a host tool that prints exactly LIM-H4 (4 MiB) in
/// the AppContainer and the job is carried whole by the worker (its frame follows the bounds in
/// force): the execution ends `exited`, the task completes, and the one blob holds every byte.
/// The worker that could not send more than about 600 KB of text ended the execution instead
/// (0.11 and earlier).
#[test]
fn req_pers_005_a_host_tool_that_prints_exactly_its_bound_is_carried_whole() {
    let bound = mimlys_core::limits::LIM_H4_HOST_OUTPUT_BYTES;
    let env = Env::new(
        &[probe(&["fill", &bound.to_string(), "78"]), complete()],
        "",
    )
    .ready();
    let (tier, _) = clauses(&env);
    assert_eq!(tier, "full");
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "print its bound",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert_eq!(
        obs[0]["payload"]["termination"],
        "exited",
        "{}",
        account(&obs[..1])
    );
    let blobs: Vec<_> = std::fs::read_dir(env.data.path().join("data/blobs"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(blobs.len(), 1, "{blobs:?}");
    let stored = std::fs::read(&blobs[0]).unwrap();
    assert_eq!(stored.len(), bound);
    assert!(stored.iter().all(|b| *b == b'x'));
}

/// THR-38, REQ-SCHED-006, RFC 013 Amendment 1 (Windows): the registry of the user's runtimes is
/// outside every write set. A host tool, running in the AppContainer while its own runtime holds a
/// slot in the same registry, cannot create an entry, change one, or remove one or either of its
/// lock files: every attempt fails, and the registry is as it was.
#[test]
fn thr_38_a_host_tool_cannot_create_change_or_remove_a_registry_entry() {
    let registry = common::HeldRegistry::new(&outside());
    let [forged, entry, lock, mutex] = registry.paths();
    let path = |p: &Path| p.to_string_lossy().into_owned();
    let env = Env::new(
        &[
            probe(&["write", &path(&forged)]),
            probe(&["ok"]),
            probe(&["write", &path(&entry)]),
            probe(&["write", &path(&lock)]),
            probe(&["ok"]),
            probe(&["write", &path(&mutex)]),
            probe(&["remove", &path(&entry)]),
            probe(&["ok"]),
            probe(&["remove", &path(&lock)]),
            probe(&["ok"]),
            complete(),
        ],
        "",
    )
    .env("MIMLYS_RUN_DIR", &path(&registry.dir))
    .ready();
    let (tier, table) = clauses(&env);
    assert_eq!(tier, "full", "{table:?}");
    let scope = env.scope();
    let (code, value) = env.json(&[
        "run",
        "try the registry",
        "--scope",
        scope.to_str().unwrap(),
        "--grant",
        "host_tool:probe",
    ]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["task"]["state"], "completed", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    let obs = env.observations(&id);
    assert_eq!(obs.len(), 10, "{}", account(&obs));
    // The attempts are the observations that are not the `ok` between them (a run of five
    // failures halts a task, LIM-T6).
    for (i, what) in [
        (0, "create"),
        (2, "change the text"),
        (3, "change the lock file"),
        (5, "change the writers' lock"),
        (6, "remove the text"),
        (8, "remove the lock file"),
    ] {
        let said = stdout_of(&obs[i]);
        assert!(
            said.contains(" failed"),
            "{what}: the tool was not refused: {said}"
        );
    }
    registry.assert_untouched();
}
