//! A task keeps the profile it was made under, and the configuration may no longer have it
//! (REQ-APR-007; external design §10.1; handoff 018b-7). Every decision that would set such a task
//! running is refused before anything is recorded, and a step that reads the profile all the same
//! halts the task `policy`, naming it. The configuration is edited by a second runtime over the
//! same stores whose policy has no `scribe`, as a restarted process builds it.

use super::*;
use crate::api::{Envelope, Outcome, Request};
use crate::driver::{Driver, Turn};
use crate::ids::RequestId;
use crate::task::HaltDetail;

const PROFILE: &str = "scribe";

/// The shipped policy with one profile of its own, which asks for approval of `write_file`.
fn with_scribe() -> Policy {
    let mut policy = approval_policy();
    let mut scribe = policy.profiles["workspace"].clone();
    scribe.name = PROFILE.into();
    policy.profiles.insert(PROFILE.into(), scribe);
    policy
}

/// A runtime over the same stores whose configuration does not have `scribe`.
fn without_scribe(h: &Harness) -> Runtime {
    Runtime::new(RuntimeDeps {
        persistence: h.persistence.clone(),
        backend: h.backend.clone(),
        backend_name: "default".to_owned(),
        workspaces: h.workspaces.clone(),
        policy: approval_policy(),
        ids: Arc::new(ScriptedIds::starting_at(1_000_000)),
        clock: h.clock.clone(),
        runtime_version: "0.1.0-test".into(),
        rules: PlatformRules::Posix,
        probe: crate::confine::Probe::unavailable("no backend in tests"),
        secrets: vec![],
        context_chars: crate::limits::LIM_C1_CONTEXT_CHARS,
        output_bytes: crate::limits::LIM_S4_OUTPUT_BYTES as usize,
    })
    .unwrap()
}

fn scope_of(n: u32) -> ScopeSpec {
    ScopeSpec {
        root: format!("/home/u/project{n}"),
        include: vec![],
    }
}

/// A task under `scribe` on its own scope.
fn made(h: &Harness, n: u32, edit: impl FnOnce(&mut CreateTask)) -> TaskId {
    h.create_with(|r| {
        r.profile = Some(PROFILE.into());
        r.scope = scope_of(n);
        edit(r);
    })
}

/// The refusal: `invalid_request`, with today's words, naming the profile.
fn refusal(error: RuntimeError) {
    let RuntimeError::InvalidRequest { detail } = error else {
        panic!("{error:?}")
    };
    assert_eq!(detail, "profile scribe is not in the policy");
}

fn waiting(kind: WaitKind) -> TaskState {
    TaskState::WaitingUser { wait_kind: kind }
}

