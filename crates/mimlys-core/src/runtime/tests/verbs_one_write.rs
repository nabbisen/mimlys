//! A person's verb that ends pending work is one write (REQ-PERS-003; external design §16.2;
//! handoff 019a-2): `reject`, a revoke that withdraws an approval in use, and `task cancel` with no
//! step in flight commit the approval they decide or invalidate, the actions and steps they end,
//! the task's new state and every event of these together, in the order the events always had. A
//! write that fails leaves the task as it was, with its approval pending.

use super::*;
use crate::action::ActionInput;

/// A task that waits for the approval of a `write_file`.
fn waiting() -> (Harness, TaskId) {
    let h = Harness::with_policy(vec![act("write_file", "src/lib.rs")], approval_policy());
    let id = h.create();
    let wait = h.step(id);
    assert_eq!(wait.outcome, StepOutcome::Waited);
    (h, id)
}

/// The writes made after `from`, and the names of the events they wrote.
fn since(
    h: &Harness,
    id: TaskId,
    writes: usize,
    events: usize,
) -> (Vec<&'static str>, Vec<String>) {
    (
        h.persistence.writes()[writes..].to_vec(),
        h.event_names(id)[events..].to_vec(),
    )
}

fn marks(h: &Harness, id: TaskId) -> (usize, usize) {
    (h.persistence.writes().len(), h.event_names(id).len())
}

/// What a half-done verb would leave: the approval decided, and nothing pending.
fn still_pending(h: &Harness, id: TaskId) {
    let approval = h.persistence.load_pending_approval(id).unwrap();
    assert_eq!(approval.map(|a| a.status), Some(ApprovalStatus::Pending));
    let actions = h.persistence.load_actions(id).unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].status.name(), "waiting_approval");
    assert!(h.persistence.load_steps(id).unwrap()[0].outcome.is_none());
    assert_eq!(
        h.state(id),
        TaskState::WaitingUser {
            wait_kind: WaitKind::Approval
        }
    );
}

/// REQ-PERS-003: `reject` writes the decision, the action's end, the step's outcome and the task's
/// state in one write, with `approval.decided`, `action.finished`, `step.finished` and
/// `task.state_changed`, in that order.
#[test]
fn req_pers_003_reject_is_one_write() {
    let (h, id) = waiting();
    let (w, e) = marks(&h, id);
    let task = h
        .runtime
        .reject_action(&h.session, id, None, Some(false))
        .unwrap();
    assert_eq!(task.state, TaskState::Running);
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["work_ended"]);
    assert_eq!(
        events,
        [
            "approval.decided",
            "action.finished",
            "step.finished",
            "task.state_changed"
        ]
    );
    assert!(h.persistence.load_pending_approval(id).unwrap().is_none());
    assert_eq!(
        h.persistence.load_approvals(id).unwrap()[0].status,
        ApprovalStatus::Rejected
    );
    let step = &h.persistence.load_steps(id).unwrap()[0];
    assert_eq!(step.outcome, Some(StepOutcome::Rejected));
    assert_eq!(h.state(id), TaskState::Running);
}

/// REQ-PERS-003: a rejection that halts is the same one write, and the task is halted.
#[test]
fn req_pers_003_reject_that_halts_is_one_write() {
    let (h, id) = waiting();
    let (w, e) = marks(&h, id);
    let task = h
        .runtime
        .reject_action(&h.session, id, None, Some(true))
        .unwrap();
    assert!(matches!(task.state, TaskState::Halted { .. }), "{task:?}");
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["work_ended"]);
    assert_eq!(
        events.last().map(String::as_str),
        Some("task.state_changed")
    );
    assert_eq!(events.len(), 4);
}

/// REQ-PERS-003: a `reject` whose write fails leaves the task as it was, with its approval
/// pending, so that the person can reject it again.
#[test]
fn req_pers_003_a_failed_reject_leaves_the_approval_pending() {
    let (h, id) = waiting();
    let (w, e) = marks(&h, id);
    h.persistence.fail_write("work_ended");
    assert!(
        h.runtime
            .reject_action(&h.session, id, None, Some(false))
            .is_err()
    );
    still_pending(&h, id);
    assert_eq!(since(&h, id, w, e), (vec![], vec![]));
}

/// REQ-PERS-003: a revoke of a grant the pending approval used writes the grant's revocation, then
/// the invalidation, the action's rejection, the step's outcome and the task's state in one write,
/// with `approval.invalidated` in place of `approval.decided`.
#[test]
fn req_pers_003_a_revoke_that_withdraws_an_approval_in_use_is_one_write() {
    let (h, id) = waiting();
    let grant = h
        .persistence
        .load_grants(id)
        .unwrap()
        .into_iter()
        .find(|g| matches!(g.kind(), GrantKind::Tool { name } if name == "write_file"))
        .expect("the profile grants write_file");
    let (w, e) = marks(&h, id);
    h.runtime
        .revoke_capability(&h.session, id, grant.grant_id)
        .unwrap();
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["grant_status", "work_ended"]);
    assert_eq!(
        events,
        [
            "grant.revoked",
            "approval.invalidated",
            "action.finished",
            "step.finished",
            "task.state_changed"
        ]
    );
    assert!(h.persistence.load_pending_approval(id).unwrap().is_none());
    assert_eq!(
        h.persistence.load_approvals(id).unwrap()[0].status,
        ApprovalStatus::Invalidated
    );
    assert_eq!(h.state(id), TaskState::Running);
}

