//! The workspace's limits at the step's boundary (RFC 022 decision 7; REQ-WS-008): a tree past
//! LIM-W1 (bytes), LIM-W2 (files) or LIM-W3 (the size of a file) halts the task `workspace_quota`,
//! the one halt, which carries no detail.

use super::*;
use crate::spi::QuotaLimit;

/// REQ-WS-008: each limit halts the task at the boundary of the step that passed it, with the
/// reason `workspace_quota`, and a tree within them halts nothing.
#[test]
fn req_ws_008_each_limit_halts_the_task_at_the_boundary_with_the_one_reason() {
    for limit in [QuotaLimit::Bytes, QuotaLimit::Files, QuotaLimit::FileSize] {
        let h = Harness::new(vec![act("read_file", "a"), act("read_file", "b")]);
        h.tools.script(
            "read_file",
            ExecutionOutcome::succeeded(json!({"content": "x"}), 1),
        );
        h.tools.script(
            "read_file",
            ExecutionOutcome::succeeded(json!({"content": "x"}), 1),
        );
        let id = h.create();
        let within = h.step(id);
        assert_eq!(
            within.state,
            TaskState::Running,
            "{limit:?}: within the limits"
        );
        h.workspaces.set_breach(Some(limit));
        let result = h.step(id);
        assert_eq!(result.outcome, StepOutcome::Halted, "{limit:?}");
        assert_eq!(
            h.state(id),
            TaskState::Halted {
                halt_reason: HaltReason::WorkspaceQuota,
                halt_detail: None,
            },
            "{limit:?}"
        );
    }
}
