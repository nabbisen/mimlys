//! A task keeps the profile it was made under, and the configuration may no longer have it
//! (REQ-APR-007, REQ-TASK-005, REQ-TASK-015; external design §10.1; handoff 018b-7). Every
//! decision that would set such a task running is refused before anything is recorded
//! (`invalid_request`, naming the profile), the task stays as it was, and it goes on once the
//! profile is back. A task that is running anyway, because a revocation set it running, is halted
//! `policy` by its next step, naming the profile, and the command that follows it is answered.
//!
//! Every command goes through `run_bounded`. The suite runs these tests embedded, and again served
//! (`MIMLYS_TEST_SERVED=1`): the two configurations are two files, so that the served run starts
//! a daemon on each, as a person who edits the file and restarts the daemon does. A daemon that
//! kept the old file would refuse every change as `unavailable` (its configuration differs), and
//! the test would pass for that reason and no other.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

mod common;
use common::world::World;

/// The task's profile.
const PROFILE: &str = "scribe";

/// The words the runtime refuses with, today's.
const NOT_IN_POLICY: &str = "profile scribe is not in the policy";

/// A world with two configurations over one store: `with`, which has the profile `scribe`, and
/// `without`, which has not.
struct Gone {
    world: World,
    with: PathBuf,
    without: PathBuf,
    scope: String,
}

