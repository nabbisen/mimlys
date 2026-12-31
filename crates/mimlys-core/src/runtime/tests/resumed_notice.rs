//! A resumed task's model is told (RFC 022 decision 5; REQ-TASK-005): the context after a
//! resumption holds one runtime segment, `feedback kind="resumed"`, that says what happened since
//! the model last acted, once; a task never stopped gets none. The segment is the runtime's own,
//! beside the decision request and never inside an observation.

use super::*;
use crate::event::{Event, RecoveryDisposition};

fn harness(steps: usize) -> Harness {
    let decisions = (0..steps)
        .map(|n| act("read_file", &format!("f{n}")))
        .collect();
    let h = Harness::new(decisions);
    for _ in 0..steps {
        h.tools.script(
            "read_file",
            ExecutionOutcome::succeeded(json!({"content": "x"}), 1),
        );
    }
    h
}

/// The whole text the model received in its last request.
fn context(h: &Harness) -> String {
    h.backend
        .requests()
        .pop()
        .expect("a request")
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the last request's `resumed` segment says, if it has one.
fn notice(h: &Harness) -> Option<String> {
    context(h)
        .split("<<feedback kind=\"resumed\">>")
        .nth(1)
        .and_then(|rest| rest.split("<</feedback>>").next())
        .map(str::to_owned)
}

fn recovered(h: &Harness, id: TaskId, disposition: RecoveryDisposition) {
    h.persistence
        .append_event(&h.runtime.event(
            crate::event::Actor::Runtime,
            Some(id),
            None,
            None,
            Event::TaskRecovered { disposition },
        ))
        .unwrap();
}

/// A task that was never stopped is told nothing, in any of its steps.
#[test]
fn req_task_005_a_task_never_stopped_gets_no_notice() {
    let h = harness(3);
    let id = h.create();
    for _ in 0..3 {
        h.step(id);
        assert_eq!(notice(&h), None, "{}", context(&h));
    }
}

/// A task that was paused and resumed is told so, once.
#[test]
fn req_task_005_a_paused_and_resumed_task_is_told_once() {
    let h = harness(4);
    let id = h.create();
    h.step(id);
    h.runtime.pause_task(&h.session, id).unwrap();
    if h.state(id) != TaskState::Paused {
        h.step(id);
    }
    assert_eq!(h.state(id), TaskState::Paused);
    h.runtime.resume_task(&h.session, id, None).unwrap();
    h.step(id);
    let said = notice(&h).expect("the context after the resumption holds the notice");
    assert!(said.contains("paused and has been resumed"), "{said}");
    h.step(id);
    assert_eq!(notice(&h), None, "not repeated: {}", context(&h));
}

/// A task that halted is told why it halted, and that it was resumed.
#[test]
fn req_task_005_a_halted_and_resumed_task_is_told_the_reason() {
    let h = harness(6);
    let id = h.create_with(|r| {
        let mut budgets = crate::policy::Policy::shipped().profiles["workspace"].budgets;
        budgets.steps = 2;
        r.budgets = Some(budgets);
    });
    h.step(id);
    h.step(id);
    assert!(matches!(
        h.state(id),
        TaskState::Halted {
            halt_reason: HaltReason::BudgetSteps,
            ..
        }
    ));
    h.runtime
        .resume_task(
            &h.session,
            id,
            Some(Extension {
                steps: Some(5),
                deadline: None,
            }),
        )
        .unwrap();
    h.step(id);
    let said = notice(&h).expect("a notice");
    assert!(
        said.contains("halted (reason: budget_steps) and has been resumed"),
        "{said}"
    );
    h.step(id);
    assert_eq!(notice(&h), None, "not repeated");
}

/// A task recovered after a restart is told so, with what became of the action in flight.
#[test]
fn req_task_005_a_recovered_task_is_told_the_outcome_of_the_action_in_flight() {
    for (disposition, words) in [
        (RecoveryDisposition::Clean, "No action was in flight"),
        (
            RecoveryDisposition::RolledBack,
            "The action that was in flight was rolled back",
        ),
        (
            RecoveryDisposition::UnknownOutcome,
            "The action that was in flight has an unknown outcome",
        ),
    ] {
        let h = harness(3);
        let id = h.create();
        h.step(id);
        recovered(&h, id, disposition);
        h.step(id);
        let said = notice(&h).unwrap_or_else(|| panic!("{disposition:?}: {}", context(&h)));
        assert!(said.contains("has recovered it"), "{said}");
        assert!(said.contains(words), "{disposition:?}: {said}");
        h.step(id);
        assert_eq!(notice(&h), None, "{disposition:?}: not repeated");
    }
}

/// A task whose workspace the user rolled back is told which snapshot.
#[test]
fn req_task_005_a_task_whose_workspace_was_rolled_back_is_told_which_snapshot() {
    let h = harness(4);
    let id = h.create();
    h.step(id);
    h.runtime.pause_task(&h.session, id).unwrap();
    if h.state(id) != TaskState::Paused {
        h.step(id);
    }
    let record = h.runtime.rollback_workspace(&h.session, id, None).unwrap();
    h.runtime.resume_task(&h.session, id, None).unwrap();
    h.step(id);
    let said = notice(&h).expect("a notice");
    assert!(said.contains("paused and has been resumed"), "{said}");
    assert!(
        said.contains(&format!(
            "rolled back by the user to snapshot {}",
            record.snapshot_id
        )),
        "{said}"
    );
}

/// The notice is the runtime's own segment, beside the decision request, and no observation holds
/// it.
#[test]
fn req_task_005_the_notice_is_a_segment_of_its_own_and_in_no_observation() {
    let h = harness(3);
    let id = h.create();
    h.step(id);
    recovered(&h, id, RecoveryDisposition::Clean);
    h.step(id);
    let text = context(&h);
    let at = text
        .find("<<feedback kind=\"resumed\">>")
        .expect("the segment");
    let before = &text[..at];
    assert_eq!(
        before.matches("<<observation").count(),
        before.matches("<</observation>>").count(),
        "the segment is not inside an observation"
    );
    assert_eq!(text.matches("kind=\"resumed\"").count(), 1);
}
