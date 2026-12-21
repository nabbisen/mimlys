//! The driver (handoff 014b, item 4; RFC 014, Amendment 1; REQ-SCHED-001, REQ-SCHED-002): it
//! owns the tasks that requests made `running`, runs their steps one at a time until they wait
//! or end, and lets a task go when a request moved it. Judged by state: what the driver owns and
//! what the store holds.

use super::*;
use crate::api::{Envelope, Reply, Request};
use crate::driver::{Driver, Turn};
use crate::ids::RequestId;

/// A driver over a runtime of its own on the harness store and fakes: the harness is what the
/// test reads the store through.
fn driven(decisions: Vec<Value>, policy: Policy) -> (Driver, Harness) {
    let h = Harness::with_policy(decisions, policy.clone());
    let runtime = Runtime::new(RuntimeDeps {
        persistence: h.persistence.clone(),
        backend: h.backend.clone(),
        backend_name: "default".to_owned(),
        workspaces: h.workspaces.clone(),
        policy,
        ids: Arc::new(ScriptedIds::starting_at(500_000)),
        clock: h.clock.clone(),
        runtime_version: "0.1.0-test".into(),
        rules: PlatformRules::Posix,
        probe: crate::confine::Probe::unavailable("no backend in tests"),
        secrets: vec![],
        context_chars: crate::limits::LIM_C1_CONTEXT_CHARS,
        output_bytes: crate::limits::LIM_S4_OUTPUT_BYTES as usize,
    })
    .unwrap();
    (Driver::new(Arc::new(runtime)), h)
}

fn request(h: &Harness, request: Request) -> Envelope {
    Envelope {
        request_id: RequestId::new(&crate::ids::SystemIds),
        session: h.session.clone(),
        request,
    }
}

fn create(hold: bool) -> Request {
    Request::CreateTask(CreateTask {
        goal: "fix the failing test".into(),
        scope: ScopeSpec {
            root: "/home/u/project".into(),
            include: vec![],
        },
        profile: None,
        grants: vec![],
        budgets: None,
        deadline_ms: None,
        completion_check: None,
        hold,
        from_task: None,
        from_snapshot: None,
        plan_first: false,
        effort: None,
    })
}

fn task_of(reply: Reply) -> TaskId {
    match reply {
        Reply::Task(task) => task.task_id,
        other => panic!("not a task: {other:?}"),
    }
}

/// A request that makes a task `running` hands the task to the driver; one that does not, does
/// not.
#[test]
fn req_sched_002_a_request_that_makes_a_task_running_hands_it_to_the_driver() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let held = task_of(
        driver
            .handle(request(&h, create(true)))
            .into_result()
            .unwrap(),
    );
    assert!(!driver.owns(held), "a task held in `created` is not run");
    let resumed = driver
        .handle(request(
            &h,
            Request::ResumeTask {
                task_id: held,
                extend: None,
            },
        ))
        .into_result()
        .unwrap();
    assert_eq!(task_of(resumed), held);
    assert!(driver.owns(held), "a resume hands the task over");
    // A refused request hands nothing over.
    let cancelled = task_of(
        driver
            .handle(request(&h, Request::CancelTask { task_id: held }))
            .into_result()
            .unwrap(),
    );
    assert_eq!(cancelled, held);
    let refused = driver.handle(request(
        &h,
        Request::ResumeTask {
            task_id: held,
            extend: None,
        },
    ));
    assert!(refused.into_result().is_err());
}

/// REQ-SCHED-002: the driver runs the steps of the task it owns, one at a time, until the task
/// waits; then it lets the task go, and has nothing to do. A step is run by no one else.
#[test]
fn req_sched_002_the_driver_runs_the_steps_until_the_task_waits_and_then_lets_it_go() {
    let (driver, h) = driven(
        vec![
            act("read_file", "a"),
            json!({"decision": "ask_user", "question": "Which branch?"}),
        ],
        Policy::shipped(),
    );
    h.tools
        .script("read_file", ExecutionOutcome::succeeded(json!({}), 1));
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    assert!(driver.owns(id));
    let first = futures_block(driver.step_once());
    assert!(
        matches!(first, Turn::Ran { task_id, outcome: StepOutcome::Continued, state: TaskState::Running } if task_id == id),
        "{first:?}"
    );
    assert!(driver.owns(id), "a task that still runs keeps its place");
    let second = futures_block(driver.step_once());
    assert!(
        matches!(
            &second,
            Turn::Ran {
                state: TaskState::WaitingUser {
                    wait_kind: WaitKind::Question
                },
                ..
            }
        ),
        "{second:?}"
    );
    assert!(!driver.owns(id), "a task that waits is let go");
    assert_eq!(futures_block(driver.step_once()), Turn::Idle);
    // The answer makes it running again, and hands it back.
    let answered = driver.handle(request(
        &h,
        Request::AnswerQuestion {
            task_id: id,
            answer: "main".into(),
        },
    ));
    assert!(answered.into_result().is_ok());
    assert!(driver.owns(id));
}

