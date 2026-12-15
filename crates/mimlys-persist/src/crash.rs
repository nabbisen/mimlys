//! Crash injection for recovery tests (REQ-TEST-007). With the feature
//! `crash-injection`, the environment variable `MIMLYS_CRASH_AT` names a
//! point (`<line>.before` or `<line>.after` a commit) at which the process
//! aborts. Without the feature every call is a no-op.

/// The persistence points at which a crash can be injected, in the order
/// of external design §16.2 (plus task creation, the questions, a person's verb that ends pending work and blobs).
/// Each is one transaction: `<point>.before` aborts with its writes made and not committed,
/// `<point>.after` with them committed (REQ-PERS-003: either every record and event of the
/// transition is there, or none).
pub const POINTS: [&str; 20] = [
    "create_task",
    "step_started",
    "step_model",
    "proposed",
    "validation",
    "approval_request",
    "approval_decision",
    "authorized",
    "running",
    "execution",
    "action_terminal",
    "step_outcome",
    "work_ended",
    "task_transition",
    "question",
    "question_update",
    "blob",
    "snapshot",
    "promotion",
    "delete",
];

/// The point after a snapshot's files are durable and its journal is open, before any row
/// names it (REQ-PERS-009; RFC 019 decision 2): `snapshot_files.after`. A creation killed here
/// leaves what a refused creation leaves, which the next start undoes (external design §16.3). It
/// is not one of [`POINTS`], which are the commits.
pub const SNAPSHOT_FILES_POINT: &str = "snapshot_files";

/// Aborts the process when `MIMLYS_CRASH_AT` equals `"{point}.{phase}"`.
#[cfg(feature = "crash-injection")]
pub fn maybe(point: &str, phase: &str) {
    use std::sync::OnceLock;
    static TARGET: OnceLock<Option<String>> = OnceLock::new();
    let target = TARGET.get_or_init(|| std::env::var("MIMLYS_CRASH_AT").ok());
    if let Some(t) = target
        && t == &format!("{point}.{phase}")
    {
        std::process::abort();
    }
}

/// No-op without the feature.
#[cfg(not(feature = "crash-injection"))]
pub fn maybe(_point: &str, _phase: &str) {}
