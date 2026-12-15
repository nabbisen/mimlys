//! The event `task.model_changed` (handoff 019b, items 6 and 7; REQ-MDL-010, REQ-PERS-003;
//! RFC 019 decision 4; external design §17.1, §20): the first step decided by another model than
//! the one the task last ran with writes it, in the write that records that step's model; a step
//! of the same model writes none; a model that is not known writes none. Judged by the store's
//! events and by the writes the store was given.

use super::*;
use crate::event::Event;

fn model_events(h: &Harness, id: TaskId) -> Vec<(String, String, String)> {
    h.persistence
        .events()
        .into_iter()
        .filter(|e| e.task_id == Some(id))
        .filter_map(|e| match e.event {
            Event::TaskModelChanged { backend, was, now } => Some((backend, was, now)),
            _ => None,
        })
        .collect()
}

fn step_model_writes(h: &Harness) -> usize {
    h.persistence
        .writes()
        .iter()
        .filter(|w| **w == "step_model")
        .count()
}

fn rig(models: &[Option<&str>]) -> (Harness, TaskId) {
    // Different files, so that the steps are not the same step three times (REQ-DEC-010).
    let h = Harness::new(
        (0..models.len())
            .map(|i| act("read_file", &format!("f{i}")))
            .collect(),
    );
    for _ in models {
        h.tools
            .script("read_file", ExecutionOutcome::succeeded(json!({}), 1));
    }
    h.backend.set_model(Some("m1"));
    let id = h.create();
    (h, id)
}

/// REQ-MDL-010, REQ-PERS-003 (RFC 019 decision 4): a backend whose model changes between two
/// steps writes the event once, with the step's write, and the event names the backend and both
/// models; the step of the same model before it, and the one after it, write none.
#[test]
fn req_mdl_010_a_model_changed_between_two_steps_writes_the_event_once_with_the_steps_write() {
    let (h, id) = rig(&[Some("m1"), Some("m2"), Some("m2")]);
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert!(
        model_events(&h, id).is_empty(),
        "the creation's model is the step's"
    );
    assert_eq!(step_model_writes(&h), 0, "no write of its own");

    h.backend.set_model(Some("m2"));
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert_eq!(
        model_events(&h, id),
        [("default".to_owned(), "m1".to_owned(), "m2".to_owned())]
    );
    assert_eq!(
        step_model_writes(&h),
        1,
        "written in the write of the step's model"
    );
    // The event is the step's own, after `step.started` and before its decision, and the step
    // that carries it records the model.
    let names = h.event_names(id);
    let started = names.iter().rposition(|n| n == "step.started").unwrap();
    assert_eq!(names[started + 1], "task.model_changed", "{names:?}");
    let steps = h.persistence.load_steps(id).unwrap();
    assert_eq!(steps[1].model.as_deref(), Some("m2"));
    let event = h
        .persistence
        .events()
        .into_iter()
        .find(|e| e.event.name() == "task.model_changed")
        .unwrap();
    assert_eq!(event.step_id, Some(steps[1].step_id));
    assert_eq!(
        event.request_id, None,
        "a step's own event carries no request id"
    );

    // The next step runs with the same model: told once, never again.
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert_eq!(model_events(&h, id).len(), 1);
    assert_eq!(step_model_writes(&h), 1);
}

/// REQ-MDL-010 (RFC 019 decision 4): a model that is not known, before or after, writes no event:
/// the comparison is made between two models, and a step that recorded none is skipped, so the
/// change from the last known model is told when a model is named again.
#[test]
fn req_mdl_010_a_model_that_is_unknown_writes_no_event() {
    let (h, id) = rig(&[Some("m1"), None, Some("m2"), Some("m2")]);
    // The backend names none: nothing to compare.
    h.backend.set_model(None);
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert!(model_events(&h, id).is_empty());
    // Named again, against the creation's model: the change is told.
    h.backend.set_model(Some("m2"));
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert_eq!(
        model_events(&h, id),
        [("default".to_owned(), "m1".to_owned(), "m2".to_owned())],
        "the step that named none is skipped"
    );

    // A task created when the backend named none has nothing to compare with at its first step.
    let h = Harness::new(vec![act("read_file", "a"), act("read_file", "b")]);
    for _ in 0..2 {
        h.tools
            .script("read_file", ExecutionOutcome::succeeded(json!({}), 1));
    }
    let id = h.create();
    h.backend.set_model(Some("m1"));
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert!(
        model_events(&h, id).is_empty(),
        "the creation recorded no model"
    );
    assert_eq!(step_model_writes(&h), 0);
    // The model the first step recorded is the one the next is compared with.
    h.backend.set_model(Some("m3"));
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert_eq!(
        model_events(&h, id),
        [("default".to_owned(), "m1".to_owned(), "m3".to_owned())]
    );
}

/// REQ-MDL-010, REQ-PERS-003 (RFC 019 decision 4): the model the start's notice compares
/// (`Runtime::model_change`) and the one the event compares are the same: after the step that
/// wrote the event, the start has nothing to say.
#[test]
fn req_mdl_010_the_event_and_the_starts_comparison_are_the_same() {
    let (h, id) = rig(&[Some("m1"), Some("m2")]);
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    h.backend.set_model(Some("m2"));
    let task = h.runtime.get_task(id).unwrap().task;
    let change = h.runtime.model_change(&task).unwrap().unwrap();
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert_eq!(
        model_events(&h, id),
        [(change.backend, change.was, change.now)],
        "what the start says is what the step writes"
    );
    assert_eq!(h.runtime.model_change(&task).unwrap(), None);
}
