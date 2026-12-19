//! A decision names what it answers (REQ-APR-007; RFC 019 Amendment 1; external design §10.4): an
//! approve or a reject that names an approval request or a plan version that is no longer the one
//! pending is refused as `state`, decides nothing and writes nothing; a name that does not fit what
//! the task waits for is `invalid_request`; and a decision that names nothing is what it always was.

use super::*;
use crate::ids::ApprovalId;
use crate::task::PendingItem;

/// A task that waits for the approval of a `write_file`.
fn waiting() -> (Harness, TaskId) {
    let h = Harness::with_policy(vec![act("write_file", "src/lib.rs")], approval_policy());
    let id = h.create();
    assert_eq!(h.step(id).outcome, StepOutcome::Waited);
    (h, id)
}

/// The id of the approval request that is pending.
fn pending_id(h: &Harness, id: TaskId) -> ApprovalId {
    h.persistence
        .load_pending_approval(id)
        .unwrap()
        .expect("an approval is pending")
        .approval_id
}

/// A grant from another place: the grant set changes, so the request is withdrawn and asked again
/// under a new `approval_id` (external design §16.2). Returns the id of the new request.
fn asked_again(h: &Harness, id: TaskId) -> ApprovalId {
    let before = pending_id(h, id);
    h.runtime
        .grant_capability(
            &h.session,
            id,
            GrantKind::Tool {
                name: "read_file".into(),
            },
        )
        .unwrap();
    let after = pending_id(h, id);
    assert_ne!(before, after, "the grant asked the request again");
    after
}

/// What the store holds that a decision would change: the writes made, the events, the pending
/// request and the task's state.
fn marks(h: &Harness, id: TaskId) -> (usize, usize, Option<ApprovalId>, TaskState) {
    (
        h.persistence.writes().len(),
        h.event_names(id).len(),
        h.persistence
            .load_pending_approval(id)
            .unwrap()
            .map(|a| a.approval_id),
        h.state(id),
    )
}

fn waiting_approval() -> TaskState {
    TaskState::WaitingUser {
        wait_kind: WaitKind::Approval,
    }
}

/// REQ-APR-007: an approve that names the request that was asked again is refused as `state`; it
/// writes no event and no record, the new request is still pending, and the error's detail names
/// the task's state and the request that waits now. A reject that names it is refused the same.
///
/// Mutation: the comparison removed from `pending_approval_of`, so that the decision answers
/// whatever is pending.
#[test]
fn req_apr_007_a_stale_approval_id_is_refused_and_decides_nothing() {
    for rejecting in [false, true] {
        let (h, id) = waiting();
        let old = pending_id(&h, id);
        let new = asked_again(&h, id);
        let before = marks(&h, id);
        let named = Answering::approval(old);
        let refused = if rejecting {
            h.runtime
                .reject_action(&h.session, id, None, Some(false), named)
        } else {
            h.runtime.approve_action(&h.session, id, None, named)
        }
        .unwrap_err();
        assert_eq!(refused.kind(), "state", "{refused}");
        assert!(
            matches!(refused, RuntimeError::NotPending { .. }),
            "{refused:?}"
        );
        let detail = refused.detail().expect("the refusal has a detail");
        assert_eq!(detail["state"], "waiting_user", "{detail}");
        assert_eq!(detail["pending"]["pending"], "approval", "{detail}");
        assert_eq!(detail["approval_id"], new.to_string(), "{detail}");
        assert!(detail.get("plan_version").is_none(), "{detail}");
        assert!(refused.to_string().contains(&old.to_string()), "{refused}");
        // Nothing was decided and nothing written: no write, no event, the request that waits now
        // is pending, and the task waits as it did.
        assert_eq!(marks(&h, id), before, "rejecting: {rejecting}");
        assert_eq!(h.state(id), waiting_approval());
    }
}

