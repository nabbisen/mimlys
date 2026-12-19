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
        .reject_action(&h.session, id, None, Some(false), Answering::default())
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
        .reject_action(&h.session, id, None, Some(true), Answering::default())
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
            .reject_action(&h.session, id, None, Some(false), Answering::default())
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

/// The step began, and the process went away after recording the action `running`: the approval
/// consumed, the action `running`, its step open, the task `running`.
fn leave_action_running(h: &Harness, id: TaskId) {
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
}

/// REQ-PERS-003: a cancel of a task whose action is recorded `running` and whose step is open (the
/// process that ran it is gone) ends the action, its step and the task in one write.
#[test]
fn req_pers_003_cancel_with_an_action_running_is_one_write() {
    let (h, id) = waiting();
    h.runtime
        .approve_action(&h.session, id, None, Answering::default())
        .unwrap();
    leave_action_running(&h, id);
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

/// The grant `list_dir`, which the pending `write_file` does not use.
fn another_grant() -> GrantKind {
    GrantKind::Tool {
        name: "list_dir".into(),
    }
}

/// Exactly one request of the task is `pending`, and the action is `waiting_approval` (the
/// request asked again leaves the task waiting, and `approve` acts on it).
fn one_request_pending(h: &Harness, id: TaskId) -> crate::approval::ApprovalRequest {
    let approvals = h.persistence.load_approvals(id).unwrap();
    let pending: Vec<_> = approvals
        .iter()
        .filter(|a| a.status == ApprovalStatus::Pending)
        .collect();
    assert_eq!(pending.len(), 1, "{approvals:?}");
    assert_eq!(
        h.persistence.load_actions(id).unwrap()[0].status.name(),
        "waiting_approval"
    );
    assert_eq!(
        h.state(id),
        TaskState::WaitingUser {
            wait_kind: WaitKind::Approval
        }
    );
    pending[0].clone()
}

/// REQ-PERS-003 (handoff 019a-3, item 1): a grant while an approval waits changes the grant set,
/// and the request is asked again: the old request `invalidated` and the new one `pending` are one
/// write, with `approval.invalidated` then `approval.requested`.
#[test]
fn req_pers_003_a_grant_that_asks_the_request_again_is_one_write() {
    let (h, id) = waiting();
    let old = one_request_pending(&h, id);
    let (w, e) = marks(&h, id);
    h.runtime
        .grant_capability(&h.session, id, another_grant())
        .unwrap();
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["grant", "approval_request"]);
    assert_eq!(
        events,
        ["grant.issued", "approval.invalidated", "approval.requested"]
    );
    let new = one_request_pending(&h, id);
    assert_ne!(new.approval_id, old.approval_id);
    let approvals = h.persistence.load_approvals(id).unwrap();
    assert_eq!(approvals.len(), 2);
    let withdrawn = approvals
        .iter()
        .find(|a| a.approval_id == old.approval_id)
        .unwrap();
    assert_eq!(withdrawn.status, ApprovalStatus::Invalidated);
    assert_eq!(
        withdrawn.invalidation,
        Some(crate::approval::InvalidationReason::GrantsChanged)
    );
    // The task waits for the new request, and approving it works.
    let task = h
        .runtime
        .approve_action(&h.session, id, None, Answering::default())
        .unwrap();
    assert_eq!(task.state, TaskState::Running);
}

/// REQ-PERS-003 (handoff 019a-3, item 1): the same for the revoke of a grant the action did not
/// use: one write for the request asked again.
#[test]
fn req_pers_003_a_revoke_that_asks_the_request_again_is_one_write() {
    let (h, id) = waiting();
    let grant = h
        .runtime
        .grant_capability(&h.session, id, another_grant())
        .unwrap();
    let old = one_request_pending(&h, id);
    let (w, e) = marks(&h, id);
    h.runtime
        .revoke_capability(&h.session, id, grant.grant_id)
        .unwrap();
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["grant_status", "approval_request"]);
    assert_eq!(
        events,
        [
            "grant.revoked",
            "approval.invalidated",
            "approval.requested"
        ]
    );
    let new = one_request_pending(&h, id);
    assert_ne!(new.approval_id, old.approval_id);
    let approvals = h.persistence.load_approvals(id).unwrap();
    assert_eq!(
        approvals
            .iter()
            .find(|a| a.approval_id == old.approval_id)
            .unwrap()
            .invalidation,
        Some(crate::approval::InvalidationReason::GrantRevoked)
    );
}

