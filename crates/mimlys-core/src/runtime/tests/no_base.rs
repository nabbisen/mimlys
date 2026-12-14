//! A task that a release before 0.16 left without the snapshot it starts from (REQ-PERS-003; RFC
//! 019 decision 2): every command that needs that snapshot says so, with the kind `state` and the
//! way out, and never `not found`. The store is as that release's kill left it: the task, `created`,
//! its workspace and its events, and no snapshot.

use super::*;

fn words(id: TaskId) -> String {
    format!(
        "task {id} has no base snapshot: its creation was interrupted (by a release before 0.16). Cancel it and delete it: mimlys task cancel {id}, then mimlys task delete {id}"
    )
}

fn without_its_base() -> (Harness, TaskId) {
    let h = Harness::new(vec![]);
    let id = h.create_with(|r| r.hold = true);
    assert_eq!(
        h.persistence.load_snapshots(id).unwrap().len(),
        1,
        "a task has its base"
    );
    h.persistence.forget_snapshots(id);
    (h, id)
}

fn is_the_message(error: &RuntimeError, id: TaskId) {
    assert!(
        matches!(error, RuntimeError::NoBaseSnapshot { task_id } if *task_id == id),
        "{error:?}"
    );
    assert_eq!(error.kind(), "state");
    assert_eq!(error.to_string(), words(id));
    assert!(!error.to_string().contains("not found"));
}

/// REQ-PERS-003: the plan of a promotion (`promote`, `promote --patch`) and a rollback with no
/// snapshot named say that the task has no base, and how to be rid of it.
#[test]
fn req_pers_003_promote_and_rollback_of_a_task_without_its_base_say_so() {
    let (h, id) = without_its_base();
    let error = h.runtime.promotion_plan(id).unwrap_err();
    is_the_message(&error, id);
    let error = h
        .runtime
        .rollback_workspace(&h.session, id, None)
        .unwrap_err();
    is_the_message(&error, id);
    // A snapshot that is named and is not there is still `not found`: that is a different fact.
    let named = crate::ids::SnapshotId::new(&crate::ids::ScriptedIds::default());
    let error = h
        .runtime
        .rollback_workspace(&h.session, id, Some(named))
        .unwrap_err();
    assert_eq!(error.kind(), "not_found", "{error:?}");
}

/// REQ-PERS-003: a fork from such a task (it is cancelled first, as the words say) says the same,
/// and nothing is made.
#[test]
fn req_pers_003_a_fork_of_a_task_without_its_base_says_so() {
    let (h, id) = without_its_base();
    h.runtime.cancel_task(&h.session, id).unwrap();
    let before = h.persistence.list_tasks().unwrap().len();
    let mut fork = create_request();
    fork.from_task = Some(id);
    let error = h.runtime.create_task(&h.session, fork).unwrap_err();
    is_the_message(&error, id);
    assert_eq!(
        h.persistence.list_tasks().unwrap().len(),
        before,
        "no task was made"
    );
}

/// REQ-PERS-003: the way out the words give works: `task cancel`, then `task delete`.
#[test]
fn req_pers_003_a_task_without_its_base_can_be_cancelled_and_deleted() {
    let (h, id) = without_its_base();
    let cancelled = h.runtime.cancel_task(&h.session, id).unwrap();
    assert_eq!(cancelled.state, TaskState::Cancelled);
    h.runtime.delete_task(&h.session, id, false).unwrap();
    assert_eq!(
        h.persistence.load_workspace_state(id).unwrap(),
        Some(crate::snapshot::WorkspaceState::Deleted)
    );
}
