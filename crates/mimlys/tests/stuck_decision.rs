//! A task that a release before 0.16 left waiting for a decision that was already made, and a verb
//! that ends pending work killed at its write (REQ-PERS-003; handoff 019a-2).
//!
//! The real binary runs a task to the approval card; the rows that a kill of 0.15's `reject` or
//! `task cancel` left are written directly (the approval decided or invalidated, the action still
//! `waiting_approval`, the step open, the task `waiting_user`; they were compared with the rows a
//! 0.15 binary left when killed after the decision). With `MIMLYS_TEST_SERVED=1` the same commands
//! go through a daemon.

use serde_json::{Value, json};
use std::path::PathBuf;

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    dir: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    /// A fake backend that proposes `write_file`, in a profile that asks for its approval.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let script = [
            json!({"decision": "act", "tool": "write_file", "arguments": {"path": "notes/out.txt", "content": "hello"}, "reason": "save the notes"}),
            json!({"decision": "complete", "summary": "done"}),
        ];
        let script_path = dir.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(&script).unwrap()).unwrap();
        let config = dir.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n[policy.profiles.workspace]\napproval_tools = [\"write_file\"]\n",
                dir.path().join("data").to_string_lossy(),
                script_path.to_string_lossy(),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            dir,
            config,
        }
    }

    fn run_with(&self, args: &[&str], envs: &[(&str, &str)]) -> (i32, String, String) {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "");
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let out = run_bounded(&mut cmd, self.dir.path());
        (out.code(), out.stdout, out.stderr)
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        self.run_with(args, &[])
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        let value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
        (code, value)
    }

    /// `run` without a terminal stops at the approval card: the task's id.
    fn waiting_task(&self) -> String {
        let scope = self.dir.path().join("scope");
        std::fs::create_dir_all(&scope).unwrap();
        let (code, stdout, stderr) =
            self.run(&["run", "write it", "--scope", scope.to_str().unwrap()]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        let (_, tasks) = self.json(&["task", "list"]);
        assert_eq!(tasks[0]["state"], "waiting_user");
        tasks[0]["task_id"].as_str().unwrap().to_owned()
    }

    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.dir.path().join("data/mimlys.db")).unwrap()
    }

    fn count(&self, sql: &str) -> i64 {
        self.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn state(&self, id: &str) -> String {
        let (code, view) = self.json(&["task", "show", id]);
        assert_eq!(code, 0, "{view}");
        view["task"]["state"].as_str().unwrap().to_owned()
    }
}

fn the_words(id: &str) -> String {
    format!(
        "task {id} waits for a decision that was already made: its last write was interrupted (by a release before 0.16). Cancel it: mimlys task cancel {id}"
    )
}

/// REQ-PERS-003 (handoff 019a-2, item 2): a task that a release before 0.16 left `waiting_user`
/// with its approval decided (a `reject`, or a revoke, killed after the decision) or invalidated
/// (a `task cancel` killed after the invalidation) and nothing pending. `approve` and `reject` say
/// so, with the kind `state` and the way out, where they said `approval not found`; `task show`
/// shows the task as the store holds it (waiting, with no card); `task cancel` and then `task
/// delete` remove it.
#[test]
fn req_pers_003_a_task_left_waiting_for_a_decision_already_made_is_told_and_can_be_cancelled() {
    for (status, ended) in [
        ("rejected", false),
        ("invalidated", false),
        // A kill after the action's own end, before the step's outcome.
        ("rejected", true),
    ] {
        let env = Env::new();
        let id = env.waiting_task();
        env.db()
            .execute(
                "UPDATE approvals SET status = ?1, record = json_set(record, '$.status', ?1)",
                [status],
            )
            .unwrap();
        if ended {
            env.db()
                .execute(
                    "UPDATE actions SET status = 'rejected', record = json_set(record, '$.status', 'rejected', '$.code', 'approval_rejected', '$.finished_at', '2026-12-14T00:00:00.000Z')",
                    [],
                )
                .unwrap();
        }
        let what = format!("{status} ended={ended}");
        let words = the_words(&id);
        for verb in [vec!["approve", &id], vec!["reject", &id]] {
            let (code, value) = env.json(&verb);
            assert_eq!(code, 1, "{what} {verb:?}: {value}");
            assert_eq!(value["error"]["kind"], "state", "{what} {verb:?}: {value}");
            assert_eq!(value["error"]["message"], words.as_str(), "{what} {verb:?}");
            let (code, _, stderr) = env.run(&verb);
            assert_eq!(code, 1, "{what} {verb:?}");
            assert!(
                stderr.contains(&format!("error (state): {words}")),
                "{what} {verb:?}: {stderr}"
            );
            assert!(!stderr.contains("not found"), "{what} {verb:?}: {stderr}");
        }
        // What `task show` and `status` show is what the store holds: a task that waits, with no
        // card (unchanged).
        let (code, view) = env.json(&["task", "show", &id]);
        assert_eq!(code, 0, "{what}: {view}");
        assert_eq!(view["task"]["state"], "waiting_user", "{what}");
        assert!(view["pending_approval"].is_null(), "{what}: {view}");
        // The way out.
        let (code, cancelled) = env.json(&["task", "cancel", &id]);
        assert_eq!(code, 0, "{what}: {cancelled}");
        assert_eq!(cancelled["task"]["state"], "cancelled", "{what}");
        assert_eq!(env.state(&id), "cancelled", "{what}");
        let (code, deleted) = env.json(&["task", "delete", &id, "--yes"]);
        assert_eq!(code, 0, "{what}: {deleted}");
    }
}

