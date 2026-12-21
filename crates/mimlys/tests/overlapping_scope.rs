//! A run cut off, then a run on the same folder (handoff 018f-6, the walk-through's S2;
//! REQ-TASK-012, REQ-CLI-005, external design §5.4): the first `mimlys run` is stopped by SIGINT
//! while the model is asked, so its task is `paused` and still holds the folder; the second
//! `mimlys run` is refused, and its line names the task, says that it is paused, and names the
//! way on, once, with the kind said once. The advice works: `task cancel` frees the folder.
//!
//! Every verdict is read from state (the store's events, the task as a second process reads it,
//! the exit code and the second run's two streams); the delay of the scripted model (ten seconds) is far longer
//! than the signal needs to arrive after the step began.
//!
//! Unix only: the stop is SIGINT.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    /// A fake backend whose first answer comes after ten seconds: a run is cut off before it (the delay is
    /// not cut short by the stop; the stop is taken when it ends, and the task is paused then).
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let script_path = data.path().join("script.json");
        std::fs::write(&script_path, r#"[{"raw": "{}", "delay_ms": 10000}]"#).unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
                data.path().join("data").to_string_lossy(),
                script_path.to_string_lossy(),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    fn scope(&self) -> PathBuf {
        let dir = self.data.path().join("scope");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        dir
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .stdin(Stdio::null());
        cmd
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = run_bounded(&mut self.command(&all), self.data.path());
        assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
        serde_json::from_str(out.stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}\n{}", out.stdout, out.stderr))
    }
}

fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    done()
}

/// How many events named `name` the store holds, as a second process reads it (read-only).
fn count_events(data: &Path, name: &str) -> usize {
    rusqlite::Connection::open_with_flags(
        data.join("data/mimlys.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .and_then(|conn| {
        conn.query_row("select count(*) from events where name = ?1", [name], |r| {
            r.get::<_, i64>(0)
        })
    })
    .map_or(0, |n| usize::try_from(n).unwrap_or(0))
}

/// A first run, cut off while the model is asked: its task, paused, and the exit of the run.
fn cut_off_run(env: &Env, scope: &Path) -> String {
    let out_path = env.data.path().join("first.stdout");
    let err_path = env.data.path().join("first.stderr");
    let mut run = env
        .command(&["run", "fix the file", "--scope", scope.to_str().unwrap()])
        .stdout(std::fs::File::create(&out_path).unwrap())
        .stderr(std::fs::File::create(&err_path).unwrap())
        .spawn()
        .unwrap();
    // The step has begun: the model is being asked.
    let began = wait_for(Duration::from_secs(120), || {
        count_events(env.data.path(), "step.started") >= 1
    });
    if !began {
        let _ = run.kill();
        panic!(
            "the first run never began a step\n{}",
            std::fs::read_to_string(&err_path).unwrap_or_default()
        );
    }
    let _ = Command::new("kill")
        .args(["-INT", &run.id().to_string()])
        .status();
    let mut status = None;
    wait_for(Duration::from_secs(120), || {
        status = run.try_wait().unwrap();
        status.is_some()
    });
    let Some(status) = status else {
        let _ = run.kill();
        panic!("the first run did not end after SIGINT");
    };
    let stderr = std::fs::read_to_string(&err_path).unwrap_or_default();
    assert!(status.success(), "{status:?}\n{stderr}");
    let tasks = env.json(&["task", "list"]);
    assert_eq!(tasks.as_array().unwrap().len(), 1, "{tasks}");
    assert_eq!(tasks[0]["state"], "paused", "{tasks}\n{stderr}");
    tasks[0]["task_id"].as_str().unwrap().to_owned()
}

/// REQ-TASK-012, external design §5.4: the run cut off leaves its task `paused`, and a new `run`
/// on the same folder is refused in the words of the walk-through's fix: the task, `paused`, the
/// way on, the kind once. Nothing is created, and `--json` has the kind, the new message and no
/// other change.
#[test]
fn req_task_012_a_run_on_the_folder_of_a_cut_off_run_says_whose_it_is_and_the_way_on() {
    let env = Env::new();
    let scope = env.scope();
    let id = cut_off_run(&env, &scope);

    let second = run_bounded(
        &mut env.command(&[
            "run",
            "fix the file again",
            "--scope",
            scope.to_str().unwrap(),
        ]),
        env.data.path(),
    );
    assert_eq!(second.code(), 1, "{}\n{}", second.stdout, second.stderr);
    let line = format!(
        "error (conflict): task {id} is paused and holds an overlapping scope; resume it with `mimlys task resume {id}`, or end it with `mimlys task cancel {id}`"
    );
    assert_eq!(second.stderr.trim_end(), line, "{}", second.stdout);
    assert_eq!(
        second.stderr.matches("conflict").count(),
        1,
        "{}",
        second.stderr
    );
    assert!(!second.stderr.contains("active"), "{}", second.stderr);
    assert_eq!(
        env.json(&["task", "list"]).as_array().unwrap().len(),
        1,
        "nothing was created"
    );

    // `--json`: the kind, the message the new sentence, and the detail naming the holder.
    let json = run_bounded(
        &mut env.command(&[
            "--json",
            "run",
            "fix the file again",
            "--scope",
            scope.to_str().unwrap(),
        ]),
        env.data.path(),
    );
    assert_eq!(json.code(), 1, "{}\n{}", json.stdout, json.stderr);
    let error: Value = serde_json::from_str(json.stdout.trim()).unwrap();
    assert_eq!(error["error"]["kind"], "conflict", "{error}");
    assert_eq!(
        error["error"]["message"],
        format!(
            "conflict: task {id} is paused and holds an overlapping scope; resume it with `mimlys task resume {id}`, or end it with `mimlys task cancel {id}`"
        ),
        "{error}"
    );
    // The detail is the other task (RFC 019 decision 7), as a string, and nothing else.
    assert_eq!(
        error["error"]["detail"],
        serde_json::json!({ "with": id }),
        "{error}"
    );

    // The way on works: after `task cancel` the folder is free.
    let cancel = run_bounded(&mut env.command(&["task", "cancel", &id]), env.data.path());
    assert_eq!(cancel.code(), 0, "{}\n{}", cancel.stdout, cancel.stderr);
    let held = run_bounded(
        &mut env.command(&[
            "task",
            "new",
            "fix the file again",
            "--scope",
            scope.to_str().unwrap(),
            "--hold",
        ]),
        env.data.path(),
    );
    assert_eq!(held.code(), 0, "{}\n{}", held.stdout, held.stderr);
}
