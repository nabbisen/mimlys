//! The environment of the tests of REQ-APR-007 (`decision_names.rs`, `daemon_decision_names.rs`):
//! a fake backend that plays a script, a profile that asks for `write_file`'s approval and goes on
//! after a rejection, and the commands that make a task wait and ask its request again.

use serde_json::{Value, json};
use std::path::PathBuf;

pub struct Env {
    pub registry: super::Registry,
    pub dir: tempfile::TempDir,
    pub config: PathBuf,
}

pub fn write_file() -> Value {
    json!({"decision": "act", "tool": "write_file", "arguments": {"path": "notes/out.txt", "content": "hello"}, "reason": "save the notes"})
}

pub fn complete() -> Value {
    json!({"decision": "complete", "summary": "done"})
}

pub fn plan(steps: &[&str]) -> Value {
    json!({"decision": "plan", "steps": steps})
}

impl Env {
    /// A fake backend that plays `script`, in a profile that asks for `write_file`'s approval and
    /// goes on after a rejection.
    pub fn new(script: &[Value]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let script_path = dir.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(script).unwrap()).unwrap();
        let config = dir.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n[policy.profiles.workspace]\napproval_tools = [\"write_file\"]\non_reject = \"continue\"\n",
                dir.path().join("data").to_string_lossy(),
                script_path.to_string_lossy(),
            ),
        )
        .unwrap();
        Self {
            registry: super::Registry::new(),
            dir,
            config,
        }
    }

    pub fn command(&self, args: &[&str]) -> std::process::Command {
        let mut cmd = super::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "");
        cmd
    }

    pub fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = super::run_bounded(&mut self.command(args), self.dir.path());
        (out.code(), out.stdout, out.stderr)
    }

    pub fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        let value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
        (code, value)
    }

    pub fn scope(&self) -> PathBuf {
        let scope = self.dir.path().join("scope");
        std::fs::create_dir_all(&scope).unwrap();
        scope
    }

    /// `run` without a terminal stops at the card (or the plan): the task's id.
    pub fn waiting_task(&self, extra: &[&str]) -> String {
        let scope = self.scope();
        let mut args = vec!["run", "write it", "--scope", scope.to_str().unwrap()];
        args.extend_from_slice(extra);
        let (code, stdout, stderr) = self.run(&args);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        let (_, tasks) = self.json(&["task", "list"]);
        assert_eq!(tasks[0]["state"], "waiting_user", "{tasks}");
        tasks[0]["task_id"].as_str().unwrap().to_owned()
    }

    pub fn view(&self, id: &str) -> Value {
        let (code, view) = self.json(&["task", "show", id]);
        assert_eq!(code, 0, "{view}");
        view
    }

    /// The id of the approval request that is pending.
    pub fn pending_approval(&self, id: &str) -> String {
        self.view(id)["pending_approval"]["approval_id"]
            .as_str()
            .unwrap_or_else(|| panic!("no approval is pending: {}", self.view(id)))
            .to_owned()
    }

    pub fn event_names(&self, id: &str) -> Vec<String> {
        let (_, events) = self.json(&["events", id]);
        events
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["record"]["event"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    /// Another client's grant: the grant set changes, so the pending request is withdrawn and
    /// asked again under a new `approval_id` (external design §16.2). The new id.
    pub fn ask_again(&self, id: &str) -> String {
        let old = self.pending_approval(id);
        let (code, stdout, stderr) = self.run(&["grant", id, "tool", "read_file"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        let new = self.pending_approval(id);
        assert_ne!(old, new, "the grant asked the request again");
        new
    }

    /// What a decision that was refused left: nothing written, the same request pending.
    pub fn assert_untouched(&self, id: &str, events: &[String], pending: &str) {
        assert_eq!(
            self.event_names(id),
            events,
            "a refused decision wrote events"
        );
        assert_eq!(self.pending_approval(id), pending);
        assert_eq!(self.view(id)["task"]["state"], "waiting_user");
    }
}
