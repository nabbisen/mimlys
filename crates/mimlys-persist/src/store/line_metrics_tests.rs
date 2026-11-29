//! REQ-OBS-009 in the store (handoff 014e, item 1b.1; RFC 014 decision 10): the waits in a
//! daemon's line, recorded as `task.line_changed`, are counted by `metrics` as the waits for a
//! slot are, per task and over all tasks.

use super::tests::{Fx, sequence};
use crate::sqlite::open;
use mimlys_core::event::{Event, LineState};
use mimlys_core::spi::{Persistence, PersistenceRead};

fn line(state: LineState, waited_ms: Option<u64>) -> Event {
    Event::TaskLineChanged {
        state,
        behind: None,
        waited_ms,
    }
}

/// A wait that ended in a start, and one that ended by the task leaving the line, are counted
/// with their time; a wait that has not ended, and an event without a time, are not.
/// (`mutation: line_wait_ms not summed` and `mutation: line_waits not counted`)
#[test]
fn req_obs_009_waits_in_a_daemons_line_are_summed_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    let fx = Fx::new();
    let (task, _) = sequence(&store, &fx, 3, false);
    for event in [
        line(LineState::Waiting, None),
        line(LineState::Started, Some(1500)),
        line(LineState::Waiting, None),
        line(LineState::Left, Some(700)),
        // A record with no time (a newer or older writer's) adds nothing.
        line(LineState::Left, None),
    ] {
        store.append_event(&fx.event(&task, event)).unwrap();
    }
    for metrics in [
        store.metrics(Some(task.task_id)).unwrap(),
        store.metrics(None).unwrap(),
    ] {
        assert_eq!(metrics.line_wait_ms, 2200);
        assert_eq!(metrics.line_waits, 2);
        // The wait for a slot is its own count, untouched by the line's.
        assert_eq!(metrics.admission_wait_ms, 0);
        assert_eq!(metrics.admission_waits, 0);
        assert_eq!(metrics.events_by_name.get("task.line_changed"), Some(&5));
    }
}

/// The metrics are per task: another task's waits are not the task's.
#[test]
fn req_obs_009_a_tasks_line_wait_is_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    let fx = Fx::new();
    let (first, _) = sequence(&store, &fx, 3, false);
    let (second, _) = sequence(&store, &fx, 3, false);
    store
        .append_event(&fx.event(&first, line(LineState::Started, Some(900))))
        .unwrap();
    store
        .append_event(&fx.event(&second, line(LineState::Left, Some(100))))
        .unwrap();
    let of_first = store.metrics(Some(first.task_id)).unwrap();
    assert_eq!((of_first.line_wait_ms, of_first.line_waits), (900, 1));
    let of_second = store.metrics(Some(second.task_id)).unwrap();
    assert_eq!((of_second.line_wait_ms, of_second.line_waits), (100, 1));
    let all = store.metrics(None).unwrap();
    assert_eq!((all.line_wait_ms, all.line_waits), (1000, 2));
}