/// REQ-PERS-003, REQ-TEST-007 (handoff 019a-2): `reject` and `task cancel` of a task that waits for
/// an approval are killed at their one write, before and after its commit. Before: the task is as
/// it was, waiting with its approval pending, `events` and `task show` agree, and the verb can be
/// run again, whole. After: the verb is whole, with nothing pending.
#[cfg(feature = "crash-injection")]
#[test]
fn req_pers_003_a_verb_killed_at_its_write_leaves_the_approval_pending_or_the_verb_whole() {
    for verb in [vec!["reject"], vec!["task", "cancel"]] {
        for phase in ["before", "after"] {
            let env = Env::new();
            let id = env.waiting_task();
            let mut args = verb.clone();
            args.push(&id);
            let target = format!("work_ended.{phase}");
            let (code, _, _) = env.run_with(&args, &[("MIMLYS_CRASH_AT", &target)]);
            assert_ne!(code, 0, "{verb:?} {target}: the binary is killed");
            let what = format!("{verb:?} {target}");
            let pending = env.count("SELECT count(*) FROM approvals WHERE status = 'pending'");
            let open_steps = env.count(
                "SELECT count(*) FROM steps WHERE json_extract(record, '$.outcome') IS NULL",
            );
            let state = env.state(&id);
            // The task row and its last `task.state_changed` tell the same story.
            let told: String = env
                .db()
                .query_row(
                    "SELECT json_extract(record, '$.to') FROM events WHERE name = 'task.state_changed' ORDER BY position DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(told, state, "{what}: events and task show");
            if phase == "before" {
                assert_eq!((pending, open_steps), (1, 1), "{what}");
                assert_eq!(state, "waiting_user", "{what}");
                assert_eq!(
                    env.count(
                        "SELECT count(*) FROM events WHERE name IN ('approval.decided', 'approval.invalidated', 'action.finished', 'step.finished')"
                    ),
                    0,
                    "{what}: nothing of the verb was written"
                );
                // Run again, whole.
                let (code, value) = env.json(&args);
                assert_eq!(code, 0, "{what}: {value}");
                // The first request is decided (a `reject` that lets the task go on may meet the
                // model's next proposal, and wait for that).
                assert_eq!(
                    env.count(
                        "SELECT count(*) FROM approvals WHERE status IN ('rejected', 'invalidated')"
                    ),
                    1,
                    "{what}: {value}"
                );
                assert_eq!(
                    env.count("SELECT count(*) FROM events WHERE name = 'action.finished'"),
                    1,
                    "{what}"
                );
            } else {
                assert_eq!((pending, open_steps), (0, 0), "{what}");
                assert_ne!(state, "waiting_user", "{what}");
                let expected = if verb[0] == "reject" {
                    "running"
                } else {
                    "cancelled"
                };
                assert_eq!(state, expected, "{what}");
            }
        }
    }
}

fn the_line(id: &str) -> String {
    format!(
        "its approval was already decided: its last write was interrupted (by a release before 0.16). Cancel it: mimlys task cancel {id}"
    )
}

/// REQ-PERS-003 (handoff 019a-3, item 4): `task show` of a task that a release before 0.16 left
/// waiting for an approval that was decided prints one line under the state, in its text form
/// only. `--json` and `status` show the store as they did. A task that waits with its approval
/// pending prints no such line.
#[test]
fn req_pers_003_task_show_says_what_to_do_for_a_decision_already_made() {
    let env = Env::new();
    let id = env.waiting_task();
    // Waiting, with its approval pending: no line, in text or in JSON.
    let (code, text, stderr) = env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{text}\n{stderr}");
    assert!(
        text.contains("Approval required"),
        "the card is shown: {text}"
    );
    assert!(!text.contains("already decided"), "{text}");
    let (_, pending_json) = env.json(&["task", "show", &id]);
    let (_, pending_status) = env.json(&["status"]);

    env.db()
        .execute(
            "UPDATE approvals SET status = 'rejected', record = json_set(record, '$.status', 'rejected')",
            [],
        )
        .unwrap();
    let (code, text, stderr) = env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{text}\n{stderr}");
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with("state "))
        .expect("the state line");
    assert_eq!(
        lines[at + 1].trim_start(),
        the_line(&id),
        "one line, under the state: {text}"
    );
    assert_eq!(
        text.matches("already decided").count(),
        1,
        "once, and only: {text}"
    );
    // `--json` shows the store as it is: no word of the line, and no new field.
    let (code, json) = env.json(&["task", "show", &id]);
    assert_eq!(code, 0, "{json}");
    assert!(!json.to_string().contains("already decided"), "{json}");
    assert_eq!(
        json.as_object().unwrap().keys().collect::<Vec<_>>(),
        pending_json.as_object().unwrap().keys().collect::<Vec<_>>(),
        "the same fields as for a task that waits with its approval pending"
    );
    assert!(json["pending_approval"].is_null(), "{json}");
    // `status` is not changed.
    let (_, status) = env.json(&["status"]);
    assert_eq!(
        status.as_object().unwrap().keys().collect::<Vec<_>>(),
        pending_status
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>()
    );
    let (_, status_text, _) = env.run(&["status"]);
    assert!(!status_text.contains("already decided"), "{status_text}");
    // A task that does not wait for an approval prints none, nor a task cancelled after it.
    let (code, _, _) = env.run(&["task", "cancel", &id]);
    assert_eq!(code, 0);
    let (_, text, _) = env.run(&["task", "show", &id]);
    assert!(!text.contains("already decided"), "{text}");
}
