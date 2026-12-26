//! The model's change, told once (REQ-MDL-010; external design §20, §17.1; handoff 019b, items
//! 6 and 7): a task that goes on with another model than its last step's writes
//! `task.model_changed` with that step's write, and **the command that follows it says the notice
//! once**, whether the start said it first or the event does. Embedded and served.
//!
//! The file's name starts with `daemon_`: it starts its own daemon for the served half.
//!
//! On every platform (handoff 020b, part 2): nothing here needs a terminal or a signal; the daemon
//! is started and stopped by `mimlys daemon start` and `daemon stop`, which work on Windows too.

use mimlys_model::mock::{MockConfig, MockServer, Reply};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
    url: String,
    served: bool,
}

impl Env {
    fn new(server: &MockServer, model: &str, served: bool) -> Self {
        let data = tempfile::tempdir().unwrap();
        let env = Self {
            registry: common::Registry::new(),
            config: data.path().join("config.toml"),
            data,
            url: server.url().to_owned(),
            served,
        };
        env.use_model(model);
        env
    }

    /// The configuration names `model`: a change of the model is a change of this file.
    fn use_model(&self, model: &str) {
        std::fs::write(
            &self.config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"openai_compatible\"\nurl = {:?}\nmodel = {model:?}\ndecision_transport = \"envelope\"\n",
                self.data.path().join("data").to_string_lossy(),
                self.url,
            ),
        )
        .unwrap();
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

    fn run(&self, args: &[&str]) -> common::Bounded {
        run_bounded(&mut self.command(args), self.data.path())
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = self.run(&all);
        serde_json::from_str(out.stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr))
    }

    fn start_daemon(&self) {
        let out = self.run(&["daemon", "start"]);
        assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    }

    fn scope(&self) -> String {
        let dir = self.data.path().join("scope");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
        dir.to_string_lossy().into_owned()
    }

    /// The events of every task, as `events` says them.
    fn events(&self) -> Vec<Value> {
        self.json(&["events"])
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["record"].clone())
            .collect()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        if self.served {
            let _ = self.run(&["daemon", "stop"]);
        }
    }
}

fn server() -> MockServer {
    MockServer::start(
        MockConfig {
            models: vec!["model-a".into(), "model-b".into()],
            ..MockConfig::default()
        },
        vec![
            Reply::Decision(
                json!({"decision": "act", "tool": "read_file", "arguments": {"path": "src/lib.rs"}}),
            ),
            Reply::Decision(json!({"decision": "complete", "summary": "done"})),
        ],
    )
}

/// REQ-MDL-010 (handoff 019b, items 6 and 7): a task made under `model-a` and resumed under
/// `model-b` writes `task.model_changed` **once**, with the step's write, and the command says the
/// notice **once**: the start said it, and the follower, meeting the event, does not say it again.
fn resumed_under_another_model(served: bool) {
    let server = server();
    let env = Env::new(&server, "model-a", served);
    let created = env.json(&["task", "new", "goal", "--hold", "--scope", &env.scope()]);
    let task = created["task"]["task_id"].as_str().unwrap().to_owned();
    env.use_model("model-b");
    if served {
        env.start_daemon();
    }
    let out = env.run(&["task", "resume", &task]);
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    let notice = mimlys::messages::model_changed_notice("default", "model-a", "model-b");
    assert_eq!(
        out.stderr.matches(&notice).count(),
        1,
        "the notice is said once: {}",
        out.stderr
    );
    let changed: Vec<Value> = env
        .events()
        .into_iter()
        .filter(|e| e["event"] == "task.model_changed")
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(changed[0]["backend"], "default");
    assert_eq!(changed[0]["was"], "model-a");
    assert_eq!(changed[0]["now"], "model-b");
    // `events` shows the event's line and says no notice.
    let shown = env.run(&["events", &task]);
    assert!(
        shown.stdout.contains("task.model_changed"),
        "{}\n{}",
        shown.stdout,
        shown.stderr
    );
    assert!(!shown.stderr.contains(&notice), "{}", shown.stderr);
}

/// REQ-MDL-010 (items 6 and 7), embedded.
#[test]
fn req_mdl_010_a_resume_under_another_model_writes_the_event_and_says_the_notice_once_embedded() {
    resumed_under_another_model(false);
}

/// REQ-MDL-010 (items 6 and 7), served.
#[test]
fn req_mdl_010_a_resume_under_another_model_writes_the_event_and_says_the_notice_once_served() {
    resumed_under_another_model(true);
}

/// REQ-MDL-010: the same model writes no event, and the command says no notice.
#[test]
fn req_mdl_010_the_same_model_writes_no_event_and_says_no_notice() {
    let server = server();
    let env = Env::new(&server, "model-a", false);
    let created = env.json(&["task", "new", "goal", "--hold", "--scope", &env.scope()]);
    let task = created["task"]["task_id"].as_str().unwrap().to_owned();
    let out = env.run(&["task", "resume", &task]);
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    assert!(
        !out.stderr.contains("model-b") && !out.stderr.contains("another model"),
        "{}",
        out.stderr
    );
    assert!(
        env.events()
            .iter()
            .all(|e| e["event"] != "task.model_changed"),
        "{:?}",
        env.events()
    );
}
