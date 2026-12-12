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
        stalled: vec![stalled("s", "no workspace for the task")],
        held: None,
    };
    stopped.add(Answered {
        pid: 2,
        paused: ids(&["b", "a"]),
        queued: ids(&["a", "c", "d"]),
        // Listed once, as the first daemon said it; one that the other daemon paused is paused.
        stalled: vec![
            stalled("s", "no workspace for the task"),
            stalled("b", "gone"),
        ],
    });
    assert_eq!(stopped.also, [2]);
    assert_eq!(stopped.paused, ids(&["a", "b"]));
    assert_eq!(stopped.queued, ids(&["c", "d"]));
    assert_eq!(
        stopped.stalled,
        vec![stalled("s", "no workspace for the task")]
    );
}

/// Handoff 018b-8: a task the first daemon could not pause (stalled) and the second daemon paused
/// is paused, and is not named as stalled too.
#[test]
fn ed_19_a_task_that_the_first_daemon_left_stalled_and_the_second_paused_is_listed_as_paused() {
    let mut stopped = Stopped {
        pid: 1,
        also: Vec::new(),
        paused: Vec::new(),
        queued: Vec::new(),
        stalled: vec![stalled("a", "gone"), stalled("s", "no workspace")],
        held: None,
    };
    stopped.add(Answered {
        pid: 2,
        paused: ids(&["a"]),
        queued: Vec::new(),
        stalled: Vec::new(),
    });
    assert_eq!(stopped.paused, ids(&["a"]));
    assert_eq!(stopped.stalled, vec![stalled("s", "no workspace")]);
}

fn stalled(task_id: &str, error: &str) -> crate::daemon::wire::StalledTask {
    crate::daemon::wire::StalledTask {
        task_id: task_id.to_owned(),
        error: error.to_owned(),
    }
}

/// Handoff 018b-8: the report names the stalled tasks, each with its failure, and has no `stalled`
/// when there are none (the document is what it was).
#[test]
fn ed_19_stopped_report_lists_the_stalled_tasks_only_when_there_are_some() {
    let mut stopped = two_stopped(None);
    assert!(stopped.report().get("stalled").is_none());
    stopped.stalled = vec![stalled("s", "no workspace for the task")];
    assert_eq!(
        stopped.report()["stalled"],
        serde_json::json!([{"task_id": "s", "error": "no workspace for the task"}])
    );
}

fn two_stopped(held: Option<super::stop_wait::StillHeld>) -> Stopped {
    Stopped {
        pid: 1,
        also: vec![2],
        paused: ids(&["a"]),
        queued: ids(&["b"]),
        stalled: Vec::new(),
        held,
    }
}

/// External design §19.5: a stop made for another request reports what `daemon stop` reports:
/// **stopped only with the store free,** and otherwise the holder's process, no `stopped`, and
/// the words of the failure. (`mutation: a held store reported as stopped`)
#[test]
fn ed_19_5_a_stop_made_for_a_request_says_stopped_only_with_the_store_free() {
    let free = super::stopped_for_request(&two_stopped(None));
    assert_eq!(
        free.daemon,
        serde_json::json!({
            "stopped": true, "pid": 1, "also_stopped": [2], "paused": ["a"], "queued": ["b"],
        })
    );
    assert!(free.still_held.is_none());
    let held = super::stop_wait::StillHeld { holder: Some(9) };
    let held = super::stopped_for_request(&two_stopped(Some(held)));
    assert_eq!(
        held.daemon,
        serde_json::json!({
            "pid": 1, "also_stopped": [2], "paused": ["a"], "queued": ["b"], "holder_pid": 9,
        })
    );
    let words = held.still_held.expect("a failure");
    assert!(words.contains("process 9"), "{words}");
    assert!(words.contains("(pid 1, pid 2)"), "{words}");
}

