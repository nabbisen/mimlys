//! `mimlys task prune` (REQ-WS-014, RFC 013, handoff 013): lists the terminal
//! tasks that match with their footprints, asks once, deletes each as `task
//! delete` does; never a task that is not terminal; keeps a task whose
//! promotion is still reversible; keeps audits unless `--audit`; stops
//! cleanly on a failure.

use serde_json::Value;
use std::path::{Path, PathBuf};

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    dir: tempfile::TempDir,
    config: PathBuf,
    data: PathBuf,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let config = dir.path().join("config.toml");
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/m3/edit.json");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
                data.to_string_lossy(),
                script.to_string_lossy()
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            dir,
            config,
            data,
        }
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"));
        let out = run_bounded(&mut cmd, self.dir.path());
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

    fn scope(&self, name: &str) -> PathBuf {
        let dir = self.dir.path().join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn a() -> i32 { 0 }\n").unwrap();
        std::fs::write(dir.join("src/old.rs"), "// to be deleted\n").unwrap();
        dir
    }

    /// A task that ran to `completed` in a project of its own.
    fn completed(&self, name: &str) -> String {
        let scope = self.scope(name);
        let (code, value) = self.json(&["run", "edit", "--scope", scope.to_str().unwrap()]);
        assert_eq!(code, 0, "{value}");
        assert_eq!(value["task"]["state"], "completed", "{value}");
        value["task"]["task_id"].as_str().unwrap().to_owned()
    }

    /// A task held in `created` (not terminal).
    fn created(&self, name: &str) -> String {
        let scope = self.scope(name);
        let (code, value) = self.json(&[
            "task",
            "new",
            "held",
            "--scope",
            scope.to_str().unwrap(),
            "--hold",
        ]);
        assert_eq!(code, 0, "{value}");
        value["task"]["task_id"].as_str().unwrap().to_owned()
    }

    fn cancelled(&self, name: &str) -> String {
        let id = self.created(name);
        let (code, value) = self.json(&["task", "cancel", &id]);
        assert_eq!(code, 0, "{value}");
        id
    }

    /// Whether the task's workspace is still on disk.
    fn has_workspace(&self, id: &str) -> bool {
        self.data.join("workspaces").join(id).exists()
    }

    /// The ids `task list` shows.
    fn listed(&self) -> Vec<String> {
        let (code, value) = self.json(&["task", "list"]);
        assert_eq!(code, 0, "{value}");
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["task_id"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Makes a task's last change `days` days ago.
    fn age(&self, id: &str, days: i64) {
        let then = mimlys_core::clock::Instant::from_unix_millis(
            mimlys_core::clock::Clock::now(&mimlys_core::clock::SystemClock).unix_millis()
                - days * 86_400_000,
        )
        .unwrap()
        .to_rfc3339();
        let conn = rusqlite::Connection::open(self.data.join("mimlys.db")).unwrap();
        conn.execute(
            "UPDATE tasks SET updated_at = ?1, record = json_set(record, '$.updated_at', ?1) WHERE task_id = ?2",
            [&then, id],
        )
        .unwrap();
    }
}

fn index_of(text: &str, needle: &str) -> usize {
    text.lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("{needle:?} not in:\n{text}"))
}

