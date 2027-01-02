//! What the requirements say CI runs, read from the workflow (handoff 021f, item 10).
//!
//! REQ-SEC-012 (a dependency vulnerability audit and a license check on every change) and REQ-SEC-013
//! (the hostile corpus runs in CI on every change) are held by a job of `.github/workflows/ci.yml`,
//! and no test read it: a line taken out of the workflow would have failed nothing. The job is the
//! check; these tests hold that the job is there, that it runs on every change, and that no `if:` or
//! `paths:` narrows it.

mod common;

use std::path::PathBuf;

fn workflow() -> Option<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(".github/workflows/ci.yml")).ok()
}

/// The text of one job: from its header line to the next job's (a line of two spaces and a name).
fn job(ci: &str, name: &str) -> String {
    let header = format!("  {name}:");
    let mut lines = ci.lines().skip_while(|l| *l != header);
    assert!(lines.next().is_some(), "the workflow has no job {name}");
    let is_header = |l: &&str| {
        l.starts_with("  ")
            && !l.starts_with("   ")
            && !l.trim_start().starts_with('#')
            && l.trim_end().ends_with(':')
    };
    lines
        .take_while(|l| !is_header(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The job runs on every change: the workflow starts on a push to `main` and on a pull request, with
/// no path filter, and the job has no condition of its own.
fn runs_on_every_change(ci: &str, name: &str) {
    let on = &ci[ci.find("\non:\n").expect("the workflow has an `on:`")..];
    let on = &on[..on
        .find("\npermissions:")
        .expect("`on:` ends at `permissions:`")];
    assert!(
        on.contains("push:") && on.contains("branches: [main]"),
        "{on}"
    );
    assert!(on.contains("pull_request:"), "{on}");
    assert!(
        !on.contains("paths"),
        "a path filter narrows the workflow: {on}"
    );
    let body = job(ci, name);
    let top_level_if = body.lines().any(|l| l.starts_with("    if:"));
    assert!(!top_level_if, "the job {name} has a condition of its own");
}

/// REQ-SEC-012: the `deny` job audits the dependencies' advisories and checks their licenses, on
/// every change.
#[test]
fn req_sec_012_the_audit_and_the_license_check_run_on_every_change() {
    let Some(ci) = workflow() else {
        common::skip(
            "req_sec_012_the_audit_and_the_license_check_run_on_every_change",
            "the workflow is not in this source tree",
        );
        return;
    };
    runs_on_every_change(&ci, "deny");
    let body = job(&ci, "deny");
    let command = body
        .lines()
        .find(|l| l.contains("cargo deny"))
        .filter(|l| l.contains("check"))
        .unwrap_or_else(|| panic!("the job runs no `cargo deny … check`:\n{body}"));
    for part in ["advisories", "licenses"] {
        assert!(command.contains(part), "`{command}` does not check {part}");
    }
    assert!(!command.contains("continue-on-error"), "{command}");
    assert!(
        !body.contains("continue-on-error"),
        "a failure of the audit must fail the job"
    );
}

/// REQ-SEC-013: the hostile corpus is a test of the crate, and the `check` job runs every test of
/// the workspace on every change, skipping the two tests named for the book and the model, not the corpus.
#[test]
fn req_sec_013_the_hostile_corpus_runs_in_the_check_job_on_every_change() {
    let Some(ci) = workflow() else {
        common::skip(
            "req_sec_013_the_hostile_corpus_runs_in_the_check_job_on_every_change",
            "the workflow is not in this source tree",
        );
        return;
    };
    runs_on_every_change(&ci, "check");
    let body = job(&ci, "check");
    let line = body
        .lines()
        .find(|l| l.contains("cargo test --workspace --all-features --no-fail-fast"))
        .unwrap_or_else(|| panic!("the check job runs no `cargo test --workspace`:\n{body}"));
    assert!(
        !line.contains("hostile") && !line.contains("--test ") && !line.contains("--exact"),
        "the line narrows the tests: {line}"
    );
    assert!(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/hostile_corpus.rs")
            .is_file(),
        "the corpus harness is a test file of the crate"
    );
    assert!(
        !std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/hostile_corpus.rs")
        )
        .unwrap()
        .contains("#![cfg(feature"),
        "a feature gate would keep the corpus out of a run"
    );
}