/// External design §19.5: a stop that no daemon answered, with the store held to the end, lists
/// no task and no daemon, names the holder, and says that none answered.
#[test]
fn ed_19_5_a_stop_no_daemon_answered_names_the_holder_and_lists_nothing() {
    let held = super::stop_wait::StillHeld { holder: Some(9) };
    assert_eq!(
        super::still_held_object(None, held),
        serde_json::json!({"paused": [], "queued": [], "holder_pid": 9})
    );
    let words = super::still_held_words(None, held);
    assert!(
        words.contains("process 9") && words.contains("no daemon answered"),
        "{words}"
    );
}

/// External design §19.5: **a process that lost the store to another did not fail to start,**
/// and is told by the refusal every writer is given (`conflict` naming the holder's process, or
/// saying that it is not known), never by its words. Another `conflict`, and the same detail
/// under another kind, are not it. (`mutation: any conflict counts`; `mutation: any end counts`)
#[test]
fn ed_19_5_a_process_that_lost_the_store_is_told_by_what_it_said() {
    let said = |kind: &str, detail: serde_json::Value| {
        let document = serde_json::json!({
            "error": {"kind": kind, "message": "words", "detail": detail},
        });
        super::said_by_process(&document.to_string())
            .expect("said")
            .1
    };
    for pid in [serde_json::json!(7), serde_json::Value::Null] {
        assert!(super::lost_the_store(&said(
            "conflict",
            serde_json::json!({ "holder_pid": pid })
        )));
    }
    assert!(!super::lost_the_store(&said(
        "conflict",
        serde_json::json!({})
    )));
    assert!(!super::lost_the_store(&said(
        "internal",
        serde_json::json!({ "holder_pid": 7 })
    )));
}

/// External design §19.5, "A daemon met while it ends" (handoff 018g-3, item 5; 018f-5, item 3):
/// **a command that acts waits for a daemon that refuses because it is ending,** and for a daemon
/// that holds the store and answers nobody, **and for a holder that cannot be told**, as for that
/// daemon. A daemon that answers otherwise, a store that is free or held by something that was
/// read and is no daemon, is not waited for. (`mutation: an ending daemon is not waited for`;
/// `mutation: any holder is waited for`; `mutation: any daemon that answers is waited for`;
/// `mutation: waits takes Unknown for no daemon`)
#[test]
fn ed_19_5_what_a_command_waits_for_before_it_goes_on_without_a_daemon() {
    use crate::daemon::holder::{Held, Untold};
    let not_looked = || -> Held { panic!("a daemon answered: the holder is not looked at") };
    assert!(super::waits(Some(true), not_looked));
    assert!(!super::waits(Some(false), not_looked));
    assert!(super::waits(None, || Held::Daemon(7)));
    for untold in [Untold::Lock, Untold::Record, Untold::Registry] {
        assert!(super::waits(None, || Held::Unknown(untold)), "{untold:?}");
    }
    for held in [Held::Free, Held::Other(7)] {
        assert!(!super::waits(None, || held), "{held:?}");
    }
}

/// External design §19.5 (018f-5, item 3): **a look that fails is looked at again, for each
/// state of the holder as `waits` reads it:** while a daemon holds the store, and while it cannot
/// be told whose the store is; once more after a store that is free, or another's that was read,
/// and then it is the answer. (`mutation: look_again takes Unknown for no daemon`)
#[test]
fn ed_19_5_a_failed_look_is_looked_at_again_while_the_holder_is_not_told() {
    use crate::daemon::holder::{Held, Untold};
    for held in [
        Held::Daemon(7),
        Held::Unknown(Untold::Lock),
        Held::Unknown(Untold::Record),
        Held::Unknown(Untold::Registry),
    ] {
        let mut failing = super::Failing::default();
        for _ in 0..3 {
            assert!(failing.look_again(held), "{held:?}");
        }
    }
    for held in [Held::Free, Held::Other(7)] {
        let mut failing = super::Failing::default();
        assert!(failing.look_again(held), "once more: {held:?}");
        assert!(!failing.look_again(held), "then said: {held:?}");
    }
    // What cannot be told, after a store that was free, is looked at again, as a daemon is.
    let mut failing = super::Failing::default();
    assert!(failing.look_again(Held::Free));
    assert!(failing.look_again(Held::Unknown(Untold::Record)));
    assert!(failing.look_again(Held::Unknown(Untold::Record)));
}

