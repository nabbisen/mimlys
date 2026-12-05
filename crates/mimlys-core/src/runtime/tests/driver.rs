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
    let h = Harness::with_policy(decisions, policy);
    let runtime = Runtime::new(RuntimeDeps {
        persistence: h.persistence.clone(),
        backend: h.backend.clone(),
        backend_name: "default".to_owned(),
        workspaces: h.workspaces.clone(),
        policy: Policy::shipped(),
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
