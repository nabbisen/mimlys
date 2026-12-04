//! The report of a stop that stopped more than one daemon (handoff 018g-2, item 3). The tests of
//! `daemon_lifecycle` stop two daemons that hold no task, so the merged lists are held here.

use super::{Answered, Stopped};

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

/// REQ-CLI-008, external design §19.5: each task is listed once, and one that either daemon paused
/// is listed as paused, not as one that waited in line and did not start.
#[test]
fn req_cli_008_two_stops_list_each_task_once_and_paused_before_queued() {
    let mut stopped = Stopped {
        pid: 1,
        also: Vec::new(),
        paused: ids(&["a"]),
        queued: ids(&["b", "c"]),
        held: None,
    };
    stopped.add(Answered {
        pid: 2,
        paused: ids(&["b", "a"]),
        queued: ids(&["a", "c", "d"]),
    });
    assert_eq!(stopped.also, [2]);
    assert_eq!(stopped.paused, ids(&["a", "b"]));
    assert_eq!(stopped.queued, ids(&["c", "d"]));
}