/// REQ-WS-014: without `--yes` and without a terminal, prune lists the
/// terminal tasks with their footprints and the total, deletes nothing, and
/// says how to confirm; a task that is not terminal is not in the list.
#[test]
fn req_ws_014_prune_lists_first_and_deletes_nothing_unconfirmed() {
    let env = Env::new();
    let done = env.completed("a");
    let cancelled = env.cancelled("b");
    let held = env.created("c");
    let (code, stdout, stderr) = env.run(&["task", "prune"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains(&done) && stdout.contains(&cancelled),
        "{stdout}"
    );
    assert!(
        !stdout.contains(&held),
        "a task that is not terminal is not listed: {stdout}"
    );
    assert!(stdout.contains("total: 2 task(s)"), "{stdout}");
    assert!(stdout.contains("audit: kept"), "{stdout}");
    assert!(
        stdout.contains("nothing deleted; confirm with --yes"),
        "{stdout}"
    );
    assert_eq!(env.listed().len(), 3, "nothing was deleted");
    let (code, value) = env.json(&["task", "prune"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["confirmed"], false);
    assert_eq!(value["deleted"].as_array().unwrap().len(), 0);
    assert_eq!(value["tasks"].as_array().unwrap().len(), 2);
    assert!(value["total_bytes"].as_u64().unwrap() > 0, "{value}");
}

/// REQ-WS-014: with `--yes`, the listing comes before any deletion, each
/// result is reported, only terminal tasks go, and the audit stays.
#[test]
fn req_ws_014_prune_deletes_only_terminal_tasks_listing_first() {
    let env = Env::new();
    let done = env.completed("a");
    let cancelled = env.cancelled("b");
    let held = env.created("c");
    let (code, stdout, stderr) = env.run(&["task", "prune", "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let listed_last = index_of(&stdout, "audit: kept");
    let first_deleted = index_of(&stdout, "deleted ");
    assert!(
        listed_last < first_deleted,
        "the plan is shown before anything goes:\n{stdout}"
    );
    assert!(
        stdout.contains(&format!("deleted {done}"))
            && stdout.contains(&format!("deleted {cancelled}"))
    );
    assert!(stdout.contains("pruned 2 task(s)"), "{stdout}");
    assert!(!env.has_workspace(&done) && !env.has_workspace(&cancelled));
    assert!(
        env.has_workspace(&held),
        "only the task that is not terminal is left"
    );
    assert_eq!(
        env.listed().len(),
        3,
        "the audit of the deleted tasks stays"
    );
    // The audit stays: the deleted tasks' events are still there.
    let (code, events) = env.json(&["events", &done]);
    assert_eq!(code, 0);
    assert!(
        !events.as_array().unwrap().is_empty(),
        "the audit of {done} stays"
    );
    let (_, again) = env.json(&["task", "prune", "--yes"]);
    assert_eq!(again["tasks"].as_array().unwrap().len(), 0, "{again}");
}

/// REQ-WS-014: `--state` and `--older-than` filter.
#[test]
fn req_ws_014_prune_state_and_older_than_filter() {
    let env = Env::new();
    let old_done = env.completed("a");
    let new_done = env.completed("b");
    let old_cancelled = env.cancelled("c");
    env.age(&old_done, 10);
    env.age(&old_cancelled, 10);

    let (code, value) = env.json(&["task", "prune", "--state", "cancelled"]);
    assert_eq!(code, 0, "{value}");
    let ids = |v: &Value| -> Vec<String> {
        v["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["task_id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(ids(&value), std::slice::from_ref(&old_cancelled), "--state");
    let (_, value) = env.json(&["task", "prune", "--older-than", "7d"]);
    let mut got = ids(&value);
    got.sort();
    let mut want = vec![old_done.clone(), old_cancelled.clone()];
    want.sort();
    assert_eq!(got, want, "--older-than 7d: the task of today is not in");
    let (_, value) = env.json(&[
        "task",
        "prune",
        "--older-than",
        "7d",
        "--state",
        "completed",
    ]);
    assert_eq!(ids(&value), std::slice::from_ref(&old_done), "both");
    let (code, stdout, _) = env.run(&["task", "prune", "--older-than", "30d"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("no terminal task matches"), "{stdout}");
    // Deleting by the filter deletes just those.
    let (code, _) = env.json(&["task", "prune", "--older-than", "7d", "--yes"]);
    assert_eq!(code, 0);
    assert!(!env.has_workspace(&old_done) && !env.has_workspace(&old_cancelled));
    assert!(env.has_workspace(&new_done));
    // A state that is not terminal is refused.
    let (code, _, stderr) = env.run(&["task", "prune", "--state", "halted"]);
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("completed, failed, cancelled"), "{stderr}");
}

/// REQ-WS-014: a task whose promotion can still be reversed is kept and
/// listed with the reason; once the promotion is reversed it goes.
#[test]
fn req_ws_014_prune_keeps_a_task_whose_promotion_is_reversible() {
    let env = Env::new();
    let promoted = env.completed("a");
    let plain = env.completed("b");
    let (code, value) = env.json(&["promote", &promoted, "--yes"]);
    assert_eq!(code, 0, "{value}");
    let promotion = value["promotion"]["promotion_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let (code, stdout, stderr) = env.run(&["task", "prune", "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let kept_line = stdout.lines().find(|l| l.contains(&promoted)).unwrap();
    assert!(kept_line.contains("kept: promotion reversible"), "{stdout}");
    assert!(stdout.contains(&format!("deleted {plain}")), "{stdout}");
    assert!(!stdout.contains(&format!("deleted {promoted}")), "{stdout}");
    assert!(
        env.has_workspace(&promoted),
        "the promoted task is still there"
    );
    assert!(!env.has_workspace(&plain));
    // Its promotion can still be reversed from the backup.
    let (code, value) = env.json(&["rollback", &promoted, "--promotion", &promotion, "--yes"]);
    assert_eq!(code, 0, "{value}");
    let (code, stdout, _) = env.run(&["task", "prune", "--yes"]);
    assert_eq!(code, 0);
    assert!(stdout.contains(&format!("deleted {promoted}")), "{stdout}");
    assert!(!env.has_workspace(&promoted));
}

/// REQ-WS-014: `--audit` removes the events and records too.
#[test]
fn req_ws_014_prune_audit_removes_the_events_too() {
    let env = Env::new();
    let id = env.completed("a");
    let (code, stdout, _) = env.run(&["task", "prune", "--audit", "--yes"]);
    assert_eq!(code, 0, "{stdout}");
    assert!(
        stdout.contains("audit: the tasks' events and records go too"),
        "{stdout}"
    );
    let (code, events) = env.json(&["events", &id]);
    assert_eq!(code, 0);
    assert!(events.as_array().unwrap().is_empty(), "{events}");
    let (code, _) = env.json(&["task", "show", &id]);
    assert_eq!(code, 1, "the task record is gone");
}

/// REQ-WS-014: a failure midway stops the run: the tasks before it are gone,
/// the rest are untouched and named, the exit code says it did not finish.
/// (A trigger in the store refuses the removal of one task's snapshot rows, so that deletion
/// fails; the journal of the files it was to remove is then dropped, REQ-WS-012.)
#[test]
fn req_ws_014_prune_stops_at_a_failure_and_names_the_rest() {
    for json in [true, false] {
        let env = Env::new();
        let first = env.completed("a");
        let second = env.completed("b");
        let third = env.completed("c");
        {
            let conn = rusqlite::Connection::open(env.data.join("mimlys.db")).unwrap();
            conn.execute_batch(&format!(
                "CREATE TRIGGER refuse_one BEFORE DELETE ON snapshots WHEN old.task_id = '{second}' BEGIN SELECT RAISE(ABORT, 'refused'); END;"
            ))
            .unwrap();
        }
        if json {
            let (code, value) = env.json(&["task", "prune", "--yes"]);
            assert_eq!(code, 1, "{value}");
            assert_eq!(value["failed"]["task_id"], second.as_str(), "{value}");
            assert_eq!(
                value["untouched"],
                serde_json::json!([third.clone()]),
                "{value}"
            );
            assert_eq!(value["deleted"].as_array().unwrap().len(), 1, "{value}");
            assert_eq!(value["deleted"][0]["task_id"], first.as_str(), "{value}");
        } else {
            let (code, stdout, stderr) = env.run(&["task", "prune", "--yes"]);
            assert_eq!(code, 1, "{stdout}\n{stderr}");
            assert!(stdout.contains(&format!("deleted {first}")), "{stdout}");
            assert!(stdout.contains(&format!("failed  {second}")), "{stdout}");
            assert!(
                stderr.contains(&format!("prune stopped at {second}"))
                    && stderr.contains(&format!("not touched: {third}")),
                "{stderr}"
            );
        }
        // The first is gone; the third was not touched by the failed run.
        assert!(!env.has_workspace(&first), "deleted before the failure");
        assert!(env.has_workspace(&third), "never touched");
    }
}

/// A task that ran to `completed` in a project of `files` more files of its own, whose objects are
/// then each put in the place of a non-empty directory, which no removal of a file can
/// take (on every system, and with no privilege): the files its deletion leaves. Returns the id and
/// the paths, relative to the data directory, as the deletion names them.
fn completed_with_files_it_cannot_remove(
    env: &Env,
    name: &str,
    files: usize,
) -> (String, Vec<String>) {
    let extra = env.dir.path().join(name).join("extra");
    std::fs::create_dir_all(&extra).unwrap();
    let mut held = Vec::new();
    for i in 0..files {
        let text = format!(
            "file number {i} of {name}
"
        );
        std::fs::write(extra.join(format!("f{i}.txt")), &text).unwrap();
        held.push(format!(
            "snapshots/objects/{}",
            mimlys_core::hash::hash_bytes(text.as_bytes()).as_str()
        ));
    }
    let id = env.completed(name);
    for rel in &held {
        let path = env.data.join(rel);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(path.join("held")).unwrap();
    }
    held.sort();
    (id, held)
}

/// REQ-WS-014, REQ-WS-012: a prune over two tasks, the first deleted with files left, goes on: both
/// are deleted, the files left are listed by path (the line names the first ten, the report all of
/// them) and said to be left to the next start, `left` is in the report, the exit code is 1 so
/// that a script sees that files remain, and nothing is `failed` or `untouched`. The files are left
/// because the places of twelve of the first task's snapshot objects hold directories with
/// something in them (a way that needs no privilege and holds on every system); they are the
/// paths `left` names. A tree too deep to remove no longer leaves files: the removal works through
/// handles (`req_ws_012_a_tree_deeper_than_a_path_may_be_is_deleted_whole`), which is why the
/// files are left this way now.
#[test]
fn req_ws_014_a_prune_goes_on_past_a_task_deleted_with_files_left() {
    for json in [true, false] {
        let env = Env::new();
        // Twelve objects of its own: more paths than a line names.
        let (first, held) = completed_with_files_it_cannot_remove(&env, "a", 12);
        assert!(held.len() > 10, "{held:?}");
        let second = env.completed("b");
        if json {
            let (code, value) = env.json(&["task", "prune", "--yes"]);
            assert_eq!(
                code,
                1,
                "{}",
                &value.to_string()[..value.to_string().len().min(2000)]
            );
            let ids: Vec<&str> = value["deleted"]
                .as_array()
                .unwrap_or_else(|| panic!("{value}"))
                .iter()
                .map(|d| d["task_id"].as_str().unwrap())
                .collect();
            assert_eq!(ids, [first.as_str(), second.as_str()]);
            let left = value["left"].as_array().unwrap();
            assert_eq!(left.len(), 1, "only the first has files left");
            assert_eq!(left[0]["task_id"], first.as_str());
            let paths: Vec<&str> = left[0]["paths"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap())
                .collect();
            assert_eq!(paths, held, "every path, and only those");
            assert!(value["failed"].is_null() && value["untouched"] == serde_json::json!([]));
            // Handoff 018a-4: the report carries the error object beside it, `kind` first for a
            // script, and the report's own fields are as they were.
            assert_eq!(value["error"]["kind"], "internal", "{}", value["error"]);
            assert!(
                value["error"]["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("next start") && !m.contains("report it at")),
                "{}",
                value["error"]
            );
            assert_eq!(value["error"]["detail"], serde_json::json!({}));
        } else {
            let (code, stdout, stderr) = env.run(&["task", "prune", "--yes"]);
            assert_eq!(code, 1, "{stderr}");
            assert!(
                stdout.contains(&format!("task {first} is deleted")),
                "{stdout}"
            );
            assert!(stdout.contains("left to the next start"), "{stdout}");
            assert!(stdout.contains(&format!("deleted {second}")), "{stdout}");
            assert!(stdout.contains("pruned 2 task(s)"), "{stdout}");
            assert!(
                stderr.contains(&first) && stderr.contains("next start"),
                "{stderr}"
            );
            assert!(!stdout.contains("failed ") && !stderr.contains("prune stopped"));
            let line = format!("{} path(s) could not be removed", held.len());
            assert!(
                stdout.contains(&line) && stdout.contains(&format!("and {} more", held.len() - 10)),
                "a line lists the first ten paths and counts the rest: {}",
                &stdout[..stdout.len().min(600)]
            );
        }
        assert!(!env.has_workspace(&second), "the second was removed whole");
        assert!(!env.has_workspace(&first), "and so was the first");
    }
}

/// What a refused creation of an earlier release left: a copy of a scope in
/// `workspaces`, in a directory named like a task that has no row.
fn leave_a_workspace(env: &Env, n: u128, bytes: usize) -> String {
    let name = uuid::Uuid::from_u128(n).to_string();
    let tree = env.data.join("workspaces").join(&name).join("tree/src");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("lib.rs"), vec![b'x'; bytes]).unwrap();
    name
}

/// REQ-WS-014 (handoff 013c): the plan lists a workspace no task refers to as `no task:
/// left by a refused creation`, with its footprint, beside the tasks, and deletes nothing
/// unconfirmed; a task that is not terminal and its workspace are not in it; `--json` gives
/// the directories their own key.
#[test]
fn req_ws_014_prune_lists_a_workspace_no_task_refers_to() {
    let env = Env::new();
    let done = env.completed("a");
    let held = env.created("b");
    let left = leave_a_workspace(&env, 7, 4000);
    let (code, stdout, stderr) = env.run(&["task", "prune"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let line = stdout
        .lines()
        .find(|l| l.contains(&left))
        .unwrap_or_else(|| panic!("{left} is not listed:\n{stdout}"));
    assert!(
        line.contains("no task: left by a refused creation"),
        "{line}"
    );
    assert!(stdout.contains(&done), "{stdout}");
    assert!(
        !stdout.contains(&held),
        "a task's workspace is not one that no task refers to: {stdout}"
    );
    assert!(
        stdout.contains("nothing deleted; confirm with --yes"),
        "{stdout}"
    );
    assert!(env.data.join("workspaces").join(&left).exists());
    let (code, value) = env.json(&["task", "prune"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["confirmed"], false);
    let no_task = value["no_task"].as_array().unwrap();
    assert_eq!(no_task.len(), 1, "{value}");
    assert_eq!(no_task[0]["name"], left.as_str());
    assert_eq!(no_task[0]["reason"], "no task: left by a refused creation");
    assert!(no_task[0]["bytes"].as_u64().unwrap() >= 4000, "{value}");
    assert_eq!(value["tasks"].as_array().unwrap().len(), 1);
    assert!(
        value["total_bytes"].as_u64().unwrap() > no_task[0]["bytes"].as_u64().unwrap(),
        "the total holds the tasks' and the workspaces'"
    );
}

/// REQ-WS-014 (handoff 013c): with `--yes` the workspace no task refers to is removed under
/// the same confirmation, the terminal task goes as before, and what a task holds is kept (a
/// task that is not terminal; a directory that is not named like a task; a link).
#[test]
fn req_ws_014_prune_removes_a_workspace_no_task_refers_to_and_keeps_the_rest() {
    let env = Env::new();
    let done = env.completed("a");
    let held = env.created("b");
    let left = leave_a_workspace(&env, 7, 4000);
    let other = leave_a_workspace(&env, 8, 10);
    let strange = env.data.join("workspaces").join("notes");
    std::fs::create_dir_all(strange.join("tree")).unwrap();
    #[cfg(unix)]
    {
        let outside = env.dir.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("precious"), b"keep").unwrap();
        let link = uuid::Uuid::from_u128(9).to_string();
        std::os::unix::fs::symlink(&outside, env.data.join("workspaces").join(link)).unwrap();
        let (code, value) = env.json(&["task", "prune", "--yes"]);
        assert_eq!(code, 0, "{value}");
        assert!(
            outside.join("precious").exists(),
            "a link is never followed"
        );
    }
    #[cfg(not(unix))]
    {
        let (code, value) = env.json(&["task", "prune", "--yes"]);
        assert_eq!(code, 0, "{value}");
    }
    assert!(!env.data.join("workspaces").join(&left).exists());
    assert!(!env.data.join("workspaces").join(&other).exists());
    assert!(!env.has_workspace(&done));
    assert!(
        env.has_workspace(&held),
        "a task that is not terminal keeps its workspace"
    );
    assert!(
        strange.exists(),
        "a name that is not a task's is not this command's"
    );
    let (code, again) = env.json(&["task", "prune", "--yes"]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["no_task"], serde_json::json!([]), "{again}");
    assert_eq!(again["tasks"], serde_json::json!([]), "{again}");
}

/// REQ-WS-014 (handoff 013c), the report of a run: the text says what was removed and what it
/// freed, and `--json` names each directory removed under `no_task_removed` and counts it in
/// `freed_bytes`.
#[test]
fn req_ws_014_prune_reports_the_workspaces_it_removed() {
    let env = Env::new();
    let left = leave_a_workspace(&env, 7, 4000);
    let (code, stdout, stderr) = env.run(&["task", "prune", "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains(&format!("removed {left}"))
            && stdout.contains("pruned 0 task(s) and 1 workspace(s) with no task"),
        "{stdout}"
    );
    let left = leave_a_workspace(&env, 8, 4000);
    let (code, value) = env.json(&["task", "prune", "--yes"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["confirmed"], true);
    assert_eq!(value["no_task_removed"][0]["name"], left.as_str());
    assert!(value["freed_bytes"].as_u64().unwrap() >= 4000, "{value}");
    assert_eq!(value["no_task_left"], serde_json::json!([]));
    assert!(!env.data.join("workspaces").join(&left).exists());
}