/// A wait over scripted looks: the daemon first met is ending (`true` is a daemon that is), each
/// look comes to the next of `looks` with the store held as it says, and the bound is reached
/// after the last. Returns what the wait came to and how many looks it made.
fn waited_out(
    looks: Vec<(
        Result<Option<bool>, crate::daemon::connect::ReachError>,
        crate::daemon::holder::Held,
    )>,
) -> (
    Result<Option<bool>, crate::daemon::connect::ReachError>,
    usize,
) {
    let all = looks.len();
    let looks = std::cell::RefCell::new(std::collections::VecDeque::from(looks));
    // The holder as the last look left it.
    let held = std::cell::Cell::new(crate::daemon::holder::Held::Free);
    let end = super::wait_out(
        Some(true),
        || {
            let (look, holder) = looks.borrow_mut().pop_front().expect("a look");
            held.set(holder);
            look
        },
        || held.get(),
        |ending| *ending,
        || !looks.borrow().is_empty(),
    );
    let made = all - looks.borrow().len();
    (end, made)
}

fn did_not_greet() -> Result<Option<bool>, crate::daemon::connect::ReachError> {
    Err(crate::daemon::connect::ReachError::Hello(
        "end of stream".into(),
    ))
}

/// External design §19.5, "A daemon met while it ends" (handoff 018g-3, item 5; seen on Windows,
/// where a pipe has no file whose removal says that its daemon ended): **a look that fails while
/// an ending daemon is waited out is that daemon closing, and is looked at again:** as long as a
/// daemon holds the store, and once more when the store is seen with none. (`mutation: a failed
/// look is the answer`; `mutation: no look after the store is seen free`; `mutation: the failures
/// counted across an answer`)
#[test]
fn ed_19_5_a_look_that_fails_while_a_daemon_is_waited_out_is_looked_at_again() {
    use crate::daemon::holder::Held;
    let daemon = Held::Daemon(7);
    let (end, made) = waited_out(vec![
        (did_not_greet(), daemon),
        (did_not_greet(), daemon),
        (Ok(None), Held::Free),
    ]);
    assert!(matches!(end, Ok(None)), "{end:?}");
    assert_eq!(made, 3);
    // The daemon is gone between the look that failed and the look at the holder.
    let (end, made) = waited_out(vec![(did_not_greet(), Held::Free), (Ok(None), Held::Free)]);
    assert!(matches!(end, Ok(None)), "{end:?}");
    assert_eq!(made, 2);
    // A failure after an answer is a new one.
    let (end, made) = waited_out(vec![
        (did_not_greet(), Held::Other(7)),
        (Ok(Some(true)), daemon),
        (did_not_greet(), Held::Free),
        (Ok(None), Held::Free),
    ]);
    assert!(matches!(end, Ok(None)), "{end:?}");
    assert_eq!(made, 4);
}

/// External design §19.5 (handoff 018g-3, item 5): **what fails for good is still said:** twice
/// with no daemon holding the store, at the bound, and at once when mimlys refuses on purpose.
/// (`mutation: a failure looked at again for good`; `mutation: a refused peer looked at again`;
/// `mutation: a failure at the bound is no daemon`)
#[test]
fn ed_19_5_a_look_that_fails_for_good_while_a_daemon_is_waited_out_is_said() {
    use crate::daemon::connect::ReachError;
    use crate::daemon::holder::Held;
    use crate::daemon::plat::SocketError;
    let never = || (Ok(None), Held::Free);
    let (end, made) = waited_out(vec![
        (did_not_greet(), Held::Other(9)),
        (did_not_greet(), Held::Free),
        never(),
    ]);
    assert!(matches!(end, Err(ReachError::Hello(_))), "{end:?}");
    assert_eq!(made, 2);
    let (end, made) = waited_out(vec![(did_not_greet(), Held::Daemon(7))]);
    assert!(matches!(end, Err(ReachError::Hello(_))), "{end:?}");
    assert_eq!(made, 1);
    #[cfg(unix)]
    let peer = SocketError::Peer { uid: 4242 };
    #[cfg(windows)]
    let peer = SocketError::Peer {
        user: "S-1-5-21-0".into(),
    };
    let (end, made) = waited_out(vec![
        (Err(ReachError::Socket(peer)), Held::Daemon(7)),
        never(),
    ]);
    assert!(matches!(end, Err(ReachError::Socket(_))), "{end:?}");
    assert_eq!(made, 1);
}

