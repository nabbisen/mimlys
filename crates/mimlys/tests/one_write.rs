//! A creation is whole or absent, and a task an older release left without its base is told
//! plainly (REQ-PERS-003; RFC 019 decision 2; handoff 019a, item 2).
//!
//! The real binary is killed (`MIMLYS_CRASH_AT`, REQ-TEST-007) at each point of a creation, a copy
//! of the project and a fork, and the commands that follow read what is left. With
//! `MIMLYS_TEST_SERVED=1` the same commands go through a daemon, and the daemon is the process
//! that is killed.

use serde_json::Value;
use std::path::{Path, PathBuf};

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    dir: tempfile::TempDir,
    config: PathBuf,
    data: PathBuf,
    scopes: std::cell::Cell<u32>,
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
            scopes: std::cell::Cell::new(0),
        }
    }

    fn command(&self, args: &[&str], envs: &[(&str, &str)]) -> std::process::Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"));
        for (k, v) in envs {
            cmd.env(k, v);
        }
        cmd
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = run_bounded(&mut self.command(args, &[]), self.dir.path());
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

    /// A project of two files, a new one each call.
    fn scope(&self) -> PathBuf {
        let n = self.scopes.get();
        self.scopes.set(n + 1);
        let dir = self.dir.path().join(format!("scope{n}"));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("src/lib.rs"),
            format!("fn a{n}() -> i32 {{ 0 }}\n"),
        )
        .unwrap();
        std::fs::write(dir.join("src/old.rs"), "// to be deleted\n").unwrap();
        dir
    }

    /// A task that completed: the source of a fork.
    fn completed(&self) -> String {
        let scope = self.scope();
        let (code, value) = self.json(&["run", "edit", "--scope", scope.to_str().unwrap()]);
        assert_eq!(code, 0, "{value}");
        assert_eq!(value["task"]["state"], "completed", "{value}");
        value["task"]["task_id"].as_str().unwrap().to_owned()
    }

    /// A held task, made whole by the binary: its id.
    fn held(&self, goal: &str) -> String {
        let scope = self.scope();
        let (code, value) = self.json(&[
            "task",
            "new",
            goal,
            "--scope",
            scope.to_str().unwrap(),
            "--hold",
        ]);
        assert_eq!(code, 0, "{value}");
        value["task"]["task_id"].as_str().unwrap().to_owned()
    }

    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.data.join("mimlys.db")).unwrap()
    }

    fn count(&self, sql: &str) -> i64 {
        self.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn names(&self, dir: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.data.join(dir))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

/// REQ-PERS-003 (RFC 019 decision 2), REQ-TEST-007, REQ-PERS-010: the binary is killed at each
/// point of a creation, for a copy and for a fork: with the snapshot's journal open and no object
/// written, with its files durable and no row, at the creation's write before its commit, and
/// after it. After each kill:
///
/// - **no task is without the snapshot it starts from** (`base` for a copy, `fork` for a fork);
/// - before the commit there is no task and no event of one, and what is left is what a refused
///   creation leaves: the workspace copy no task claims, which `task prune` lists as `no task: left
///   by a refused creation` and removes only when asked;
/// - **nothing is deleted by itself** (REQ-PERS-010): the next command that writes leaves that copy
///   where it is, and it takes the snapshot journal, undoing it: the objects the dead snapshot
///   wrote are gone, the journal is gone, and no file is left that no row names;
/// - after the commit the task is there whole, and its journal is finished, not undone.
#[cfg(feature = "crash-injection")]
#[test]
fn req_pers_003_a_creation_killed_at_each_point_is_whole_or_absent() {
    for fork in [false, true] {
        for (target, committed) in [
            ("snapshot_files.journal", false),
            ("snapshot_files.after", false),
            ("create_task.before", false),
            ("create_task.after", true),
        ] {
            let env = Env::new();
            let source = fork.then(|| env.completed());
            let tasks_before = i64::from(fork);
            let objects_before = env.names("snapshots/objects");
            let scope = env.scope();
            let mut args = vec!["task", "new", "made", "--hold"];
            let scope_text = scope.to_str().unwrap().to_owned();
            match &source {
                Some(id) => args.extend(["--from-task", id]),
                None => args.extend(["--scope", &scope_text]),
            }
            let killed = run_bounded(
                &mut env.command(&args, &[("MIMLYS_CRASH_AT", target)]),
                env.dir.path(),
            );
            assert_ne!(
                killed.code(),
                0,
                "{target} fork={fork}: the binary is killed"
            );
            let what = format!("{target} fork={fork}");

            // No task is without the snapshot it starts from.
            assert_eq!(
                env.count(
                    "SELECT count(*) FROM tasks t WHERE NOT EXISTS \
                     (SELECT 1 FROM snapshots s WHERE s.task_id = t.task_id \
                      AND s.reason IN ('base', 'fork'))"
                ),
                0,
                "{what}: a task without its snapshot"
            );
            let created = |sql: &str| env.count(sql);
            if committed {
                assert_eq!(
                    created("SELECT count(*) FROM tasks"),
                    tasks_before + 1,
                    "{what}: the task is there"
                );
                let reason = if fork { "fork" } else { "base" };
                assert_eq!(
                    created(&format!(
                        "SELECT count(*) FROM snapshots s JOIN tasks t ON t.task_id = s.task_id \
                         WHERE s.reason = '{reason}' AND t.goal = 'made'"
                    )),
                    1,
                    "{what}: the starting snapshot"
                );
            } else {
                assert_eq!(
                    created("SELECT count(*) FROM tasks"),
                    tasks_before,
                    "{what}: no task"
                );
                assert_eq!(
                    created("SELECT count(*) FROM events WHERE name = 'task.created'"),
                    tasks_before,
                    "{what}: no event of a task that is not there"
                );
                assert_eq!(
                    created("SELECT count(*) FROM events WHERE name = 'workspace.materialized'"),
                    tasks_before,
                    "{what}: no event of its workspace"
                );
            }

            // What is left: the journal of the snapshot, and the workspace copy.
            let workspaces = env.names("workspaces");
            assert_eq!(
                workspaces.len(),
                (tasks_before + 1) as usize,
                "{what}: the copy is on disk, claimed or not"
            );
            assert_eq!(
                env.names("snapshots/pending").len(),
                1,
                "{what}: the snapshot's journal is open"
            );

            // The next command that writes recovers the journal and deletes nothing else.
            let (code, value) = env.json(&[
                "task",
                "new",
                "next",
                "--hold",
                "--scope",
                env.scope().to_str().unwrap(),
            ]);
            assert_eq!(code, 0, "{what}: {value}");
            assert_eq!(
                env.names("snapshots/pending"),
                Vec::<String>::new(),
                "{what}: the journal leaves no file"
            );
            let workspaces_now = env.names("workspaces");
            for name in &workspaces {
                assert!(
                    workspaces_now.contains(name),
                    "{what}: nothing is deleted by itself: {name} was"
                );
            }
            let manifests = env.names("snapshots/manifests").len() as i64;
            assert_eq!(
                manifests,
                env.count("SELECT count(*) FROM snapshots"),
                "{what}: every manifest has its row, and every row its manifest"
            );
            // Every object a file holds is named by a manifest: nothing is left that no row names.
            let objects = env.names("snapshots/objects");
            let manifest_text: String = env
                .names("snapshots/manifests")
                .iter()
                .map(|n| {
                    std::fs::read_to_string(env.data.join("snapshots/manifests").join(n)).unwrap()
                })
                .collect();
            for object in &objects {
                assert!(
                    manifest_text.contains(object.as_str()),
                    "{what}: object {object} is named by no manifest"
                );
            }
            assert!(objects.len() >= objects_before.len(), "{what}");
            // The file only the dead snapshot held is gone; the one a recorded snapshot holds stays.
            if source.is_none() {
                let own = mimlys_core::hash::hash_bytes(
                    std::fs::read(scope.join("src/lib.rs")).unwrap().as_slice(),
                );
                assert_eq!(
                    objects.contains(&own.as_str().to_owned()),
                    committed,
                    "{what}: the unrecorded snapshot's own object is undone, a recorded one's stays"
                );
            }

            // And the copy no task claims is listed by `task prune`, and removed when asked.
            let (code, plan) = env.json(&["task", "prune"]);
            assert_eq!(code, 0, "{what}: {plan}");
            let left = plan["no_task"].as_array().unwrap();
            if committed {
                assert!(left.is_empty(), "{what}: the task claims its copy: {plan}");
            } else {
                assert_eq!(left.len(), 1, "{what}: {plan}");
                assert_eq!(left[0]["reason"], "no task: left by a refused creation");
                let name = left[0]["name"].as_str().unwrap().to_owned();
                assert!(env.data.join("workspaces").join(&name).exists());
                let (code, pruned) = env.json(&["task", "prune", "--yes"]);
                assert_eq!(code, 0, "{what}: {pruned}");
                assert!(!env.data.join("workspaces").join(&name).exists(), "{what}");
                // The scope is free again: a task is made in it.
                if source.is_none() {
                    let (code, again) = env.json(&[
                        "task",
                        "new",
                        "again",
                        "--hold",
                        "--scope",
                        scope.to_str().unwrap(),
                    ]);
                    assert_eq!(code, 0, "{what}: {again}");
                }
            }
        }
    }
}

/// The store an older release left after a kill between its task's row and its base snapshot:
/// the task `created`, its events, its workspace, and no snapshot, no object (the rows written
/// directly, as the newer-store fixtures write theirs).
fn without_its_base(env: &Env, goal: &str) -> String {
    let id = env.held(goal);
    let conn = env.db();
    conn.execute("DELETE FROM snapshots WHERE task_id = ?1", [&id])
        .unwrap();
    conn.execute("DELETE FROM objects", []).unwrap();
    conn.execute(
        "DELETE FROM events WHERE task_id = ?1 AND name = 'workspace.snapshot'",
        [&id],
    )
    .unwrap();
    drop(conn);
    for dir in ["snapshots/objects", "snapshots/manifests"] {
        for entry in std::fs::read_dir(env.data.join(dir)).unwrap().flatten() {
            let path = entry.path();
            let mut permissions = std::fs::metadata(&path).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            std::fs::set_permissions(&path, permissions).unwrap();
            std::fs::remove_file(path).unwrap();
        }
    }
    id
}

/// The words of a task that an older release left without its base (RFC 019 decision 2, item 2).
fn the_words(id: &str) -> String {
    format!(
        "task {id} has no base snapshot: its creation was interrupted (by a release before 0.16). Cancel it and delete it: mimlys task cancel {id}, then mimlys task delete {id}"
    )
}

/// REQ-PERS-003 (RFC 019 decision 2): a store an older release left with a `created` task and no
/// base snapshot. `promote`, `promote --patch` and `rollback` with no snapshot named say, with the
/// kind `state`, that its creation was interrupted and the way out, and never `not found`; `task
/// cancel` and then `task delete` remove it; a fork from it (once it is cancelled) says the same.
#[test]
fn req_pers_003_a_task_without_its_base_is_told_and_can_be_cancelled_and_deleted() {
    let env = Env::new();
    let id = without_its_base(&env, "interrupted");
    let words = the_words(&id);
    for args in [
        vec!["promote", &id, "--yes"],
        vec!["promote", &id, "--patch"],
        vec!["rollback", &id],
    ] {
        let (code, value) = env.json(&args);
        assert_eq!(code, 1, "{args:?}: {value}");
        assert_eq!(value["error"]["kind"], "state", "{args:?}: {value}");
        assert_eq!(value["error"]["message"], words.as_str(), "{args:?}");
        let (code, _, stderr) = env.run(&args);
        assert_eq!(code, 1, "{args:?}");
        assert!(
            stderr.contains(&format!("error (state): {words}")),
            "{args:?}: {stderr}"
        );
        assert!(!stderr.contains("not found"), "{args:?}: {stderr}");
    }
    // The way out: cancel it, and a fork from it says the same; then delete it.
    let (code, cancelled) = env.json(&["task", "cancel", &id]);
    assert_eq!(code, 0, "{cancelled}");
    assert_eq!(cancelled["task"]["state"], "cancelled", "{cancelled}");
    let (code, value) = env.json(&["task", "new", "fork", "--from-task", &id, "--hold"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["error"]["kind"], "state", "{value}");
    assert_eq!(value["error"]["message"], words.as_str());
    let (code, deleted) = env.json(&["task", "delete", &id, "--yes"]);
    assert_eq!(code, 0, "{deleted}");
    // The audit stays, and the workspace and the files go.
    let (code, listed) = env.json(&["task", "list"]);
    assert_eq!(code, 0, "{listed}");
    let listed = listed.as_array().unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["footprint"]["workspace_bytes"], 0, "{listed:?}");
    assert_eq!(env.names("workspaces"), Vec::<String>::new());
}