/// REQ-APR-007: an approve that names the request that is pending decides it, as it always did,
/// and so does a reject; a request asked again is decided by its new id.
///
/// Mutation: the comparison made against the wrong request (the first approval the task had).
#[test]
fn req_apr_007_the_current_approval_id_decides_as_before() {
    let (h, id) = waiting();
    let new = {
        asked_again(&h, id);
        pending_id(&h, id)
    };
    let task = h
        .runtime
        .approve_action(&h.session, id, None, Answering::approval(new))
        .unwrap();
    assert_eq!(task.state, TaskState::Running);
    assert_eq!(
        h.persistence
            .load_approvals(id)
            .unwrap()
            .iter()
            .find(|a| a.approval_id == new)
            .map(|a| a.status),
        Some(ApprovalStatus::Approved)
    );

    let (h, id) = waiting();
    let current = pending_id(&h, id);
    let task = h
        .runtime
        .reject_action(
            &h.session,
            id,
            None,
            Some(false),
            Answering::approval(current),
        )
        .unwrap();
    assert_eq!(task.state, TaskState::Running);
    assert_eq!(
        h.persistence.load_approvals(id).unwrap()[0].status,
        ApprovalStatus::Rejected
    );
}

/// REQ-APR-007: neither field given is what a decision was before: whatever is pending, also a
/// request that was asked again.
///
/// Mutation: a decision that names nothing is refused.
#[test]
fn req_apr_007_a_decision_that_names_nothing_answers_what_is_pending() {
    let (h, id) = waiting();
    asked_again(&h, id);
    let task = h
        .runtime
        .approve_action(&h.session, id, None, Answering::default())
        .unwrap();
    assert_eq!(task.state, TaskState::Running);
}

/// REQ-APR-007: a decision that names a request that was decided elsewhere (the task runs on, or
/// waits for something else) is refused as `state` and says the task's state; no request waits, so
/// the detail has no `approval_id`.
///
/// Mutation: the shape check (`answering_fits`) removed, so that a decision with a name is judged
/// as one without.
#[test]
fn req_apr_007_a_request_decided_elsewhere_is_refused_as_state() {
    let (h, id) = waiting();
    let old = pending_id(&h, id);
    h.runtime
        .approve_action(&h.session, id, None, Answering::approval(old))
        .unwrap();
    let before = marks(&h, id);
    let refused = h
        .runtime
        .approve_action(&h.session, id, None, Answering::approval(old))
        .unwrap_err();
    assert_eq!(refused.kind(), "state", "{refused}");
    let detail = refused.detail().unwrap();
    assert_eq!(detail["state"], "running", "{detail}");
    assert!(detail.get("approval_id").is_none(), "{detail}");
    assert!(detail.get("pending").is_none(), "{detail}");
    assert_eq!(marks(&h, id), before);
    // Without a name the same request is the refusal it always was.
    let plain = h
        .runtime
        .approve_action(&h.session, id, None, Answering::default())
        .unwrap_err();
    assert!(matches!(plain, RuntimeError::State(_)), "{plain:?}");
}

/// REQ-APR-007: both fields at once are `invalid_request`, and the message names them; nothing is
/// decided. Only that: a name of a kind the task does not wait for is `state` (the next test).
///
/// Mutation: the check of both fields removed.
#[test]
fn req_apr_007_both_names_at_once_are_invalid_request() {
    let (h, id) = waiting();
    let pending = pending_id(&h, id);
    let before = marks(&h, id);
    let both = Answering {
        approval_id: Some(pending),
        plan_version: Some(1),
    };
    for rejecting in [false, true] {
        let refused = if rejecting {
            h.runtime.reject_action(&h.session, id, None, None, both)
        } else {
            h.runtime.approve_action(&h.session, id, None, both)
        }
        .unwrap_err();
        assert_eq!(refused.kind(), "invalid_request", "{refused}");
        assert!(
            refused
                .to_string()
                .contains("`approval_id` and `plan_version`"),
            "{refused}"
        );
    }
    assert_eq!(marks(&h, id), before);
}