/// A request that holds the task (a cancel in progress, a grant that waits) keeps a step from
/// beginning: the driver asks again, and the task keeps its place.
#[test]
fn req_sched_002_a_task_held_by_a_request_is_deferred_and_keeps_its_place() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    let (cancelling, _) = driver.runtime().steps.begin_cancel(id).unwrap();
    assert_eq!(futures_block(driver.step_once()), Turn::Deferred(id));
    assert!(driver.owns(id));
    drop(cancelling);
    assert!(matches!(
        futures_block(driver.step_once()),
        Turn::Ran { .. }
    ));
}

/// A task a request moved is not stepped: the driver lets it go and runs nothing.
#[test]
fn req_sched_002_a_task_that_is_no_longer_running_is_let_go() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    driver
        .handle(request(&h, Request::CancelTask { task_id: id }))
        .into_result()
        .unwrap();
    assert_eq!(futures_block(driver.step_once()), Turn::Released(id));
    assert!(!driver.owns(id));
    assert_eq!(h.persistence.load_steps(id).unwrap().len(), 0);
    assert_eq!(futures_block(driver.step_once()), Turn::Idle);
}

/// A failure of a step is kept for the followers of the task, and the task is let go.
#[test]
fn req_sched_002_the_error_of_a_step_is_kept_for_the_task_s_follower() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    // A store that cannot be read ends the step with an error that is not the state's.
    h.persistence.fail_write("step_started");
    let turn = futures_block(driver.step_once());
    assert_eq!(turn, Turn::Failed(id), "{turn:?}");
    assert!(!driver.owns(id));
    let error = driver.failure(id).expect("the error is kept");
    assert_eq!(error.kind(), "internal");
}

/// Handoff 018b-8, item 1: **a step that fails answers every follower of its task.** Two followers
/// wait when the step fails, and both are answered, whichever reads first; a third that attaches
/// later is answered with the kept failure, and the task is not stepped again for it (a step
/// would fail the same way, and take the failure from the followers that wait). A decision that
/// hands the task over again ends the failure.
#[test]
fn req_sched_002_a_failed_step_answers_every_follower_waiting_or_attaching() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    assert!(driver.failure(id).is_none(), "nothing failed yet");
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(id));

    // Two followers that were waiting.
    let first = driver.failure(id).expect("the first follower is answered");
    let second = driver
        .failure(id)
        .expect("the second follower is answered too, not left waiting");
    assert_eq!(first, second);
    // A third attaches later: it does not step the task again, and is answered with the failure.
    driver.attach(id);
    assert!(
        !driver.owns(id),
        "attaching to a stalled task steps nothing"
    );
    assert_eq!(futures_block(driver.step_once()), Turn::Idle);
    assert_eq!(driver.failure(id), Some(first), "the kept failure");
    assert_eq!(h.state(id), TaskState::Running, "the store is not written");

    // A decision hands the task over: what the failure left is over, and the task is the driver's.
    driver.hand_over(id);
    assert!(driver.failure(id).is_none());
    assert!(driver.owns(id));
}

/// A follower of a `running` task that did not fail attaches as it always did: the driver takes the
/// task (a task made `running` by a process that is not this driver's).
#[test]
fn req_sched_002_a_follower_attaching_to_a_running_task_hands_it_to_the_driver() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = h.create_with(|r| {
        r.scope = ScopeSpec {
            root: "/home/u/other".into(),
            include: vec![],
        };
    });
    assert_eq!(h.state(id), TaskState::Running);
    assert!(!driver.owns(id));
    driver.attach(id);
    assert!(driver.owns(id));
}

/// A task whose step failed is `running` in the store with nothing to run it (handoff 018b-7): the
/// driver names it as stalled, so that a host that stops does not wait for a pause no step will
/// take, until something hands the task over again.
#[test]
fn req_sched_002_a_task_whose_step_failed_is_stalled_until_it_is_handed_over() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    assert!(driver.stalled_tasks().is_empty());
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(id));
    assert_eq!(h.state(id), TaskState::Running, "the store says running");
    let stalled = driver.stalled_tasks();
    assert_eq!(
        stalled.iter().map(|s| s.task_id).collect::<Vec<_>>(),
        vec![id]
    );
    assert_eq!(Some(stalled[0].error.clone()), driver.failure(id));
    assert!(!driver.owns(id));
    // Handed over again, it is the driver's again.
    driver.hand_over(id);
    assert!(driver.stalled_tasks().is_empty());
    assert!(driver.owns(id));
}

