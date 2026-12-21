//! The list of the error kinds (handoff 019b, item 2; REQ-CLI-010, REQ-CLI-005; external design
//! §18): one list, pinned whole, so that a kind is never added or taken away without this test
//! and the specification saying so.

use super::*;

/// REQ-CLI-010 (external design §18): the kinds are these eight, in this order. `interrupted` is
/// the command line's own (from 0.16): no error of the runtime has it.
#[test]
fn req_cli_010_the_error_kinds_are_the_eight_of_external_design_18() {
    assert_eq!(
        ERROR_KINDS,
        [
            "invalid_request",
            "not_found",
            "state",
            "denied",
            "conflict",
            "unavailable",
            "interrupted",
            "internal",
        ]
    );
    assert!(ERROR_KINDS.contains(&KIND_INTERRUPTED));
    assert_eq!(known_error_kind("interrupted"), Some("interrupted"));
    assert_eq!(
        known_error_kind("cancelled"),
        None,
        "a word this release does not know"
    );
}

/// REQ-CLI-005 (external design §18): the runtime never makes `interrupted`, and no error of it
/// answers to the word: the kind is the command's alone.
#[test]
fn req_cli_005_no_error_of_the_runtime_is_interrupted() {
    let errors = [
        RuntimeError::InvalidRequest { detail: "d".into() },
        RuntimeError::NotFound {
            what: "task".into(),
        },
        RuntimeError::Denied { detail: "d".into() },
        RuntimeError::Conflict {
            detail: "d".into(),
            with: None,
        },
        RuntimeError::Unavailable {
            component: "model_backend".into(),
        },
    ];
    for error in errors {
        assert_ne!(error.kind(), KIND_INTERRUPTED, "{error}");
        assert!(ERROR_KINDS.contains(&error.kind()), "{error}");
    }
}
