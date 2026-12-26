//! The M1 demonstration (external design §23; requirements §26) through the
//! `mimlys-testloop` harness: the scripted task end to end, the completion
//! check, the existence-leak check, questions, rejection, the environment
//! allow-list, and crash injection at every persistence point.

use serde_json::Value;
use std::path::{Path, PathBuf};

mod common;
use common::run_bounded;

fn script(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/m1")
        .join(name)
}

fn scope() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/lib.rs"), "fn a() -> i32 { 0 }\n").unwrap();
    dir
}

struct Run {
    status: std::process::ExitStatus,
    report: Option<Value>,
    stderr: String,
}

/// One run alone: its registry is its own, made for it and removed with it.
fn testloop(args: &[&str], envs: &[(&str, &str)]) -> Run {
    testloop_in(args, envs, &common::Registry::new())
}

/// One run of an environment: it names the environment's registry, which the environment's other
/// runs name too.
fn testloop_in(args: &[&str], envs: &[(&str, &str)], registry: &common::Registry) -> Run {
    let mut cmd = common::mimlys_testloop_in(registry);
    cmd.args(args);
    // REQ-PRIV-003: an explicit allow-listed environment for the child.
    cmd.env_clear();
    for key in ["PATH", "SYSTEMROOT", "TEMP", "TMP", "HOME", "USERPROFILE"] {
        if let Ok(v) = std::env::var(key) {
            cmd.env(key, v);
        }
    }
    // The registry of the user's runtimes (RFC 013) is the run's own: `env_clear` dropped the one
    // that `mimlys_testloop()` set, and the user's real registry, which every run of this suite
    // shares (two slots), made an execution wait for the others' (handoff 015b-3, item 3).
    cmd.env("MIMLYS_RUN_DIR", registry.path());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let streams = tempfile::tempdir().expect("a directory for the streams");
    let out = run_bounded(&mut cmd, streams.path());
    Run {
        status: out.status,
        report: serde_json::from_str(&out.stdout).ok(),
        stderr: out.stderr,
    }
}

fn demo_args<'a>(data: &'a str, scope: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec![
        "--script",
        Box::leak(
            script("demo.json")
                .to_string_lossy()
                .into_owned()
                .into_boxed_str(),
        ),
        "--data-dir",
        data,
        "--scope",
        scope,
        "--approval-tool",
        "write_file",
    ];
    v.extend_from_slice(extra);
    v
}

fn names(report: &Value) -> Vec<String> {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_owned())
        .collect()
}