/// Handoff 018b-8, item 4 (why a stop that takes a stalled task for one to pause **ends in one order
/// and hangs in another**): a stop's request reaches a stalled task through `handle`, which hands the
/// task to the driver again, and the next step meets the stop's request at the **boundary**, which
/// the step checks after it has read the task and its profile and backend, and before it reads
/// the workspace or writes the start of a step. So the outcome depends on where the step fails:
/// - after the boundary (here the start of a step cannot be written): the step takes the pause at
///   the boundary and the task is paused, never reaching what failed;
/// - at the boundary (here the write of the pause itself fails, as a store that refuses every write
///   does), or before it: the step fails again, as it did, and the task stays `running` with the
///   pause requested for ever: a stop that waits for it waits up to LIM-O24.
///
/// The stop of the daemon does not depend on which: it leaves a stalled task out of what it asks
/// and what it waits for (`to_pause`, `still_to_wait_for`, tested in the daemon's server tests).
#[test]
fn req_sched_002_a_stop_that_asks_a_stalled_task_to_pause_ends_or_hangs_by_where_its_step_failed() {
    // After the boundary.
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(id));
    assert_eq!(driver.stalled_tasks().len(), 1);
    driver
        .handle(request(&h, Request::StopAtBoundary { task_id: id }))
        .into_result()
        .unwrap();
    assert!(driver.stalled_tasks().is_empty(), "the stop handed it over");
    // The first step takes the stop's request at the boundary (it ends `cancelled` and the task is
    // stepped again); the second takes the pause.
    let turn = futures_block(driver.step_once());
    assert!(
        matches!(
            turn,
            Turn::Ran {
                outcome: StepOutcome::Cancelled,
                ..
            }
        ),
        "the step ended at the boundary: {turn:?}"
    );
    let turn = futures_block(driver.step_once());
    assert!(
        matches!(
            turn,
            Turn::Ran {
                outcome: StepOutcome::Paused,
                ..
            }
        ),
        "{turn:?}"
    );
    assert_eq!(h.state(id), TaskState::Paused, "after the boundary: paused");

    // At the boundary.
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(id));
    driver
        .handle(request(&h, Request::StopAtBoundary { task_id: id }))
        .into_result()
        .unwrap();
    h.persistence.fail_write("task_transition");
    // The first step takes the stop's request (it ends `cancelled`, and the task is stepped again);
    // the second takes the pause, and its write fails.
    let turn = futures_block(driver.step_once());
    assert!(
        matches!(
            turn,
            Turn::Ran {
                outcome: StepOutcome::Cancelled,
                ..
            }
        ),
        "{turn:?}"
    );
    assert_eq!(
        futures_block(driver.step_once()),
        Turn::Failed(id),
        "at the boundary: the same failure"
    );
    assert_eq!(h.state(id), TaskState::Running, "and still running");
    assert_eq!(driver.stalled_tasks().len(), 1, "stalled again");
}

/// Handoff 018b-8, item 1, in the daemon's line: a resume that waited and was refused at its turn
/// leaves its refusal for the follower of the task, as a failed step does; **a new resume that
/// joins the line ends it** (it is a decision to start the task again), so that the follower of the
/// new wait is not answered with the old refusal.
/// (`mutation: a decision that joins the line leaves the refusal`)
#[test]
fn req_sched_001_a_resume_that_joins_the_line_ends_the_refusal_an_earlier_one_left() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let driver = Driver::with_line(Arc::clone(driver.runtime()));
    let far = |root: &str| ScopeSpec {
        root: root.into(),
        include: vec![],
    };
    let held = task_of(
        driver
            .handle(request(&h, create(true)))
            .into_result()
            .unwrap(),
    );
    // Another task runs, so that LIM-X1 is full for the resume of `held`.
    let ahead = h.create_with(|r| r.scope = far("/home/u/ahead"));
    // An extension is allowed only from a budget halt: the resume joins the line (its task can be
    // resumed), and is refused at its turn.
    let extended = Request::ResumeTask {
        task_id: held,
        extend: Some(Extension {
            steps: Some(50),
            deadline: None,
        }),
    };
    let reply = driver.handle(request(&h, extended)).into_result().unwrap();
    assert!(matches!(reply, Reply::Queued { .. }), "{reply:?}");
    h.runtime.cancel_task(&h.session, ahead).unwrap();
    assert_eq!(futures_block(driver.step_once()), Turn::Idle);
    assert!(driver.queued(held).is_none(), "its turn came");
    assert_eq!(h.state(held), TaskState::Created, "and it was refused");
    assert!(
        driver.failure(held).is_some(),
        "the refusal is kept for the follower of the task"
    );
    // The line is full again, and a resume that is allowed joins it: the old refusal is over.
    h.create_with(|r| r.scope = far("/home/u/ahead-again"));
    let resume = Request::ResumeTask {
        task_id: held,
        extend: None,
    };
    let reply = driver.handle(request(&h, resume)).into_result().unwrap();
    assert!(matches!(reply, Reply::Queued { .. }), "{reply:?}");
    assert!(driver.failure(held).is_none(), "the old refusal is over");
}

/// A task that no longer is `running` in the store is not named as stalled: a cancel ended it.
#[test]
fn req_sched_002_a_stalled_task_that_a_cancel_ended_is_no_longer_named() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create(false)))
            .into_result()
            .unwrap(),
    );
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(id));
    assert_eq!(driver.stalled_tasks().len(), 1);
    h.runtime.cancel_task(&h.session, id).unwrap();
    assert_eq!(h.state(id), TaskState::Cancelled);
    assert!(driver.stalled_tasks().is_empty(), "no longer `running`");
}