/// REQ-PERS-003 (handoff 019a-3, item 1): a write of the request asked again that fails leaves the
/// old request pending and writes nothing of the new one: the task never waits for neither.
#[test]
fn req_pers_003_a_failed_request_asked_again_leaves_the_old_request_pending() {
    let (h, id) = waiting();
    let old = one_request_pending(&h, id);
    h.persistence.fail_write("approval_request");
    let (w, e) = marks(&h, id);
    assert!(
        h.runtime
            .grant_capability(&h.session, id, another_grant())
            .is_err()
    );
    // The grant's own write stands (it always was its own); nothing of the request's.
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["grant"]);
    assert_eq!(events, ["grant.issued"]);
    assert_eq!(one_request_pending(&h, id).approval_id, old.approval_id);
    assert_eq!(h.persistence.load_approvals(id).unwrap().len(), 1);
}

/// A task that waits for the answer to a question.
fn asking() -> (Harness, TaskId) {
    let h = Harness::new(vec![
        json!({"decision": "ask_user", "question": "which one?"}),
    ]);
    let id = h.create();
    assert_eq!(h.step(id).outcome, StepOutcome::Waited);
    assert_eq!(
        h.state(id),
        TaskState::WaitingUser {
            wait_kind: WaitKind::Question
        }
    );
    (h, id)
}

/// REQ-PERS-003 (handoff 019a-3, item 2): `task cancel` of a task that waits for a question writes
/// the question `withdrawn` and the task `cancelled` in one write, with `question.withdrawn` then
/// `task.state_changed`.
#[test]
fn req_pers_003_cancel_withdraws_its_question_in_one_write() {
    let (h, id) = asking();
    let (w, e) = marks(&h, id);
    let task = h.runtime.cancel_task(&h.session, id).unwrap();
    assert_eq!(task.state, TaskState::Cancelled);
    let (writes, events) = since(&h, id, w, e);
    assert_eq!(writes, ["question_update"]);
    assert_eq!(events, ["question.withdrawn", "task.state_changed"]);
    let questions = h.persistence.load_questions(id).unwrap();
    assert_eq!(questions.len(), 1);
    assert_eq!(
        questions[0].status,
        crate::question::QuestionStatus::Withdrawn
    );
    assert!(h.persistence.load_pending_question(id).unwrap().is_none());
    assert_eq!(h.state(id), TaskState::Cancelled);
}

/// REQ-PERS-003 (handoff 019a-3, item 2): a cancel whose write fails leaves the task waiting and
/// its question pending, and the person can still answer it.
#[test]
fn req_pers_003_a_failed_cancel_leaves_the_question_pending() {
    let (h, id) = asking();
    h.persistence.fail_write("question_update");
    assert!(h.runtime.cancel_task(&h.session, id).is_err());
    assert!(h.persistence.load_pending_question(id).unwrap().is_some());
    assert_eq!(
        h.state(id),
        TaskState::WaitingUser {
            wait_kind: WaitKind::Question
        }
    );
    h.persistence.heal_write("question_update");
    let task = h.runtime.answer_question(&h.session, id, "this").unwrap();
    assert_eq!(task.state, TaskState::Running);
}

/// REQ-PERS-003 (handoff 019a-3, item 3): a cancel that withdraws a pending approval records
/// `task_cancelled`, not `grants_changed`: no grant changed.
#[test]
fn req_pers_003_a_cancel_records_task_cancelled_as_its_reason() {
    let (h, id) = waiting();
    h.runtime.cancel_task(&h.session, id).unwrap();
    let approval = h.persistence.load_approvals(id).unwrap().remove(0);
    assert_eq!(approval.status, ApprovalStatus::Invalidated);
    assert_eq!(
        approval.invalidation,
        Some(crate::approval::InvalidationReason::TaskCancelled)
    );
    let json = serde_json::to_value(&approval).unwrap();
    assert_eq!(json["invalidation"], "task_cancelled");
}