/// REQ-CLI-008, external design §19.5: a stop that no daemon had answered, and that stopped one
/// during its wait, **keeps what holds the store still,** so that it says no daemon stopped.
/// (`mutation: a daemon stopped late forgets the held store`)
#[test]
fn req_cli_008_a_daemon_stopped_late_with_the_store_held_is_not_a_stop() {
    use super::Unanswered;
    let held = super::stop_wait::StillHeld { holder: Some(9) };
    let Unanswered::Stopped(stopped) = super::after_unanswered(Some(two_stopped(None)), Some(held))
    else {
        panic!("a daemon answered and was stopped");
    };
    assert_eq!(stopped.held, Some(held));
    assert!(matches!(
        super::after_unanswered(None, Some(held)),
        Unanswered::Held(h) if h == held
    ));
    assert!(matches!(
        super::after_unanswered(None, None),
        Unanswered::None { holder: None }
    ));
}

/// A greeted daemon of a look: whether it is ending, whether this client may use it, and the
/// status it gives when asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Greeted {
    ending: bool,
    usable: bool,
    status: Option<u8>,
}

/// One look over what it met, with `holder` the process of the daemon that holds the store.
fn one_look(
    met: Result<Option<Greeted>, crate::daemon::connect::ReachError>,
    holder: Option<u32>,
) -> Result<super::Looked<Greeted, u8>, crate::daemon::connect::ReachError> {
    super::looked(
        met,
        |d| d.ending,
        |d| d.usable,
        |d| d.status,
        // The greeted daemon's own process stands in where the store names none.
        |greeted| holder.or(greeted.map(|_| 99)),
    )
}

/// External design §19.5, "What reports, never waits" (handoff 018g-4, item 3): **each report of
/// one look.** None; a daemon that serves, with its status; a refusal for good; and a daemon that
/// is named without a status: an ending one, one that gives none, one that holds the store with
/// nothing at its address, and one that does not greet in time. A greeting that failed otherwise,
/// no greeting with no daemon behind it, and what mimlys refuses on purpose stay errors.
/// (`mutation: a silent daemon reported as none`; `mutation: an ending daemon refused`;
/// `mutation: a refusal on purpose reported as starting`; `mutation: a closed greeting reported
/// as starting`)
#[test]
fn ed_19_5_each_report_of_one_look() {
    use super::Looked;
    use crate::daemon::connect::ReachError;
    let serving = Greeted {
        ending: false,
        usable: true,
        status: Some(1),
    };
    for holder in [None, Some(7)] {
        let looked = one_look(Ok(Some(serving)), holder);
        assert!(
            matches!(looked, Ok(Looked::Serves(d, 1)) if d == serving),
            "{looked:?}"
        );
        let refusing = Greeted {
            usable: false,
            ..serving
        };
        let looked = one_look(Ok(Some(refusing)), holder);
        assert!(
            matches!(looked, Ok(Looked::Refuses(d)) if d == refusing),
            "{looked:?}"
        );
    }
    let ending = Greeted {
        ending: true,
        usable: false,
        status: None,
    };
    let silent = Greeted {
        status: None,
        ..serving
    };
    for greeted in [ending, silent] {
        let looked = one_look(Ok(Some(greeted)), Some(7));
        assert!(matches!(looked, Ok(Looked::Silent(7))), "{looked:?}");
        let looked = one_look(Ok(Some(greeted)), None);
        assert!(matches!(looked, Ok(Looked::Silent(99))), "{looked:?}");
    }
    assert!(matches!(one_look(Ok(None), None), Ok(Looked::None)));
    assert!(matches!(one_look(Ok(None), Some(7)), Ok(Looked::Silent(7))));
    let quiet = || Err(ReachError::NoAnswer("timed out".into()));
    assert!(matches!(one_look(quiet(), Some(7)), Ok(Looked::Silent(7))));
    assert!(matches!(
        one_look(quiet(), None),
        Err(ReachError::NoAnswer(_))
    ));
    let looked = one_look(Err(ReachError::Hello("end of stream".into())), Some(7));
    assert!(matches!(looked, Err(ReachError::Hello(_))), "{looked:?}");
    #[cfg(unix)]
    let peer = crate::daemon::plat::SocketError::Peer { uid: 4242 };
    #[cfg(windows)]
    let peer = crate::daemon::plat::SocketError::Peer {
        user: "S-1-5-21-0".into(),
    };
    let looked = one_look(Err(ReachError::Socket(peer)), Some(7));
    assert!(matches!(looked, Err(ReachError::Socket(_))), "{looked:?}");
}

