//! The sign-off check of a pull request (handoff 018e): CI's `dco` job runs
//! `scripts/check-dco.sh` over the pull request's commits. This runs the check's own
//! test, `scripts/test-check-dco.sh`, which makes a repository in a temporary
//! directory and judges the script on it, so that the requirement is named by a test
//! of the suite (`scripts/check-req-tests.sh` reads the crates' tests).
//! Unix only: the scripts are `bash`, and only a Linux job runs the check.

#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::process::Command;

fn test_script() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/test-check-dco.sh");
    path.is_file().then_some(path)
}

/// REQ-ENG-010: every commit of a pull request is signed off by its own author.
/// The check accepts a signed-off commit and refuses, each with its own reason, a
/// commit with no trailer, one whose trailer names another person, and a merge
/// commit; it refuses what it cannot read rather than pass it. The requirement's
/// other clauses (the license, the private reporting, no personal address) are
/// not tested here.
#[test]
fn req_eng_010_every_commit_is_signed_off_by_its_author() {
    let Some(script) = test_script() else {
        common::skip(
            "req_eng_010_every_commit_is_signed_off_by_its_author",
            "scripts/ is not in this source tree",
        );
        return;
    };
    let out = Command::new("bash").arg(&script).output().unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