/// REQ-PERS-003: a revoke whose second write fails leaves the approval pending (the grant's own
/// revocation is its own write, as it always was).
#[test]
fn req_pers_003_a_failed_revoke_leaves_the_approval_pending() {
    let (h, id) = waiting();
    let grant = h
        .persistence
        .load_grants(id)
        .unwrap()
        .into_iter()
        .find(|g| matches!(g.kind(), GrantKind::Tool { name } if name == "write_file"))
        .unwrap();
    h.persistence.fail_write("work_ended");
    assert!(
        h.runtime
            .revoke_capability(&h.session, id, grant.grant_id)
            .is_err()
    );
    still_pending(&h, id);
}

/// REQ-PERS-003: `task cancel` of a task that waits for an approval invalidates it, ends the action
/// and its step, and cancels the task, in one write.
#[test]
fn req_pers_003_cancel_with_an_approval_pending_is_one_write() {
    let (h, id) = waiting();
    let ids = |h: &Harness| {
        h.persistence
            .events()
            .into_iter()
            .map(|e| e.event_id)
            .collect::<Vec<_>>()
    };
    let _ = ids(&h);
    let (w, e) = marks(&h, id);
    let task = h.runtime.cancel_task(&h.session, id).unwrap();
    assert_eq!(task.state, TaskState::Cancelled);
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["work_ended"]);
    assert_eq!(
        events,
        [
            "approval.invalidated",
            "action.finished",
            "step.finished",
            "task.state_changed"
        ]
    );
    assert_eq!(
        h.persistence.load_approvals(id).unwrap()[0].status,
        ApprovalStatus::Invalidated
    );
    assert_eq!(
        h.persistence.load_actions(id).unwrap()[0].status.name(),
        "cancelled"
    );
    assert_eq!(
        h.persistence.load_steps(id).unwrap()[0].outcome,
        Some(StepOutcome::Cancelled)
    );
    assert_eq!(h.state(id), TaskState::Cancelled);
    let all = ids(&h);
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len(), "every event has an id of its own");
}

/// REQ-PERS-003: a cancel whose write fails leaves the task waiting, its approval pending, and a
/// second cancel does it whole.
#[test]
fn req_pers_003_a_failed_cancel_leaves_the_approval_pending() {
    let (h, id) = waiting();
    h.persistence.fail_write("work_ended");
    assert!(h.runtime.cancel_task(&h.session, id).is_err());
    still_pending(&h, id);
}

/// REQ-PERS-003: a cancel of a task whose action is recorded `running` and whose step is open (the
/// process that ran it is gone) ends the action, its step and the task in one write.
#[test]
fn req_pers_003_cancel_with_an_action_running_is_one_write() {
    let (h, id) = waiting();
    h.runtime.approve_action(&h.session, id, None).unwrap();
    // The step began, and the process went away after recording the action `running`.
    let mut approval = h.persistence.load_approvals(id).unwrap().remove(0);
    let action = h.persistence.load_actions(id).unwrap().remove(0);
    approval
        .consume(
            action.content().action_hash(),
            &approval.grant_set_hash.clone(),
        )
        .unwrap();
    let authorized = action
        .transition(ActionInput::Authorize, h.runtime.now())
        .unwrap();
    let event = |e| {
        h.runtime
            .event(crate::event::Actor::Runtime, Some(id), None, None, e)
    };
    h.persistence
        .record_authorized(
            &authorized,
            Some(&approval),
            &event(crate::event::Event::ActionAuthorized),
        )
        .unwrap();
    let running = authorized
        .transition(ActionInput::Start, h.runtime.now())
        .unwrap();
    h.persistence
        .record_running(&running, &event(crate::event::Event::ActionStarted))
        .unwrap();
    let (w, e) = marks(&h, id);
    let task = h.runtime.cancel_task(&h.session, id).unwrap();
    assert_eq!(task.state, TaskState::Cancelled);
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["work_ended"]);
    assert_eq!(
        events,
        ["action.finished", "step.finished", "task.state_changed"]
    );
    assert!(
        h.persistence.load_actions(id).unwrap()[0]
            .status
            .is_terminal()
    );
    assert_eq!(
        h.persistence.load_steps(id).unwrap()[0].outcome,
        Some(StepOutcome::Cancelled)
    );
}

/// REQ-PERS-003: a cancel that has nothing pending (a task held) is the task's transition alone,
/// in one write, as it was.
#[test]
fn req_pers_003_cancel_with_nothing_pending_is_one_write() {
    let h = Harness::new(vec![]);
    let id = h.create_with(|r| r.hold = true);
    let (w, e) = marks(&h, id);
    h.runtime.cancel_task(&h.session, id).unwrap();
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["task_transition"]);
    assert_eq!(events, ["task.state_changed"]);
}