/// External design §19.5 (item 3): **a daemon that gives no status is named, as starting or
/// ending, with its pid,** in the lines (the log's tail after them) and in the `daemon` object;
/// `status` says the same in its mode line, its `mode` and its `daemon`. (`mutation: the pid left
/// out of the report`; `mutation: status calls a silent daemon embedded`)
#[test]
fn ed_19_5_a_daemon_that_gives_no_status_is_named_in_text_and_json() {
    let log = std::path::Path::new("logs/daemon.log");
    let (lines, object) = super::silent_report(7, "/data", log, Some(vec!["a line".into()]));
    assert_eq!(
        lines,
        [
            "a daemon (pid 7) holds /data and does not answer: it is starting or ending",
            "a line",
        ]
    );
    assert_eq!(
        object,
        serde_json::json!({
            "running": true,
            "answers": false,
            "state": "starting_or_ending",
            "pid": 7,
            "log": "logs/daemon.log",
            "log_tail": ["a line"],
        })
    );
    let (lines, object) = super::silent_report(7, "/data", log, None);
    assert_eq!(lines.len(), 1);
    assert_eq!(object["log_tail"], serde_json::Value::Null);
    assert_eq!(
        crate::messages::mode_silent(7),
        "mode: served by a daemon (pid 7) that does not answer: it is starting or ending"
    );
}

/// External design §19.5: **a daemon that gives no status is named by the store's holder,** and,
/// when that is no daemon or cannot be told, by the process that greeted. (`mutation: the greeted
/// process is not named`; `mutation: the greeted process named before the holder`)
#[test]
fn ed_19_5_a_silent_daemon_is_named_by_the_holder_first() {
    use crate::daemon::holder::Held;
    assert_eq!(super::named(Held::Daemon(7), Some(9)), Some(7));
    assert_eq!(super::named(Held::Daemon(7), None), Some(7));
    for held in [
        Held::Free,
        Held::Other(7),
        Held::Unknown(crate::daemon::holder::Untold::Registry),
    ] {
        assert_eq!(super::named(held, Some(9)), Some(9));
    }
    assert_eq!(super::named(Held::Free, None), None);
}