/// A creation at `root`, started (`hold` false) or held.
fn create_at(root: &str, hold: bool) -> Request {
    match create(hold) {
        Request::CreateTask(mut create) => {
            create.scope.root = root.into();
            Request::CreateTask(create)
        }
        other => other,
    }
}

/// Handoff 018b-11, item 1 (REQ-SCHED-001, LIM-X1), in the daemon's line: **a stalled task holds no
/// place.** It is `running` in the store, and LIM-X1 counts the tasks a step runs: a task created
/// after it starts, one resumed after that waits behind the task that runs and not behind the
/// stalled one, and the store still lists both as `running`.
/// (`mutation: the driver counts a stalled task again`; `mutation: resume_task counts a stalled task
/// again`)
#[test]
fn req_sched_001_a_stalled_task_holds_no_place_in_the_daemons_line() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let driver = Driver::with_line(Arc::clone(driver.runtime()));
    let stalled = task_of(
        driver
            .handle(request(&h, create_at("/home/u/a", false)))
            .into_result()
            .unwrap(),
    );
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(stalled));

    // A task created now starts: it is not queued behind the stalled one.
    let runs = task_of(
        driver
            .handle(request(&h, create_at("/home/u/b", false)))
            .into_result()
            .unwrap(),
    );
    assert_eq!(h.state(runs), TaskState::Running);
    assert!(driver.queued(runs).is_none());
    assert!(driver.owns(runs));
    // The store lists both as `running`; the runtime counts the one a step runs.
    assert_eq!(driver.runtime().running_in_store().unwrap().len(), 2);
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![runs]);
    // The stalled task is still named, with its failure.
    assert_eq!(driver.stalled_tasks().len(), 1);
    // A task resumed later waits behind the one that runs.
    let held = task_of(
        driver
            .handle(request(&h, create_at("/home/u/c", true)))
            .into_result()
            .unwrap(),
    );
    let resume = Request::ResumeTask {
        task_id: held,
        extend: None,
    };
    let Reply::Queued { line, .. } = driver.handle(request(&h, resume)).into_result().unwrap()
    else {
        panic!("not queued")
    };
    assert_eq!(
        line.behind, runs,
        "behind the task that runs, not the stalled one"
    );
}

/// Handoff 018b-11, item 1, without a line (embedded mode has none): the runtime's own check of
/// LIM-X1 does not count a task the driver gave up on, so a creation is not refused `conflict` for
/// it. (`mutation: resume_task counts a stalled task again`)
#[test]
fn req_sched_001_the_runtimes_own_check_does_not_count_a_stalled_task() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let stalled = task_of(
        driver
            .handle(request(&h, create_at("/home/u/a", false)))
            .into_result()
            .unwrap(),
    );
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(stalled));
    let reply = driver
        .handle(request(&h, create_at("/home/u/b", false)))
        .into_result()
        .expect("the creation is not refused for a task no step runs");
    assert!(matches!(reply, Reply::Task(task) if task.state == TaskState::Running));
    // A decision that hands the stalled task over again counts it again.
    driver.hand_over(stalled);
    assert_eq!(driver.runtime().running_tasks().unwrap().len(), 2);
}

/// Handoff 018b-11, item 2: **every task the start's recovery set running is driven, in order,** the
/// first taking the place and the others waiting in line behind it, as a resumed task does; the one
/// that waits starts when the one ahead leaves `running`, and is then handed to the driver, not
/// resumed (it is `running` already). A task that is not `running` is left alone.
/// (`mutation: the start drives no recovered task`; `mutation: the recovered tasks not set out of
/// LIM-X1 before the first is placed`; `mutation: a recovered task that waits is resumed in its
/// turn`)
#[test]
fn req_sched_001_a_start_drives_what_its_recovery_set_running_in_order() {
    let (driver, h) = driven(vec![], Policy::shipped());
    // Two tasks `running` in the store, as a crash leaves them when one had stalled.
    let first = task_of(
        driver
            .handle(request(&h, create_at("/home/u/a", false)))
            .into_result()
            .unwrap(),
    );
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(first));
    let second = task_of(
        driver
            .handle(request(&h, create_at("/home/u/b", false)))
            .into_result()
            .unwrap(),
    );
    let held = task_of(
        driver
            .handle(request(&h, create_at("/home/u/c", true)))
            .into_result()
            .unwrap(),
    );
    // The next start: a driver that knows of no stall, over a runtime that counts what the store says.
    let runtime = Arc::clone(driver.runtime());
    runtime.clear_stepless(first);
    let driver = Driver::with_line(Arc::clone(&runtime));
    assert_eq!(runtime.running_in_store().unwrap().len(), 2);

    driver.drive_recovered(&h.session, &[first, second, held]);
    assert!(driver.owns(first), "the first takes the place");
    assert!(!driver.owns(second), "the second waits");
    assert!(
        !driver.owns(held),
        "a task that is not running is left alone"
    );
    let waiting = driver.waiting();
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!((waiting[0].0, waiting[0].1.behind), (second, first));
    assert_eq!(runtime.running_tasks().unwrap(), vec![first]);
    assert!(driver.stalled_tasks().is_empty());

    // The one ahead leaves `running`: the next turn starts the one that waits.
    runtime.cancel_task(&h.session, first).unwrap();
    let _ = futures_block(driver.step_once());
    assert!(driver.queued(second).is_none(), "its turn came");
    assert!(driver.waiting().is_empty());
    assert_eq!(runtime.running_tasks().unwrap(), vec![second]);
    assert_eq!(h.state(second), TaskState::Running);
}