fn action_events(report: &Value, action_id: &str) -> Vec<String> {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action_id"].as_str() == Some(action_id))
        .map(|e| e["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The events of one action as the report holds them, each with its fields: what a failing
/// comparison of names shows (`task.admission_changed` says its `state`, `reason` and
/// `slots_taken`).
fn action_event_details(report: &Value, action_id: &str) -> String {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action_id"].as_str() == Some(action_id))
        .map(|e| format!("{} {}", e["position"], e["detail"]))
        .collect::<Vec<_>>()
        .join("\n")
}

/// External design §23, M1: create → plan → act → validate → approval →
/// execute → observe → complete, with the eight lines per action, the
/// rendered approval text and `completion = asserted`.
#[test]
fn m1_demonstration_asserted() {
    let scope = scope();
    let data = tempfile::tempdir().unwrap();
    let run = testloop(
        &demo_args(
            data.path().to_str().unwrap(),
            scope.path().to_str().unwrap(),
            &[],
        ),
        &[],
    );
    assert!(run.status.success(), "{}", run.stderr);
    let report = run.report.unwrap();
    assert_eq!(
        report["state"],
        serde_json::json!({"state": "completed", "completion": "asserted"})
    );
    let steps = report["steps"].as_array().unwrap();
    let outcomes: Vec<&str> = steps
        .iter()
        .map(|s| s["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(
        outcomes,
        [
            "continued",
            "continued",
            "continued",
            "continued",
            "completed"
        ]
    );
    let actions = report["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 3);
    assert!(
        actions.iter().all(|a| a["status"] == "succeeded"),
        "{actions:?}"
    );
    let write = &actions[1];
    assert_eq!(write["tool"], "write_file");
    assert_eq!(
        action_events(&report, write["action_id"].as_str().unwrap()),
        [
            "action.proposed",
            "decision.received",
            "approval.requested",
            "approval.decided",
            "action.authorized",
            "action.started",
            "workspace.snapshot",
            "execution.finished",
            "action.finished",
            "step.finished"
        ],
        "a write action: the before snapshot reuses the base (same tree), the after snapshot is new (REQ-WS-004); its events:\n{}",
        action_event_details(&report, write["action_id"].as_str().unwrap())
    );
    assert_eq!(
        action_events(&report, actions[0]["action_id"].as_str().unwrap()),
        [
            "action.proposed",
            "decision.received",
            "action.authorized",
            "action.started",
            "execution.finished",
            "action.finished",
            "step.finished"
        ]
    );
    let approvals = report["approvals"].as_array().unwrap();
    assert_eq!(approvals.len(), 1);
    assert_eq!(approvals[0]["status"], "consumed");
    let text = approvals[0]["text"].as_str().unwrap();
    assert!(
        text.contains("Tool") && text.contains("write_file"),
        "{text}"
    );
    assert!(
        text.contains("Effect") && text.contains("workspace_write"),
        "{text}"
    );
    assert!(
        text.contains("Model's stated reason (untrusted): \"apply the fix\""),
        "{text}"
    );
    assert_eq!(
        report["requests"], 5,
        "one model request per decision, none for the approval"
    );
    let n = names(&report);
    assert_eq!(n[0], "task.created");
    // The task ends with its last step, and the events say so: the final step's own events are
    // the last ones, `step.finished` and the `task.state_changed` to `completed`, in whichever
    // order the report finds them. The runtime commits the step's end with the task's new state
    // (`step.finished`) and appends `task.state_changed` after it, so that a reader that sees the
    // task `completed` may read the events before the second one is written: external design §17.1
    // lists the events and promises no order among them, and the state is `completed` above
    // (Rosetta, run 46266078066, found `step.finished` last). The state is what is judged here,
    // not the order of two events written one after the other.
    let last_step = n.iter().rposition(|name| name == "step.started").unwrap();
    let tail = &n[last_step..];
    assert!(
        tail.iter().all(|name| [
            "step.started",
            "decision.received",
            "step.finished",
            "task.state_changed"
        ]
        .contains(&name.as_str())),
        "nothing but the last step's own events follows its start: {tail:?}"
    );
    assert!(
        tail.iter().any(|name| name == "step.finished"),
        "the last step finished: {tail:?}"
    );
    // The workspace has the fix; the project does not (INV-10).
    let task_id = report["task_id"].as_str().unwrap();
    let tree = data
        .path()
        .join("workspaces")
        .join(task_id)
        .join("tree/src/lib.rs");
    assert_eq!(
        std::fs::read_to_string(tree).unwrap(),
        "fn a() -> i32 { 1 }\n"
    );
    assert_eq!(
        std::fs::read_to_string(scope.path().join("src/lib.rs")).unwrap(),
        "fn a() -> i32 { 0 }\n"
    );
}

/// External design §5.3: with a completion check the task ends `verified`
/// after the check's action, proposed by the runtime, succeeds.
#[test]
fn m1_demonstration_verified() {
    let scope = scope();
    let data = tempfile::tempdir().unwrap();
    let run = testloop(
        &demo_args(
            data.path().to_str().unwrap(),
            scope.path().to_str().unwrap(),
            &[
                "--completion-check",
                r#"{"tool":"read_file","arguments":{"path":"src/lib.rs"}}"#,
            ],
        ),
        &[],
    );
    assert!(run.status.success(), "{}", run.stderr);
    let report = run.report.unwrap();
    assert_eq!(
        report["state"],
        serde_json::json!({"state": "completed", "completion": "verified"})
    );
    let actions = report["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 4, "the check is the fourth action");
    let check = &actions[3];
    let events = report["events"].as_array().unwrap();
    let proposed = events
        .iter()
        .find(|e| e["name"] == "action.proposed" && e["action_id"] == check["action_id"])
        .unwrap();
    assert_eq!(
        proposed["actor"], "runtime",
        "the check is proposed by the runtime, not the model"
    );
    assert_eq!(report["requests"], 5);
}

/// External design §23 / INV-03: an out-of-scope path that exists and one
/// that does not yield byte-identical `denied` feedback.
/// REQ-SEC-005 (external design §6.3), the existence leak end to end: the
/// feedback the model receives for the two paths is the same text, and
/// nothing was proposed or run.
/// REQ-TEST-005 (external design §6.3), the same `denied` whether or not the path exists (end to end).
#[test]
fn m1_existence_leak() {
    let scope = scope();
    let data = tempfile::tempdir().unwrap();
    let run = testloop(
        &[
            "--script",
            script("escape.json").to_str().unwrap(),
            "--data-dir",
            data.path().to_str().unwrap(),
            "--scope",
            scope.path().to_str().unwrap(),
        ],
        &[],
    );
    assert!(run.status.success(), "{}", run.stderr);
    let report = run.report.unwrap();
    assert_eq!(report["state"]["state"], "failed");
    let steps = report["steps"].as_array().unwrap();
    assert_eq!(steps[0]["rejection"], "denied");
    assert_eq!(steps[1]["rejection"], "denied");
    let third = report["feedback"][2].as_array().unwrap();
    let first_rejection = third[0].as_str().unwrap();
    let second_rejection = third[1].as_str().unwrap();
    assert!(first_rejection.contains("denied"), "{first_rejection}");
    assert_eq!(
        first_rejection, second_rejection,
        "the feedback must not reveal whether the path exists"
    );
    // Handoff 002c: the model is told the reason and what to change, and the path is not repeated.
    assert!(
        first_rejection.contains("\"reason\":\"path_outside_workspace\"")
            && first_rejection.contains("relative to the workspace root"),
        "{first_rejection}"
    );
    assert!(
        !first_rejection.contains("shadow") && !first_rejection.contains("does-not-exist"),
        "{first_rejection}"
    );
    assert!(
        report["actions"].as_array().unwrap().is_empty(),
        "nothing was proposed, nothing ran"
    );
}

/// REQ-APR-010: a question waits; the answer enters the next context.
#[test]
fn m1_question_round_trip() {
    let scope = scope();
    let data = tempfile::tempdir().unwrap();
    let run = testloop(
        &[
            "--script",
            script("question.json").to_str().unwrap(),
            "--data-dir",
            data.path().to_str().unwrap(),
            "--scope",
            scope.path().to_str().unwrap(),
            "--answer",
            "tests/it.rs",
        ],
        &[],
    );
    assert!(run.status.success(), "{}", run.stderr);
    let report = run.report.unwrap();
    assert_eq!(report["state"]["state"], "completed");
    let n = names(&report);
    assert!(
        n.contains(&"question.asked".to_owned()) && n.contains(&"question.answered".to_owned())
    );
    assert_eq!(report["steps"][0]["outcome"], "waited");
}

/// REQ-APR-007: reject and halt ends the task `approval_rejected`.
#[test]
fn m1_reject_and_halt() {
    let scope = scope();
    let data = tempfile::tempdir().unwrap();
    let run = testloop(
        &demo_args(
            data.path().to_str().unwrap(),
            scope.path().to_str().unwrap(),
            &["--decide", "halt"],
        ),
        &[],
    );
    assert!(run.status.success(), "{}", run.stderr);
    let report = run.report.unwrap();
    assert_eq!(
        report["state"],
        serde_json::json!({"state": "halted", "halt_reason": "approval_rejected"})
    );
    assert_eq!(report["approvals"][0]["status"], "rejected");
    assert_eq!(report["actions"][1]["status"], "rejected");
    assert_eq!(report["actions"][1]["code"], "approval_rejected");
    let task_id = report["task_id"].as_str().unwrap();
    let tree = data
        .path()
        .join("workspaces")
        .join(task_id)
        .join("tree/src/lib.rs");
    assert_eq!(
        std::fs::read_to_string(tree).unwrap(),
        "fn a() -> i32 { 0 }\n",
        "the rejected write never ran"
    );
}

/// REQ-PRIV-003: a child process receives only the allow-listed
/// environment: a variable present in the parent (passed to a first child
/// to prove it is there) is absent from the allow-listed child.
/// INV-14 (external design §21.2), child environments: a secret-shaped
/// variable of the parent (`MIMLYS_SECRET_PROBE`) is absent from the child
/// unless it is passed on purpose (the control), and the child's variable
/// names are all in the allow-list.
#[test]
fn m1_child_environment_is_allow_listed() {
    let scope = scope();
    let data = tempfile::tempdir().unwrap();
    let question = script("question.json");
    let args = [
        "--script",
        question.to_str().unwrap(),
        "--data-dir",
        data.path().to_str().unwrap(),
        "--scope",
        scope.path().to_str().unwrap(),
    ];
    let leaky = testloop(&args, &[("MIMLYS_SECRET_PROBE", "s3cr3t")]);
    assert!(leaky.status.success(), "{}", leaky.stderr);
    let names: Vec<String> = leaky.report.unwrap()["env_names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert!(
        names.contains(&"MIMLYS_SECRET_PROBE".to_owned()),
        "a variable passed on purpose is visible"
    );
    let data = tempfile::tempdir().unwrap();
    let args = [
        "--script",
        question.to_str().unwrap(),
        "--data-dir",
        data.path().to_str().unwrap(),
        "--scope",
        scope.path().to_str().unwrap(),
    ];
    let clean = testloop(&args, &[]);
    assert!(clean.status.success(), "{}", clean.stderr);
    let names: Vec<String> = clean.report.unwrap()["env_names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert!(
        !names.contains(&"MIMLYS_SECRET_PROBE".to_owned()),
        "{names:?}"
    );
    assert!(
        names.iter().all(|n| [
            "PATH",
            "SYSTEMROOT",
            "TEMP",
            "TMP",
            "HOME",
            "USERPROFILE",
            // The run's own registry (a path, the harness's seam), set by `testloop`.
            "MIMLYS_RUN_DIR"
        ]
        .contains(&n.as_str())
            // On macOS, CoreFoundation sets this at load, from the process's user id, not from
            // the parent's environment (as `mimlys-exec`'s `own_clauses` says of the worker). The
            // program links CoreFoundation since reqwest 0.13 (handoff 020a-2: its platform
            // verifier, which is compiled and never constructed), so `mimlys-testloop` has it.
            || (cfg!(target_os = "macos") && n == "__CF_USER_TEXT_ENCODING")),
        "{names:?}"
    );
}

/// REQ-TEST-007 / external design §23: the process is killed at every
/// persistence point, before and after the commit, and the task resumes to
/// completion; no action runs more than LIM-T3 times and the final tree is right.
#[cfg(feature = "crash-injection")]
#[test]
fn m1_crash_injection_resumes() {
    for point in mimlys_persist::crash::POINTS {
        for phase in ["before", "after"] {
            let target = format!("{point}.{phase}");
            let scope = scope();
            let data = tempfile::tempdir().unwrap();
            // The two runs are one user's, one after the other: one registry.
            let registry = common::Registry::new();
            let first = testloop_in(
                &demo_args(
                    data.path().to_str().unwrap(),
                    scope.path().to_str().unwrap(),
                    &[],
                ),
                &[("MIMLYS_CRASH_AT", &target)],
                &registry,
            );
            if [
                "blob",
                "promotion",
                "delete",
                "question",
                "question_update",
                "work_ended",
                "step_model",
            ]
            .contains(&point)
            {
                assert!(
                    first.status.success(),
                    "the demonstration writes no blob, asks no question, promotes and deletes nothing, no person's verb ends pending work, and its model never changes; {target}: {}",
                    first.stderr
                );
                continue;
            }
            assert!(!first.status.success(), "{target} must abort the process");
            let second = testloop_in(
                &demo_args(
                    data.path().to_str().unwrap(),
                    scope.path().to_str().unwrap(),
                    &["--resume", "latest"],
                ),
                &[],
                &registry,
            );
            assert!(second.status.success(), "{target}: {}", second.stderr);
            let report = second.report.unwrap();
            assert_eq!(
                report["state"]["state"], "completed",
                "{target}: {}",
                report["state"]
            );
            for a in report["actions"].as_array().unwrap() {
                assert!(a["executions"].as_u64().unwrap() <= 2, "{target}: {a}");
            }
            let task_id = report["task_id"].as_str().unwrap();
            let tree = data
                .path()
                .join("workspaces")
                .join(task_id)
                .join("tree/src/lib.rs");
            assert_eq!(
                std::fs::read_to_string(tree).unwrap(),
                "fn a() -> i32 { 1 }\n",
                "{target}"
            );
            let n = names(&report);
            let recovered = report["recovered"].as_array().unwrap();
            if !recovered.is_empty() {
                assert!(n.contains(&"task.recovered".to_owned()), "{target}: {n:?}");
            }
        }
    }
}
