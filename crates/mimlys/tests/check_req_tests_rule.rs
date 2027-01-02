//! The test of `scripts/check-req-tests.sh` (handoff 021f, item 5): the script that lists the
//! requirements and invariants no test names reads the test modules written inline at the end of
//! a source file, and only them. Its own test, `scripts/test-check-req-tests.sh`, makes a root in
//! a temporary directory and judges the script on it. Unix only: the scripts are `bash`.

#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::process::Command;

/// REQ-ENG-003: tests live beside their module (`tests.rs`), in a crate's `tests/`, or inline at
/// the end of a small module, and the check of REQ-TEST-001 reads all three.
#[test]
fn req_eng_003_the_requirements_check_reads_the_inline_test_modules() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/test-check-req-tests.sh");
    if !script.is_file() {
        common::skip(
            "req_eng_003_the_requirements_check_reads_the_inline_test_modules",
            "scripts/ is not in this source tree",
        );
        return;
    }
    let out = Command::new("bash").arg(&script).output().unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