/// REQ-PERS-003 (handoff 019a-3, item 5): a `running` task with an action not ended, its budget
/// one step from its end, is cancelled: the step ends `cancelled`, the task is `cancelled` with the
/// step counted, and no step ends `halted` under a task that was cancelled.
#[test]
fn req_pers_003_a_cancel_counts_the_steps_it_ends_in_the_cancelled_task() {
    let h = Harness::with_policy(vec![act("write_file", "src/lib.rs")], approval_policy());
    let id = h.create_with(|r| {
        r.budgets = Some(crate::step::Budgets {
            steps: 2,
            ..crate::step::Budgets::default()
        })
    });
    assert_eq!(h.step(id).outcome, StepOutcome::Waited);
    h.runtime
        .approve_action(&h.session, id, None, Answering::default())
        .unwrap();
    leave_action_running(&h, id);
    assert_eq!(h.state(id), TaskState::Running);
    let counted = h.runtime.get_task(id).unwrap().task.counters.steps;
    let task = h.runtime.cancel_task(&h.session, id).unwrap();
    assert_eq!(task.state, TaskState::Cancelled);
    assert_eq!(task.counters.steps, counted + 1, "the step it ended counts");
    let stored = h.runtime.get_task(id).unwrap().task;
    assert_eq!(stored.state, TaskState::Cancelled);
    assert_eq!(stored.counters.steps, counted + 1);
    let steps = h.persistence.load_steps(id).unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].outcome, Some(StepOutcome::Cancelled));
    assert!(
        h.persistence
            .events()
            .iter()
            .filter(|e| e.task_id == Some(id))
            .all(|e| !matches!(
                e.event,
                crate::event::Event::StepFinished {
                    outcome: StepOutcome::Halted
                }
            )),
        "no step ends halted under a cancelled task"
    );
    assert!(
        h.persistence
            .events()
            .iter()
            .filter(|e| e.task_id == Some(id))
            .any(|e| matches!(
                e.event,
                crate::event::Event::StepFinished {
                    outcome: StepOutcome::Cancelled
                }
            ))
    );
}

/// What `task show` says of the task: whether it tells a decision already made.
fn says_a_decision_was_made(h: &Harness, id: TaskId) -> bool {
    let reader = Reader::new(h.persistence.clone(), h.workspaces.clone(), h.clock.clone());
    match reader.show_task(id).unwrap() {
        TaskShown::Whole { view, .. } => view.decision_already_made,
        TaskShown::Newer { .. } => panic!("the task reads"),
    }
}

/// REQ-PERS-003, REQ-MAIN-006 (handoff 019a-4, item 1): `task show` tells that a task's decision
/// was already made when it waits for an approval and the store holds none that is `pending` or
/// `approved`; and it **says nothing** when the task has an approval record that this release cannot
/// read (a newer release's), which might be the pending one, so that "Cancel it" is never advice
/// that loses the task.
#[test]
fn req_pers_003_task_show_says_nothing_of_a_decision_when_an_approval_record_cannot_be_read() {
    let (h, id) = waiting();
    // A request pending: nothing is said.
    assert!(!says_a_decision_was_made(&h, id));
    // The request is invalidated and nothing is pending: the task a release before 0.16 left.
    let mut approval = h.persistence.load_pending_approval(id).unwrap().unwrap();
    approval.invalidate(crate::approval::InvalidationReason::GrantsChanged);
    let task = h.persistence.load_task(id).unwrap().unwrap();
    h.persistence
        .record_approval_decision(&task, &approval, &[])
        .unwrap();
    assert!(says_a_decision_was_made(&h, id));
    // An approval record of a newer release is held beside it: it might be the pending request.
    let mut record = serde_json::to_value(&approval).unwrap();
    record["status"] = json!("a_status_of_a_newer_release");
    h.persistence
        .hold_raw(id, crate::newer::RecordKind::Approval, &record.to_string());
    assert!(!says_a_decision_was_made(&h, id));
}