/// The start check: `approve` of an action and of a plan, `answer` and `resume` are refused with
/// the profile named, and nothing is recorded: the same state, no event, the approval, the plan and
/// the question still pending, nothing sent. The profile back, each goes through.
#[test]
fn req_apr_007_every_decision_that_sets_a_task_running_is_refused_for_a_profile_that_is_gone() {
    let h = Harness::with_policy(
        vec![
            act("write_file", "a"),
            json!({"decision": "ask_user", "question": "Which?"}),
            json!({"decision": "plan", "steps": ["read a"]}),
        ],
        with_scribe(),
    );
    let held = made(&h, 1, |r| r.hold = true);
    let approval = made(&h, 2, |_| {});
    assert_eq!(h.step(approval).outcome, StepOutcome::Waited);
    let question = made(&h, 3, |_| {});
    assert_eq!(h.step(question).outcome, StepOutcome::Waited);
    let plan = made(&h, 4, |r| r.plan_first = true);
    assert_eq!(h.step(plan).outcome, StepOutcome::Waited);
    assert_eq!(h.state(plan), waiting(WaitKind::Plan));
    let sent = h.backend.requests().len();

    let gone = without_scribe(&h);
    let events = h.persistence.events().len();
    refusal(
        gone.approve_action(&h.session, approval, None, Answering::default())
            .unwrap_err(),
    );
    refusal(
        gone.approve_action(&h.session, plan, None, Answering::default())
            .unwrap_err(),
    );
    refusal(
        gone.answer_question(&h.session, question, "main")
            .unwrap_err(),
    );
    refusal(gone.resume_task(&h.session, held, None).unwrap_err());
    // A rejection that does not halt, as it was (handoff 018b-6), and one that halts too.
    refusal(
        gone.reject_action(
            &h.session,
            approval,
            None,
            Some(false),
            Answering::default(),
        )
        .unwrap_err(),
    );
    refusal(
        gone.reject_action(&h.session, approval, None, Some(true), Answering::default())
            .unwrap_err(),
    );

    assert_eq!(h.state(held), TaskState::Created);
    assert_eq!(h.state(approval), waiting(WaitKind::Approval));
    assert_eq!(h.state(question), waiting(WaitKind::Question));
    assert_eq!(h.state(plan), waiting(WaitKind::Plan));
    assert_eq!(h.persistence.events().len(), events, "nothing is recorded");
    assert_eq!(h.backend.requests().len(), sent, "nothing is sent");
    let view = h.runtime.get_task(approval).unwrap();
    assert_eq!(
        view.pending_approval.map(|a| a.status),
        Some(ApprovalStatus::Pending)
    );
    assert!(
        h.runtime
            .get_task(question)
            .unwrap()
            .pending_question
            .is_some()
    );
    assert!(h.runtime.get_task(plan).unwrap().plan.is_some());

    // The profile is back: each goes through, and its task runs.
    h.runtime
        .approve_action(&h.session, approval, None, Answering::default())
        .unwrap();
    assert_eq!(h.state(approval), TaskState::Running);
    h.runtime
        .answer_question(&h.session, question, "main")
        .unwrap();
    assert_eq!(h.state(question), TaskState::Running);
    h.runtime
        .approve_action(&h.session, plan, None, Answering::default())
        .unwrap();
    assert_eq!(h.state(plan), TaskState::Running);
    // (Few tasks run at once: the held one is resumed after the others are cancelled.)
    for id in [approval, question, plan] {
        h.runtime.cancel_task(&h.session, id).unwrap();
    }
    h.runtime.resume_task(&h.session, held, None).unwrap();
    assert_eq!(h.state(held), TaskState::Running);
}

/// The defence: a step of a task `running` whose profile the configuration does not have halts it
/// `policy`, naming the profile, in the task and in its state change, and sends nothing; it is not
/// left `running`. With the profile back, `resume` goes on.
#[test]
fn req_apr_007_a_step_that_cannot_read_the_profile_halts_the_task_policy_naming_it() {
    let h = Harness::with_policy(vec![act("read_file", "a")], with_scribe());
    let id = made(&h, 1, |_| {});
    assert_eq!(h.state(id), TaskState::Running);
    let gone = without_scribe(&h);

    let result = futures_block(gone.run_step(id)).unwrap();
    assert_eq!(result.outcome, StepOutcome::Halted);
    let halted = TaskState::Halted {
        halt_reason: HaltReason::Policy,
        halt_detail: Some(HaltDetail::ProfileNotInPolicy {
            profile: PROFILE.into(),
        }),
    };
    assert_eq!(result.state, halted);
    assert_eq!(h.state(id), halted, "recorded, not left running");
    assert!(h.backend.requests().is_empty(), "nothing was sent");
    assert!(h.persistence.load_steps(id).unwrap().is_empty());
    // The state change says it too, and a script reads the rule.
    let changed: Vec<_> = h
        .persistence
        .events()
        .into_iter()
        .filter(|e| e.task_id == Some(id))
        .filter_map(|e| match e.event {
            crate::event::Event::TaskStateChanged {
                reason: Some(reason),
                halt_detail,
                ..
            } => Some((reason, halt_detail)),
            _ => None,
        })
        .collect();
    assert_eq!(
        changed,
        [(
            HaltReason::Policy,
            Some(HaltDetail::ProfileNotInPolicy {
                profile: PROFILE.into()
            })
        )]
    );
    let json = serde_json::to_value(h.runtime.get_task(id).unwrap().task).unwrap();
    assert_eq!(json["halt_reason"], "policy");
    assert_eq!(
        json["halt_detail"],
        json!({"rule": "profile_not_in_policy", "profile": "scribe"})
    );

    // Resumed while the profile is gone: refused, the task stays halted.
    refusal(gone.resume_task(&h.session, id, None).unwrap_err());
    assert_eq!(h.state(id), halted);
    // The profile back: it runs.
    h.runtime.resume_task(&h.session, id, None).unwrap();
    assert_eq!(h.step(id).outcome, StepOutcome::Continued);
    assert_eq!(h.backend.requests().len(), 1);
}