/// Two tasks `running` in the store that a start recovered and drives: (the driver, the harness,
/// the one that takes the place, the one that waits).
fn two_recovered() -> (Driver, Harness, TaskId, TaskId) {
    let (driver, h) = driven(vec![], Policy::shipped());
    let first = task_of(
        driver
            .handle(request(&h, create_at("/home/u/a", false)))
            .into_result()
            .unwrap(),
    );
    h.persistence.fail_write("step_started");
    assert_eq!(futures_block(driver.step_once()), Turn::Failed(first));
    let second = task_of(
        driver
            .handle(request(&h, create_at("/home/u/b", false)))
            .into_result()
            .unwrap(),
    );
    driver.runtime().clear_stepless(first);
    let driver = Driver::with_line(Arc::clone(driver.runtime()));
    driver.drive_recovered(&h.session, &[first, second]);
    assert!(driver.owns(first) && !driver.owns(second));
    (driver, h, first, second)
}

/// Handoff 018b-11, item 2: a task that waits to be driven and is no longer `running` when its
/// turn comes (something else ended it) is let go, not handed to the driver.
/// (`mutation: a task whose turn comes is handed over whatever its state`)
#[test]
fn req_sched_001_a_task_that_waited_to_be_driven_and_ended_meanwhile_is_let_go() {
    let (driver, h, first, second) = two_recovered();
    let runtime = Arc::clone(driver.runtime());
    runtime.cancel_task(&h.session, second).unwrap();
    runtime.cancel_task(&h.session, first).unwrap();
    let _ = futures_block(driver.step_once());
    assert!(!driver.owns(second), "it ended: nothing is driven");
    assert!(driver.waiting().is_empty());
    assert_eq!(h.state(second), TaskState::Cancelled);
}

/// Handoff 018b-12, item 1: **a task that waited to be driven is at its boundary when a stop comes**
/// (it is `running` in the store with no step in flight): the stop pauses it at once, `running` to
/// `paused`, and lists it among the paused tasks, so that a restart resumes it. It is out of the line,
/// and out of what LIM-X1 counts, as before. (`mutation: a stop leaves a task that waited to be driven
/// running in the store, as before`)
#[test]
fn req_sched_001_a_stop_pauses_a_task_that_waited_to_be_driven_and_lists_it() {
    let (driver, h, first, second) = two_recovered();
    let drained = driver.drain_waiting(&h.session);
    assert_eq!(drained.queued, Vec::<TaskId>::new());
    assert_eq!(drained.paused, vec![second]);
    assert_eq!(h.state(second), TaskState::Paused);
    assert!(driver.waiting().is_empty());
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![first]);
    assert!(!driver.owns(second));
    // It is `paused`, so the restart's resume is not refused, and it is not marked: it counts again
    // once resumed and set going.
    driver.runtime().cancel_task(&h.session, first).unwrap();
    let resumed = driver
        .handle(request(
            &h,
            Request::ResumeTask {
                task_id: second,
                extend: None,
            },
        ))
        .into_result()
        .unwrap();
    assert_eq!(task_of(resumed), second);
    assert!(driver.owns(second));
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![second]);
}

/// Handoff 018b-12, item 1: **a pause of a task that waits to be driven is taken at once**: the
/// reply says `paused`, the task is out of the line, and it holds no place (nothing runs it). A
/// follower does not take it out of its turn (the line hands it over), and a cancel ends its wait.
/// (`mutation: a pause leaves a task that waits to be driven in line, as before`; `mutation: a
/// follower takes a task that waits to be driven out of the line`)
#[test]
fn req_sched_001_a_pause_takes_a_task_that_waits_to_be_driven_at_its_boundary() {
    let (driver, h, first, second) = two_recovered();
    driver.attach(second);
    assert!(!driver.owns(second), "a follower does not hand it over");
    assert!(driver.queued(second).is_some());
    let reply = driver
        .handle(request(&h, Request::PauseTask { task_id: second }))
        .into_result()
        .unwrap();
    let Reply::Task(task) = reply else {
        panic!("not a task")
    };
    assert_eq!(task.state, TaskState::Paused, "paused at once");
    assert!(!task.pause_requested);
    assert_eq!(h.state(second), TaskState::Paused);
    assert!(driver.queued(second).is_none(), "out of the line");
    assert!(driver.waiting().is_empty());
    assert!(!driver.owns(second));
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![first]);
    // It is no longer marked as a task that no step runs: when the person resumes it, it counts.
    assert!(
        !driver
            .runtime()
            .stepless()
            .lock()
            .unwrap()
            .contains(&second),
        "a task paused out of the line stays marked"
    );
    // The line does not start it when the place is free: it is paused.
    driver.runtime().cancel_task(&h.session, first).unwrap();
    let _ = futures_block(driver.step_once());
    assert!(!driver.owns(second));
    assert_eq!(h.state(second), TaskState::Paused);

    // A cancel ends the wait of a task that waits to be driven.
    let (driver, h, _first, second) = two_recovered();
    driver
        .handle(request(&h, Request::CancelTask { task_id: second }))
        .into_result()
        .unwrap();
    assert!(driver.queued(second).is_none(), "a cancel ends the wait");
    assert!(driver.waiting().is_empty());
}

