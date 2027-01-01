//! The consistency check's budget row (RFC 022 decision 20; REQ-TASK-008, REQ-PERS-006, CONS-08),
//! through the binary against the mock server: a task that reached a consecutive budget, was
//! resumed, and reached it again, and what the next start does with it.

use mimlys_model::mock::{MockConfig, MockServer, Reply};
use serde_json::{Value, json};
use std::path::PathBuf;

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    fn new(server: &MockServer, profile: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"openai_compatible\"\nurl = {:?}\nmodel = \"test-model\"\ndecision_transport = \"envelope\"\n[policy.profiles.workspace]\n{profile}\n",
                data.path().join("data").to_string_lossy(),
                server.url(),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"));
        let out = run_bounded(&mut cmd, self.data.path());
        (out.code(), out.stdout, out.stderr)
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        let value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
        (code, value)
    }
}

fn rejected() -> Reply {
    Reply::Decision(
        json!({"decision": "act", "tool": "read_file", "arguments": {"path": "../outside"}}),
    )
}

fn write() -> Reply {
    Reply::Decision(
        json!({"decision": "act", "tool": "write_file", "arguments": {"path": "new.txt", "content": "x\n"}}),
    )
}

fn failing() -> Reply {
    Reply::Decision(
        json!({"decision": "act", "tool": "read_file", "arguments": {"path": "missing.txt"}}),
    )
}

fn same() -> Reply {
    Reply::Decision(json!({"decision": "act", "tool": "read_file", "arguments": {"path": "a.txt"}}))
}

/// What one path of the handoff leaves: the task after its second halt, and what the start that
/// follows the third resume does.
struct Path {
    /// The halt's reason and the counter after the second halt.
    second_halt: (String, u64),
    /// The exit code and the text of the command that approves the write the task waits for (or
    /// its error).
    next_start: (i32, String),
}

/// A task reaches a budget; it is resumed and the next step reaches it again (a second halt); it
/// is resumed again and its next step waits for an approval; then the user approves it, a command
/// that starts the runtime on the store. `counter` names the counter the budget bounds. With `reject`, the step after the
/// first resume waits for an approval that the user rejects under `on_reject = "halt"` (the
/// second halt is `approval_rejected`), and the third resume waits for another.
fn path(
    profile: &str,
    counter: &str,
    first: Vec<Reply>,
    second: Reply,
    third: Reply,
    reject: bool,
) -> Path {
    let server = MockServer::start(MockConfig::default(), first);
    let env = Env::new(
        &server,
        &format!("{profile}\napproval_tools = [\"write_file\"]"),
    );
    let scope = tempfile::tempdir().unwrap();
    std::fs::write(scope.path().join("a.txt"), "hello\n").unwrap();
    let (_, value) = env.json(&["run", "read it", "--scope", scope.path().to_str().unwrap()]);
    assert_eq!(value["task"]["state"], "halted", "{value}");
    let id = value["task"]["task_id"].as_str().unwrap().to_owned();
    server.push(second);
    let (_, value) = env.json(&["task", "resume", &id]);
    let shown = if reject {
        assert_eq!(value["task"]["state"], "waiting_user", "{value}");
        let (code, out, err) = env.run(&["reject", &id]);
        assert_eq!(code, 0, "{out}{err}");
        env.json(&["task", "show", &id]).1
    } else {
        value
    };
    assert_eq!(shown["task"]["state"], "halted", "{shown}");
    let second_halt = (
        shown["task"]["halt_reason"].as_str().unwrap().to_owned(),
        shown["task"]["counters"][counter].as_u64().unwrap(),
    );
    server.push(third);
    let (_, value) = env.json(&["task", "resume", &id]);
    assert_eq!(value["task"]["state"], "waiting_user", "{value}");
    // The next start: the user approves the write the task waits for.
    server.push(Reply::Decision(
        json!({"decision": "complete", "summary": "done"}),
    ));
    let (code, out, err) = env.run(&["approve", &id]);
    Path {
        second_halt,
        next_start: (code, format!("{out}{err}")),
    }
}

/// REQ-TASK-008, REQ-PERS-006 (RFC 022 decision 20): a task that reached a consecutive budget, was
/// resumed and reached it again, never reads over its budget, and a store that holds it starts.
/// Before the change its counter read one over ("3 of 2"), and the start that followed the third
/// resume was refused by CONS-08, an `internal` error, for a store mimlys wrote itself.
#[test]
fn req_task_008_a_task_resumed_twice_after_a_budget_halt_does_not_stop_the_next_start() {
    let cases: Vec<(&str, Path)> = vec![
        (
            "budget_rejections",
            path(
                "consecutive_rejections = 2",
                "consecutive_rejections",
                vec![rejected(), rejected()],
                rejected(),
                write(),
                false,
            ),
        ),
        (
            "budget_failures",
            path(
                "consecutive_failures = 2",
                "consecutive_failures",
                vec![failing(), failing()],
                failing(),
                write(),
                false,
            ),
        ),
        (
            "convergence",
            path(
                "identical_decisions = 2",
                "identical_decisions",
                vec![same(), same()],
                same(),
                write(),
                false,
            ),
        ),
        (
            // A halt decided inside the step keeps its own reason, whatever the counter says.
            "approval_rejected",
            path(
                "consecutive_rejections = 2\non_reject = \"halt\"",
                "consecutive_rejections",
                vec![rejected(), rejected()],
                write(),
                write(),
                true,
            ),
        ),
    ];
    for (reason, path) in cases {
        assert_eq!(
            path.second_halt.0, reason,
            "{reason}: the reason is the step's own"
        );
        assert!(
            path.second_halt.1 <= 2,
            "{reason}: a counter reads at most its budget: {:?}",
            path.second_halt
        );
        let (code, text) = &path.next_start;
        assert_eq!(*code, 0, "{reason}: the start is not refused: {text}");
        assert!(!text.contains("CONS-08"), "{reason}: {text}");
        assert!(
            text.contains("completed"),
            "{reason}: the task goes on: {text}"
        );
    }
}