/// Handoff 018b-10: a stalled task that was read after the start is said with the state read, and
/// its entry carries `state` and `halt_reason` of the record; a halt reason is carried only when the
/// record has one. (`mutation: the entry has no state`; `mutation: the state words not the ones
/// read`)
#[test]
fn ed_19_a_stalled_task_that_was_read_is_said_with_its_state_and_its_entry_carries_it() {
    let task = stalled("t", "no workspace for the task");
    let halted = serde_json::json!({"state": "halted", "halt_reason": "recovered"});
    let (entry, said) = super::after_start_of(
        Ok(("halted: recovered after a restart".to_owned(), halted)),
        None,
        &task,
    );
    assert_eq!(
        said,
        Ok(
            "task t, stalled before the restart, is now halted: recovered after a restart"
                .to_owned()
        )
    );
    assert_eq!(
        entry,
        serde_json::json!({"task_id": "t", "error": "no workspace for the task",
            "state": "halted", "halt_reason": "recovered"})
    );
    // Running again: a state and no halt reason.
    let running = serde_json::json!({"state": "running"});
    let (entry, said) = super::after_start_of(Ok(("running".to_owned(), running)), None, &task);
    assert_eq!(
        said,
        Ok("task t, stalled before the restart, is now running".to_owned())
    );
    assert_eq!(
        entry,
        serde_json::json!({"task_id": "t", "error": "no workspace for the task", "state": "running"})
    );
}

/// Handoff 018b-10: a read that fails says nothing of a state: the line goes to standard error and
/// names `mimlys task show <id>`, and the entry has the failure of the stop and no `state`.
/// (`mutation: a failed read still says a state`; `mutation: the failed read's line on standard
/// output`)
#[test]
fn ed_19_a_stalled_task_that_could_not_be_read_is_said_on_standard_error_with_no_state() {
    let task = stalled("t", "no workspace for the task");
    let (entry, said) = super::after_start_of(Err("the store is gone".to_owned()), None, &task);
    let diagnostic = said.expect_err("nothing is said on standard output");
    assert!(diagnostic.contains("could not be read"), "{diagnostic}");
    assert!(diagnostic.contains("the store is gone"), "{diagnostic}");
    assert!(diagnostic.contains("`mimlys task show t`"), "{diagnostic}");
    assert!(!diagnostic.contains("is now"), "{diagnostic}");
    assert_eq!(
        entry,
        serde_json::json!({"task_id": "t", "error": "no workspace for the task"})
    );
}

/// Handoff 018b-11: a task that the start drove and whose step failed again is `running` in the
/// record, and the daemon says that no step runs it: the line says so with the failure, and the
/// entry carries `stalled_again: {error}` beside `state`. A task that is not `running` is never said
/// to have stalled again, and with no answer of the daemon there is no `stalled_again`.
/// (`mutation: the restart reads the store alone`; `mutation: stalled_again for a halted task`)
#[test]
fn ed_19_a_stalled_task_the_start_drove_and_that_stalled_again_is_said_to_be() {
    let task = stalled("t", "no workspace for the task");
    let again = stalled("t", "no workspace for the task, again");
    let running = serde_json::json!({"state": "running"});
    let (entry, said) = super::after_start_of(
        Ok(("running".to_owned(), running.clone())),
        Some(&again),
        &task,
    );
    let line = said.expect("said on standard output");
    assert!(
        line.starts_with("task t, stalled before the restart, is now running, and stalled again: "),
        "{line}"
    );
    assert!(line.contains("no workspace for the task, again"), "{line}");
    assert!(line.contains("the next start recovers it"), "{line}");
    assert_eq!(
        entry,
        serde_json::json!({"task_id": "t", "error": "no workspace for the task",
            "state": "running", "stalled_again": {"error": "no workspace for the task, again"}})
    );
    // Not read as stalled by the daemon: no `stalled_again`, the plain line.
    let (entry, said) = super::after_start_of(Ok(("running".to_owned(), running)), None, &task);
    assert_eq!(
        said,
        Ok("task t, stalled before the restart, is now running".to_owned())
    );
    assert!(entry.get("stalled_again").is_none(), "{entry}");
    // A task the record does not have `running` is not stalled, whatever a list says.
    let halted = serde_json::json!({"state": "halted", "halt_reason": "recovered"});
    let (entry, said) = super::after_start_of(
        Ok(("halted: recovered after a restart".to_owned(), halted)),
        Some(&again),
        &task,
    );
    assert!(entry.get("stalled_again").is_none(), "{entry}");
    assert!(!said.unwrap().contains("stalled again"));
}