/// Handoff 018b-12, item 1: the stop's own request (`stop_at_boundary`) takes a task that waits to
/// be driven the same way, and is answered with the task as it is, `paused`.
#[test]
fn req_sched_001_a_stop_request_takes_a_task_that_waits_to_be_driven_at_its_boundary() {
    let (driver, h, _first, second) = two_recovered();
    let reply = driver
        .handle(request(&h, Request::StopAtBoundary { task_id: second }))
        .into_result()
        .unwrap();
    assert!(matches!(reply, Reply::Task(task) if task.state == TaskState::Paused));
    assert!(driver.queued(second).is_none());
    assert_eq!(h.state(second), TaskState::Paused);
}

/// Handoff 018b-11, item 2: with nothing recovered, nothing is driven.
#[test]
fn req_sched_001_a_start_with_nothing_recovered_drives_nothing() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let driver = Driver::with_line(Arc::clone(driver.runtime()));
    driver.drive_recovered(&h.session, &[]);
    assert!(driver.owned_tasks().is_empty());
    assert!(driver.waiting().is_empty());
    assert_eq!(futures_block(driver.step_once()), Turn::Idle);
}

/// A daemon's driver, a task that waits for the user (stepped once under `decisions`), and a task
/// that holds the place: `(driver, harness, the one that waits, the one that holds the place)`.
fn waiting_and_holder(decisions: Vec<Value>, policy: Policy) -> (Driver, Harness, TaskId, TaskId) {
    let (driver, h) = driven(decisions, policy);
    let driver = Driver::with_line(Arc::clone(driver.runtime()));
    let waiting = task_of(
        driver
            .handle(request(&h, create_at("/home/u/a", false)))
            .into_result()
            .unwrap(),
    );
    let ran = futures_block(driver.step_once());
    assert!(
        matches!(
            ran,
            Turn::Ran {
                state: TaskState::WaitingUser { .. },
                ..
            }
        ),
        "{ran:?}"
    );
    let holder = task_of(
        driver
            .handle(request(&h, create_at("/home/u/b", false)))
            .into_result()
            .unwrap(),
    );
    assert!(driver.owns(holder));
    (driver, h, waiting, holder)
}

/// What a decision that set a task running while another task holds the place leaves: the task is
/// `running` in the store, marked, an entry the line hands over in its turn; and when the place is
/// free it takes it.
fn assert_decided_waits(driver: &Driver, h: &Harness, waiting: TaskId, holder: TaskId) {
    assert_eq!(h.state(waiting), TaskState::Running, "recorded at once");
    assert_eq!(
        driver.runtime().running_tasks().unwrap(),
        vec![holder],
        "LIM-X1 counts the one a step runs"
    );
    assert!(!driver.owns(waiting), "no step runs it meanwhile");
    let line = driver.waiting();
    assert_eq!(line.len(), 1, "{line:?}");
    assert_eq!((line[0].0, line[0].1.behind), (waiting, holder));
    // The one that holds the place leaves `running`: the next turn hands the other over.
    driver.runtime().cancel_task(&h.session, holder).unwrap();
    let _ = futures_block(driver.step_once());
    assert!(driver.queued(waiting).is_none(), "its turn came");
    assert!(driver.owns(waiting));
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![waiting]);
}

/// Handoff 018b-12, item 2 (REQ-SCHED-001): **an answer waits for the place, as a resume does.** It
/// is recorded at once, the reply says the task is queued behind the one that holds the place, the
/// store has two tasks `running` but LIM-X1 counts one, and the answered task is handed over in its
/// turn. (`mutation: a decision hands the task over whatever holds the place`)
#[test]
fn req_sched_001_an_answer_waits_for_the_place_behind_the_task_that_holds_it() {
    let (driver, h, waiting, holder) = waiting_and_holder(
        vec![json!({"decision": "ask_user", "question": "Which branch?"})],
        Policy::shipped(),
    );
    let reply = driver
        .handle(request(
            &h,
            Request::AnswerQuestion {
                task_id: waiting,
                answer: "main".into(),
            },
        ))
        .into_result()
        .unwrap();
    let Reply::Queued { task, line } = reply else {
        panic!("not queued: {reply:?}")
    };
    assert_eq!((task.task_id, line.behind), (waiting, holder));
    assert_eq!(task.state, TaskState::Running);
    assert_eq!(driver.runtime().running_in_store().unwrap().len(), 2);
    assert_decided_waits(&driver, &h, waiting, holder);
}