/// What the driver does with such a task: the step halts it, so the driver lets it go with its state
/// `halted` (a turn that ran), never as a step that failed with the task left `running` and its
/// follower waiting; and a request that would set such a task running is answered `invalid_request`,
/// the task not handed over.
#[test]
fn req_sched_002_the_driver_lets_go_of_a_task_halted_for_its_profile_and_refuses_the_decision() {
    let h = Harness::with_policy(vec![act("write_file", "a")], with_scribe());
    let id = made(&h, 1, |_| {});
    let driver = Driver::new(Arc::new(without_scribe(&h)));
    driver.hand_over(id);
    let Turn::Ran { outcome, state, .. } = futures_block(driver.step_once()) else {
        panic!("the step is a turn that ran, not one that failed")
    };
    assert_eq!(outcome, StepOutcome::Halted);
    assert!(matches!(state, TaskState::Halted { .. }), "{state:?}");
    assert!(driver.failure(id).is_none(), "no step failed");
    assert!(!driver.owns(id));
    assert!(matches!(h.state(id), TaskState::Halted { .. }));

    // A task that waits at its approval: the approval is answered, and the task is not handed over.
    let waiting_id = made(&h, 2, |_| {});
    assert_eq!(h.step(waiting_id).outcome, StepOutcome::Waited);
    let response = driver.handle(Envelope {
        request_id: RequestId::new(&crate::ids::SystemIds),
        session: h.session.clone(),
        request: Request::ApproveAction {
            task_id: waiting_id,
            note: None,
            approval_id: None,
            plan_version: None,
        },
    });
    let Outcome::Failed(error) = response.outcome else {
        panic!("not refused: {:?}", response.outcome)
    };
    refusal(error);
    assert!(!driver.owns(waiting_id));
    assert_eq!(h.state(waiting_id), waiting(WaitKind::Approval));
}

/// The daemon's line: a resume that LIM-X1 would make wait is refused at once when the start check
/// refuses it, and does not join the line to be refused at its turn.
#[test]
fn req_sched_001_a_resume_the_start_check_refuses_does_not_join_the_line() {
    let h = Harness::with_policy(vec![act("read_file", "a")], with_scribe());
    let held = made(&h, 1, |r| r.hold = true);
    let driver = Driver::with_line(Arc::new(without_scribe(&h)));
    // Another task runs, so that LIM-X1 is full for the one resumed.
    let other = h.create_with(|r| r.scope = scope_of(2));
    assert_eq!(h.state(other), TaskState::Running);

    let response = driver.handle(Envelope {
        request_id: RequestId::new(&crate::ids::SystemIds),
        session: h.session.clone(),
        request: Request::ResumeTask {
            task_id: held,
            extend: None,
        },
    });
    let Outcome::Failed(error) = response.outcome else {
        panic!("not refused: {:?}", response.outcome)
    };
    refusal(error);
    assert!(driver.waiting().is_empty(), "it did not join the line");
    assert_eq!(h.state(held), TaskState::Created);
}