impl Gone {
    /// The fake backend answers `script`, one decision per step.
    fn new(script: &Value) -> Self {
        let world = World::new();
        let script_path = world.dir.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(script).unwrap()).unwrap();
        let data = world.data().to_string_lossy().replace('\\', "\\\\");
        let head = format!(
            "config_version = 2\n[runtime]\ndata_dir = \"{data}\"\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
            script_path.to_string_lossy()
        );
        let with = world.dir.path().join("with.toml");
        std::fs::write(
            &with,
            format!(
                "{head}[policy.profiles.{PROFILE}]\ntools = [\"write_file\", \"read_file\"]\napproval_tools = [\"write_file\"]\n"
            ),
        )
        .unwrap();
        let without = world.dir.path().join("without.toml");
        std::fs::write(&without, &head).unwrap();
        let scope = world.scope();
        Self {
            world,
            with,
            without,
            scope,
        }
    }

    /// The command's exit code and its two streams.
    fn run(&self, config: &Path, args: &[&str]) -> (i32, String, String) {
        self.world.run(Some(config), args)
    }

    /// The command succeeded: its document.
    fn json(&self, config: &Path, args: &[&str]) -> Value {
        let (code, value) = self.world.json(Some(config), args);
        assert_eq!(code, 0, "{args:?}: {value}");
        value
    }

    /// A task made under the profile by `run` (which stops at what the task waits for, there being
    /// no terminal), or by `task new --hold`. Returns its id.
    fn made(&self, words: &[&str], more: &[&str], state: &str) -> String {
        let mut args = words.to_vec();
        args.extend_from_slice(&["do it", "--scope", &self.scope, "--profile", PROFILE]);
        args.extend_from_slice(more);
        let (code, stdout, stderr) = self.run(&self.with, &args);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        let list = self.json(&self.with, &["task", "list"]);
        assert_eq!(list[0]["state"], state, "{list}");
        list[0]["task_id"].as_str().unwrap().to_owned()
    }

    /// The task as `task show` gives it, read under `config`.
    fn view(&self, config: &Path, id: &str) -> Value {
        self.json(config, &["task", "show", id])
    }

    /// The command is refused `invalid_request`, naming the profile, and the task is as it was:
    /// the same state, the same pending item, no step and no event more.
    fn refused(&self, args: &[&str], id: &str) {
        let before = self.view(&self.without, id);
        let events = self.events(id);
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&self.without, &all);
        assert_ne!(code, 0, "{args:?} was not refused: {stdout}\n{stderr}");
        let error: Value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("{args:?}: not JSON ({e}): {stdout}\n{stderr}"));
        assert_eq!(
            error["error"]["kind"], "invalid_request",
            "{args:?}: {error}"
        );
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains(NOT_IN_POLICY),
            "{args:?}: names the profile: {error}"
        );
        let after = self.view(&self.without, id);
        assert_eq!(
            after["task"]["state"], before["task"]["state"],
            "{args:?}: {after}"
        );
        assert_eq!(
            after["pending_approval"], before["pending_approval"],
            "{args:?}"
        );
        assert_eq!(
            after["pending_question"], before["pending_question"],
            "{args:?}"
        );
        assert_eq!(after["plan"], before["plan"], "{args:?}");
        assert_eq!(
            self.events(id),
            events,
            "{args:?}: nothing was recorded for the refused command"
        );
    }

    /// The names of the task's events, in order.
    fn events(&self, id: &str) -> Vec<String> {
        let all = self.json(&self.without, &["events", id]);
        all.as_array()
            .unwrap_or_else(|| panic!("not a list: {all}"))
            .iter()
            .map(|e| e["record"]["event"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    /// The task is in `state`, as `task show` reads it under `config`.
    fn is(&self, config: &Path, id: &str, state: &str) {
        let view = self.view(config, id);
        assert_eq!(view["task"]["state"], state, "{view}");
    }
}

fn write_then_complete() -> Value {
    json!([
        {"decision": "act", "tool": "write_file",
         "arguments": {"path": "notes/out.txt", "content": "hello"}},
        {"decision": "complete", "summary": "done"},
    ])
}

/// REQ-APR-007: `approve` of an action, for a task whose profile the configuration no longer has,
/// is refused before the approval is recorded: the task stays `waiting_user` with its approval
/// pending and `task show` still shows the card. With the profile back, `approve` goes through
/// and the task runs to its end. Served, the refused `approve` returns (it did not, before 018b-7).
#[test]
fn req_apr_007_approve_of_an_action_is_refused_for_a_profile_the_configuration_no_longer_has() {
    let gone = Gone::new(&write_then_complete());
    let id = gone.made(&["run"], &[], "waiting_user");

    gone.refused(&["approve", &id], &id);
    // The card is still there, and the task still waits at it.
    let (code, card, stderr) = gone.run(&gone.without, &["task", "show", &id]);
    assert_eq!(code, 0, "{stderr}");
    assert!(card.contains("[a]pprove"), "{card}");
    assert!(
        card.contains("   [r]eject   [h]alt (reject and halt)   "),
        "{card}"
    );
    gone.is(&gone.without, &id, "waiting_user");

    // The profile is back.
    let (code, stdout, stderr) = gone.run(&gone.with, &["approve", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    // (Each command that runs a step is a process with the script at its start: the approved
    // action ran, and the step after it asks the script's first decision again.)
    let names = gone.events(&id);
    assert!(names.contains(&"approval.decided".to_owned()), "{names:?}");
    assert!(names.contains(&"action.finished".to_owned()), "{names:?}");
}

/// REQ-APR-010: `answer`, the same: the question stays pending, and the answer goes through once
/// the profile is back.
#[test]
fn req_apr_010_answer_is_refused_for_a_profile_the_configuration_no_longer_has() {
    let gone = Gone::new(&json!([
        {"decision": "ask_user", "question": "Which branch?"},
        {"decision": "complete", "summary": "done"},
    ]));
    let id = gone.made(&["run"], &[], "waiting_user");
    let before = gone.view(&gone.without, &id);
    assert_eq!(before["pending_question"]["status"], "pending", "{before}");

    gone.refused(&["answer", &id, "main"], &id);
    let after = gone.view(&gone.without, &id);
    assert_eq!(after["pending_question"]["status"], "pending", "{after}");
    assert_eq!(after["pending_question"]["text"], "Which branch?");

    let (code, stdout, stderr) = gone.run(&gone.with, &["answer", &id, "main"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let names = gone.events(&id);
    assert!(names.contains(&"question.answered".to_owned()), "{names:?}");
}

/// REQ-TASK-015: `approve` of a plan, the same: the plan stays to be decided, and its approval ends
/// the gate once the profile is back.
#[test]
fn req_task_015_approve_of_a_plan_is_refused_for_a_profile_the_configuration_no_longer_has() {
    let gone = Gone::new(&json!([
        {"decision": "plan", "steps": ["read a", "write b"]},
        {"decision": "complete", "summary": "done"},
    ]));
    let id = gone.made(&["run"], &["--plan-first"], "waiting_user");
    let before = gone.view(&gone.without, &id);
    assert_eq!(before["task"]["wait_kind"], "plan", "{before}");

    gone.refused(&["approve", &id], &id);
    let after = gone.view(&gone.without, &id);
    assert_eq!(after["task"]["wait_kind"], "plan", "{after}");
    assert_eq!(after["plan"]["version"], 1, "{after}");

    let (code, stdout, stderr) = gone.run(&gone.with, &["approve", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    gone.is(&gone.with, &id, "completed");
}

/// REQ-TASK-005: `task resume` of a held task, the same: it stays `created`, and starts once the
/// profile is back.
#[test]
fn req_task_005_resume_is_refused_for_a_profile_the_configuration_no_longer_has() {
    let gone = Gone::new(&json!([{"decision": "complete", "summary": "done"}]));
    let id = gone.made(&["task", "new"], &["--hold"], "created");

    gone.refused(&["task", "resume", &id], &id);
    gone.is(&gone.without, &id, "created");

    let (code, stdout, stderr) = gone.run(&gone.with, &["task", "resume", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    gone.is(&gone.with, &id, "completed");
}

/// REQ-APR-009 (external design §10.1): a revocation that rejects the pending action sets the task
/// running, and is never refused (it takes a permission away; it applies whatever the file says).
/// A task whose profile is gone is then running with nothing to run it but its next step, which
/// halts it `policy`, naming the profile: the command that follows the task is answered with that,
/// served as embedded, and the task is not left `running`. With the profile back, `resume` goes on.
#[test]
fn req_apr_009_a_task_set_running_under_a_profile_that_is_gone_is_halted_policy_naming_it() {
    let gone = Gone::new(&write_then_complete());
    let id = gone.made(&["run"], &[], "waiting_user");
    let granted = gone.json(&gone.with, &["grant", &id, "tool", "write_file"]);
    let grant = granted["grant_id"].as_str().unwrap().to_owned();
    gone.is(&gone.with, &id, "waiting_user");

    // The command that follows the task is answered: it returns, within the bound of the run.
    let (code, stdout, stderr) = gone.run(&gone.without, &["revoke", &id, &grant]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("the task's profile `scribe` is not in the configuration")
            && stdout.contains("halted `policy`")
            && stdout.contains(&format!("mimlys task resume {id}")),
        "the halt says why, naming the profile, and how to go on: {stdout}\n{stderr}"
    );
    let view = gone.view(&gone.without, &id);
    assert_eq!(view["task"]["state"], "halted", "{view}");
    assert_eq!(view["task"]["halt_reason"], "policy", "{view}");
    assert_eq!(
        view["task"]["halt_detail"],
        json!({"rule": "profile_not_in_policy", "profile": PROFILE}),
        "{view}"
    );

    // Resumed while the profile is gone: refused, and the task stays halted.
    gone.refused(&["task", "resume", &id], &id);
    gone.is(&gone.without, &id, "halted");
    // The profile back: the task goes on (it asks the script's first decision, the write, and
    // waits for its approval again).
    let (code, stdout, stderr) = gone.run(&gone.with, &["task", "resume", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    gone.is(&gone.with, &id, "waiting_user");
}

/// REQ-SCHED-002 (handoff 018b-7, item 3): a step that fails for another reason than the profile
/// (the task's workspace was removed under it) leaves the task `running` in the store with nothing
/// to run it. The command that follows it is answered with the error, and, served, the daemon's
/// `stop` does not wait for a pause that no step will take (it waited for LIM-O24, 700 s, which
/// is what kept the test that ends with such a task from ending). Unix: the workspace is removed
/// while a daemon may hold the store, which Windows would refuse.
#[cfg(unix)]
#[test]
fn req_sched_002_a_failed_step_answers_its_follower_and_does_not_hold_up_the_daemons_stop() {
    let gone = Gone::new(&write_then_complete());
    let id = gone.made(&["run"], &[], "waiting_user");
    std::fs::remove_dir_all(gone.world.data().join("workspaces").join(&id)).unwrap();

    let (code, stdout, stderr) = gone.run(&gone.with, &["--json", "approve", &id]);
    assert_ne!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains("no workspace for the task"), "{stdout}");
    gone.is(&gone.with, &id, "running");

    // Served, the daemon is stopped now, and answers: it has no pause to wait for.
    if common::served::enabled() {
        let (code, stdout, stderr) = gone.run(&gone.with, &["daemon", "stop"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
    }
}