/// Handoff 018b-12, item 2: an approval, a rejection that does not halt, and a revocation that
/// sets the task running wait for the place the same way.
/// (`mutation: a decision hands the task over whatever holds the place`)
#[test]
fn req_sched_001_an_approval_a_rejection_and_a_revocation_wait_for_the_place() {
    let write = || vec![act("write_file", "a")];
    // An approval.
    let (driver, h, waiting, holder) = waiting_and_holder(write(), approval_policy());
    let reply = driver
        .handle(request(
            &h,
            Request::ApproveAction {
                task_id: waiting,
                note: None,
                approval_id: None,
                plan_version: None,
            },
        ))
        .into_result()
        .unwrap();
    assert!(
        matches!(&reply, Reply::Queued { line, .. } if line.behind == holder),
        "{reply:?}"
    );
    assert_decided_waits(&driver, &h, waiting, holder);

    // A rejection that does not halt.
    let (driver, h, waiting, holder) = waiting_and_holder(write(), approval_policy());
    let reply = driver
        .handle(request(
            &h,
            Request::RejectAction {
                task_id: waiting,
                note: None,
                halt: Some(false),
                approval_id: None,
                plan_version: None,
            },
        ))
        .into_result()
        .unwrap();
    assert!(
        matches!(&reply, Reply::Queued { line, .. } if line.behind == holder),
        "{reply:?}"
    );
    assert_decided_waits(&driver, &h, waiting, holder);

    // A revocation of the grant the pending action used: the reply is the grant, and the task waits.
    let (driver, h, waiting, holder) = waiting_and_holder(write(), approval_policy());
    let grants = driver.runtime().get_task(waiting).unwrap().grants;
    let grant_id = grants
        .iter()
        .find(|g| matches!(g.kind(), GrantKind::Tool { name } if name == "write_file"))
        .unwrap()
        .grant_id;
    let reply = driver
        .handle(request(
            &h,
            Request::RevokeCapability {
                task_id: waiting,
                grant_id,
            },
        ))
        .into_result()
        .unwrap();
    assert!(matches!(reply, Reply::Grant(_)), "{reply:?}");
    assert_decided_waits(&driver, &h, waiting, holder);
}

/// Handoff 018b-12, item 2: **with the place free, nothing changes**: a decision hands the task over
/// at once, and the reply is the task.
#[test]
fn req_sched_001_a_decision_with_the_place_free_runs_at_once() {
    let (driver, h, waiting, holder) = waiting_and_holder(
        vec![json!({"decision": "ask_user", "question": "Which branch?"})],
        Policy::shipped(),
    );
    driver.runtime().cancel_task(&h.session, holder).unwrap();
    let reply = driver
        .handle(request(
            &h,
            Request::AnswerQuestion {
                task_id: waiting,
                answer: "main".into(),
            },
        ))
        .into_result()
        .unwrap();
    assert!(
        matches!(&reply, Reply::Task(task) if task.state == TaskState::Running),
        "{reply:?}"
    );
    assert!(driver.owns(waiting));
    assert!(driver.waiting().is_empty());
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![waiting]);
}

/// Handoff 018b-12, item 2 (and 018b-13, item 1): a decision that does not set the task running (a
/// rejection that halts, a refusal) leaves nothing marked: the task is not in line, counts nothing,
/// and is not marked as a task no step runs, whichever way the decision ended.
/// (`mutation: the clear_stepless in place_decided's !running branch removed`; `mutation: the
/// clear_stepless of a decision that is not done removed`)
#[test]
fn req_sched_001_a_decision_that_halts_the_task_leaves_it_out_of_the_line() {
    let marked =
        |driver: &Driver, task: TaskId| driver.runtime().stepless().lock().unwrap().contains(&task);
    let (driver, h, waiting, holder) =
        waiting_and_holder(vec![act("write_file", "a")], approval_policy());
    // A refused decision (the task waits for an approval, not for an answer) marks nothing.
    let refused = driver.handle(request(
        &h,
        Request::AnswerQuestion {
            task_id: waiting,
            answer: "x".into(),
        },
    ));
    assert!(refused.into_result().is_err());
    assert!(driver.waiting().is_empty());
    assert!(
        !marked(&driver, waiting),
        "a refused decision left the task marked"
    );
    assert!(matches!(h.state(waiting), TaskState::WaitingUser { .. }));
    let reply = driver
        .handle(request(
            &h,
            Request::RejectAction {
                task_id: waiting,
                note: None,
                halt: Some(true),
                approval_id: None,
                plan_version: None,
            },
        ))
        .into_result()
        .unwrap();
    assert!(matches!(reply, Reply::Task(task) if task.state != TaskState::Running));
    assert!(driver.waiting().is_empty());
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![holder]);
    assert!(
        !marked(&driver, waiting),
        "a decision that halted the task left it marked"
    );
    // A decision on a task that no longer waits is refused, and marks nothing either.
    let refused = driver.handle(request(
        &h,
        Request::AnswerQuestion {
            task_id: waiting,
            answer: "x".into(),
        },
    ));
    assert!(refused.into_result().is_err());
    assert!(driver.waiting().is_empty());
    assert!(!marked(&driver, waiting));
}

