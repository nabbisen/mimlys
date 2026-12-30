//! A run without its worker (RFC 021 Amendment 2; handoff 021d). With `mimlys` copied without
//! `mimlys-worker`, nothing loses its confinement: the built-in file tools run in `mimlys`
//! itself, through a handle that reaches only the task's copy of the project, and what is lost is
//! `run_script`, `run_wasm` and host tools. The reason says so: what is missing, where it was
//! looked for and what to do, once per clause and not as the operating system's error. The
//! worker's path is named by `MIMLYS_WORKER_BIN` (debug builds), as the other suites name theirs.

mod common;

use common::run_bounded;
use common::world::World;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A path that is not a file, in a directory that exists (the executable's name of the platform).
fn missing_worker(dir: &Path) -> PathBuf {
    dir.join(if cfg!(windows) {
        "mimlys-worker.exe"
    } else {
        "mimlys-worker"
    })
}

/// The reason a clause of `status` gives: its text, after `unavailable: ` in the table's words.
fn reason(clause: &Value) -> String {
    clause["reason"]
        .as_str()
        .unwrap_or_else(|| panic!("a clause that is unavailable gives its reason: {clause}"))
        .to_owned()
}

/// `status`, with the worker missing: the tier is `core`, and each mandatory clause is unavailable
/// with a reason that names the file that is not there, where it was looked for, and what to do.
/// The operating system's error is not in it.
#[test]
fn a_worker_that_is_not_there_is_named_by_every_clause_of_the_status() {
    let world = World::new();
    let config = world.with_script();
    let worker = missing_worker(world.dir.path());
    let mut cmd = world.command(Some(&config), &["--json", "status"]);
    cmd.env("MIMLYS_WORKER_BIN", &worker);
    let out = run_bounded(&mut cmd, world.dir.path());
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    let status: Value = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(status["tier"], "core", "{status}");
    let clauses = status["clauses"].as_object().unwrap();
    assert!(!clauses.is_empty(), "{status}");
    let name = worker.file_name().unwrap().to_string_lossy().into_owned();
    for (clause, state) in clauses {
        assert_eq!(state["state"], "unavailable", "{clause}: {state}");
        let why = reason(state);
        assert!(
            why.contains(&format!("`{name}` is not at `"))
                && why.contains(&worker.to_string_lossy().into_owned())
                && why.contains("put it beside `mimlys` (Install)"),
            "{clause}: {why}"
        );
        assert!(!why.contains("cannot spawn"), "{clause}: {why}");
        assert!(
            why.chars().count() <= mimlys_core::limits::LIM_I5_MESSAGE_CHARS,
            "{clause}: {why}"
        );
    }
}

/// A task of the file tools is as safe without the worker, and runs: `write_file` writes in the
/// task's copy; `run_wasm` ends with the cause `sandbox_fault` and the detail `unavailable` (the host fault of the worker that is not reached) (external design §18: a worker
/// that cannot be reached is an execution's outcome, not an error of the command), and the log
/// names the missing file.
#[test]
fn without_its_worker_a_file_tool_still_runs_and_run_wasm_ends_unavailable() {
    let scope = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(scope.path().join("tools")).unwrap();
    std::fs::write(scope.path().join("tools/hello.wasm"), b"\0asm\x01\0\0\0").unwrap();
    let data = tempfile::tempdir().unwrap();
    let registry = common::Registry::new();
    let worker = missing_worker(data.path());
    let mut cmd = common::mimlys_testloop_in(&registry);
    cmd.args([
        "--script",
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/worker_missing/script.json")
            .to_str()
            .unwrap(),
        "--data-dir",
        data.path().to_str().unwrap(),
        "--scope",
        scope.path().to_str().unwrap(),
        "--log",
        "info,mimlys_worker=debug",
    ]);
    cmd.env_clear();
    for key in ["PATH", "SYSTEMROOT", "TEMP", "TMP", "HOME", "USERPROFILE"] {
        if let Ok(v) = std::env::var(key) {
            cmd.env(key, v);
        }
    }
    cmd.env("MIMLYS_WORKER_BIN", &worker);
    cmd.env("MIMLYS_RUN_DIR", registry.path());
    let out = run_bounded(&mut cmd, data.path());
    assert!(out.status.success(), "{}", out.stderr);
    let report: Value = serde_json::from_str(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}\n{}", out.stdout, out.stderr));
    let observations = report["observations"].as_array().unwrap();
    assert_eq!(observations.len(), 2, "{report}");
    assert_eq!(
        observations[0]["status"], "succeeded",
        "{}",
        observations[0]
    );
    assert_eq!(observations[1]["status"], "failed", "{}", observations[1]);
    assert_eq!(
        observations[1]["cause"]["cause"], "sandbox_fault",
        "{}",
        observations[1]
    );
    assert_eq!(
        observations[1]["cause"]["detail"], "unavailable",
        "{}",
        observations[1]
    );
    assert!(
        out.stderr.contains("spawn failed:") && out.stderr.contains("is not at `"),
        "the log names the missing file:\n{}",
        out.stderr
    );
    // The execution that cannot be made halts the task `tool_unavailable` (the disposition of an
    // unreachable worker, `action.rs`), after the file tool had run in `mimlys` itself.
    assert_eq!(
        report["state"],
        serde_json::json!({"state": "halted", "halt_reason": "tool_unavailable"}),
        "{}",
        out.stderr
    );
}