/// REQ-APR-007 (019h-2, item 1): a name of the kind the task does not wait for now is `state`, not
/// `invalid_request`, and decides nothing; its detail says what waits now. The case: a plan card is
/// read, another place approves the plan, the task runs and an action waits for approval: the key
/// sends `plan_version` 1 to a task that waits for an approval. And the other way: an `approval_id`
/// for a task that waits for a plan.
///
/// Mutation: the cross-kind arm kept as `invalid_request` (the arm of 019h).
#[test]
fn req_apr_007_a_name_of_the_other_kind_is_state_and_says_what_waits_now() {
    let h = Harness::with_policy(
        vec![
            json!({"decision": "plan", "steps": ["write the file"]}),
            act("write_file", "src/lib.rs"),
        ],
        approval_policy(),
    );
    let id = h.create_with(|r| r.plan_first = true);
    h.step(id);
    // Another place approves the plan; the task runs, and an action waits for approval.
    h.runtime
        .approve_action(&h.session, id, None, Answering::plan(1))
        .unwrap();
    assert_eq!(h.step(id).outcome, StepOutcome::Waited);
    let waiting_now = pending_id(&h, id);
    let before = marks(&h, id);
    for rejecting in [false, true] {
        let named = Answering::plan(1);
        let refused = if rejecting {
            h.runtime
                .reject_action(&h.session, id, None, Some(false), named)
        } else {
            h.runtime.approve_action(&h.session, id, None, named)
        }
        .unwrap_err();
        assert_eq!(refused.kind(), "state", "{refused}");
        let detail = refused.detail().unwrap();
        assert_eq!(detail["state"], "waiting_user", "{detail}");
        assert_eq!(detail["pending"]["pending"], "approval", "{detail}");
        assert_eq!(detail["approval_id"], waiting_now.to_string(), "{detail}");
        assert!(detail.get("plan_version").is_none(), "{detail}");
        assert!(refused.to_string().contains("plan version 1"), "{refused}");
        assert_eq!(marks(&h, id), before, "rejecting: {rejecting}");
    }

    // An `approval_id` for a plan the task waits for.
    let (h, id) = gated_plan_waiting();
    let before = marks(&h, id);
    let refused = h
        .runtime
        .approve_action(
            &h.session,
            id,
            None,
            Answering::approval(ApprovalId::new(&crate::ids::SystemIds)),
        )
        .unwrap_err();
    assert_eq!(refused.kind(), "state", "{refused}");
    let detail = refused.detail().unwrap();
    assert_eq!(detail["pending"]["pending"], "plan", "{detail}");
    assert_eq!(detail["plan_version"], 1, "{detail}");
    assert!(detail.get("approval_id").is_none(), "{detail}");
    assert_eq!(marks(&h, id), before);
}

/// A plan-first task that waits for its first plan.
fn gated_plan_waiting() -> (Harness, TaskId) {
    let h = Harness::new(vec![
        json!({"decision": "plan", "steps": ["read a"]}),
        act("read_file", "a"),
        json!({"decision": "plan", "steps": ["read a, then b"]}),
    ]);
    h.tools
        .script("read_file", ExecutionOutcome::succeeded(json!({}), 1));
    let id = h.create_with(|r| {
        r.plan_first = true;
        r.profile = Some("read_only".into());
    });
    h.step(id);
    (h, id)
}

/// REQ-APR-007: a plan rejected elsewhere and then replaced by the model's next version: a
/// decision that names the first version is refused as `state`, its detail names version 2, and
/// nothing is written; a decision that names version 2 decides it.
///
/// Mutation: the comparison removed from `decide_plan`.
#[test]
fn req_apr_007_a_stale_plan_version_is_refused_and_decides_nothing() {
    for rejecting in [false, true] {
        let (h, id) = gated_plan_waiting();
        // Another place rejects version 1; the model plans again (version 2) and the task waits.
        h.runtime
            .reject_action(&h.session, id, None, Some(false), Answering::plan(1))
            .unwrap();
        assert_eq!(h.step(id).outcome, StepOutcome::Rejected, "still gated");
        h.step(id);
        assert_eq!(
            h.runtime.get_task(id).unwrap().task.pending,
            Some(PendingItem::Plan { version: 2 })
        );
        let before = marks(&h, id);
        let named = Answering::plan(1);
        let refused = if rejecting {
            h.runtime
                .reject_action(&h.session, id, None, Some(false), named)
        } else {
            h.runtime.approve_action(&h.session, id, None, named)
        }
        .unwrap_err();
        assert_eq!(refused.kind(), "state", "{refused}");
        let detail = refused.detail().unwrap();
        assert_eq!(detail["state"], "waiting_user", "{detail}");
        assert_eq!(detail["pending"]["pending"], "plan", "{detail}");
        assert_eq!(detail["plan_version"], 2, "{detail}");
        assert!(detail.get("approval_id").is_none(), "{detail}");
        assert!(refused.to_string().contains("plan version 1"), "{refused}");
        assert_eq!(marks(&h, id), before, "rejecting: {rejecting}");
        assert_eq!(
            h.runtime.get_task(id).unwrap().task.pending,
            Some(PendingItem::Plan { version: 2 })
        );
        // The version that waits is decided by its own number.
        let task = h
            .runtime
            .approve_action(&h.session, id, None, Answering::plan(2))
            .unwrap();
        assert_eq!(task.plan_approved, Some(2));
    }
}