/// Handoff 018b-12, item 3: **what the start found `running` and left as it is holds no place.** No
/// step runs it and none will, so a task created after it starts, and the runtime's own check does
/// not count it. A task that is not `running` is not touched.
/// (`mutation: the task the start left as it is is not marked`)
#[test]
fn req_sched_001_a_task_the_start_left_as_it_is_holds_no_place() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let driver = Driver::with_line(Arc::clone(driver.runtime()));
    let left = task_of(
        driver
            .handle(request(&h, create_at("/home/u/a", false)))
            .into_result()
            .unwrap(),
    );
    let held = task_of(
        driver
            .handle(request(&h, create_at("/home/u/c", true)))
            .into_result()
            .unwrap(),
    );
    // The next start: a driver that knows of no task, over a store that says `left` is running.
    let driver = Driver::with_line(Arc::clone(driver.runtime()));
    driver.runtime().clear_stepless(left);
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![left]);
    driver.leave_as_is(&[left, held]);
    assert!(driver.runtime().running_tasks().unwrap().is_empty());
    assert_eq!(driver.runtime().running_in_store().unwrap(), vec![left]);
    let marked = driver.runtime().stepless();
    assert!(
        !marked.lock().unwrap().contains(&held),
        "a task that is not running is not marked"
    );
    // A task created now starts at once, and a resume is not refused for it.
    let runs = task_of(
        driver
            .handle(request(&h, create_at("/home/u/b", false)))
            .into_result()
            .unwrap(),
    );
    assert!(driver.queued(runs).is_none());
    assert!(driver.owns(runs));
    assert!(!driver.owns(left), "nothing drives it");
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![runs]);
    // The task that was `created` is not marked: it holds the place once it runs.
    driver.runtime().cancel_task(&h.session, runs).unwrap();
    driver
        .handle(request(
            &h,
            Request::ResumeTask {
                task_id: held,
                extend: None,
            },
        ))
        .into_result()
        .unwrap();
    assert_eq!(driver.runtime().running_tasks().unwrap(), vec![held]);
}

/// Handoff 018b-12, item 3: a runtime that holds another's set of the tasks no step runs counts what
/// that one counts (a daemon's probe builds a runtime of its own over the store): a task marked
/// later by the driver is out of both counts.
/// (`mutation: the probe's runtime counts the store`)
#[test]
fn req_sched_001_a_runtime_sharing_the_set_counts_what_the_other_counts() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let id = task_of(
        driver
            .handle(request(&h, create_at("/home/u/a", false)))
            .into_result()
            .unwrap(),
    );
    let other = Runtime::new(RuntimeDeps {
        persistence: h.persistence.clone(),
        backend: h.backend.clone(),
        backend_name: "default".to_owned(),
        workspaces: h.workspaces.clone(),
        policy: Policy::shipped(),
        ids: Arc::new(ScriptedIds::starting_at(900_000)),
        clock: h.clock.clone(),
        runtime_version: "0.1.0-test".into(),
        rules: PlatformRules::Posix,
        probe: crate::confine::Probe::unavailable("no backend in tests"),
        secrets: vec![],
        context_chars: crate::limits::LIM_C1_CONTEXT_CHARS,
        output_bytes: crate::limits::LIM_S4_OUTPUT_BYTES as usize,
    })
    .unwrap()
    .sharing_stepless(driver.runtime().stepless());
    assert_eq!(other.running_tasks().unwrap(), vec![id]);
    driver.runtime().mark_stepless(id);
    assert!(other.running_tasks().unwrap().is_empty());
    assert_eq!(other.running_in_store().unwrap(), vec![id]);
}

/// Handoff 018b-12, item 4: the `conflict` of LIM-X1 names the task that holds the place.
/// (`mutation: the conflict does not name the task`)
#[test]
fn req_sched_001_the_conflict_of_lim_x1_names_the_task_that_holds_the_place() {
    let (driver, h) = driven(vec![], Policy::shipped());
    let holder = task_of(
        driver
            .handle(request(&h, create_at("/home/u/a", false)))
            .into_result()
            .unwrap(),
    );
    let held = task_of(
        driver
            .handle(request(&h, create_at("/home/u/b", true)))
            .into_result()
            .unwrap(),
    );
    let refused = driver.handle(request(
        &h,
        Request::ResumeTask {
            task_id: held,
            extend: None,
        },
    ));
    let Err(RuntimeError::Conflict { detail, with }) = refused.into_result() else {
        panic!("not a conflict")
    };
    // The other task is the field `with` (RFC 019 decision 7), as the id the `--json` detail gives.
    assert_eq!(with, Some(holder));
    let error = RuntimeError::Conflict {
        detail: detail.clone(),
        with,
    };
    assert_eq!(
        error.detail(),
        Some(serde_json::json!({ "with": holder.to_string() })),
        "{error}"
    );
    assert_eq!(
        detail,
        format!(
            "task {holder} is running, and mimlys runs 1 at a time (LIM-X1): pause or cancel the running one (mimlys task pause {holder}), then resume this one"
        )
    );
}
