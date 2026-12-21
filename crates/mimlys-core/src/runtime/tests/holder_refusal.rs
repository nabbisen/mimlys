//! The refusal of a task on a scope another task holds names the holder, its state in words and
//! the ways on for that state (handoff 018f-6; REQ-TASK-012, external design §5.4). The kind is
//! said by the error, never by the words.

use super::*;

/// A second task on a scope inside the holder's, and the refusal's text.
fn refusal(h: &Harness) -> (String, RuntimeError) {
    let error = h
        .runtime
        .create_task(
            &h.session,
            CreateTask {
                scope: ScopeSpec {
                    root: "/home/u/project/sub".into(),
                    include: vec![],
                },
                ..create_request()
            },
        )
        .unwrap_err();
    (error.to_string(), error)
}

/// What every refusal says, whatever the holder's state: the task, a conflict, the scope, and the
/// way to end it.
fn common(h: &Harness, id: TaskId, text: &str, error: &RuntimeError) {
    assert_eq!(error.kind(), "conflict", "{text}");
    assert!(
        text.contains(&format!("task {id} is ")) && text.contains("holds an overlapping scope"),
        "{text}"
    );
    assert!(
        text.contains(&format!("`mimlys task cancel {id}`")),
        "any holder can be ended: {text}"
    );
    assert!(!text.contains('<'), "no placeholder: {text}");
    // The holder is `detail.with`, as a string, whatever its state (RFC 019 decision 7).
    assert_eq!(
        error.detail(),
        Some(serde_json::json!({ "with": id.to_string() })),
        "{text}"
    );
    assert_eq!(
        h.runtime.list_tasks().unwrap().len(),
        1,
        "nothing was created"
    );
}

/// A holder that runs: it is named as running, and the ways on are to let it finish or end it.
#[test]
fn req_task_012_a_running_holder_is_named_running() {
    let h = Harness::new(vec![]);
    let id = h.create();
    let (text, error) = refusal(&h);
    common(&h, id, &text, &error);
    assert!(
        text.contains(&format!("task {id} is running and holds")),
        "{text}"
    );
    assert!(text.contains("let it finish"), "{text}");
    assert!(
        !text.contains("task resume"),
        "a running task is not resumed: {text}"
    );
}

/// A holder that was paused (a run cut off): it is named paused, and `task resume` is the way on.
#[test]
fn req_task_012_a_paused_holder_is_named_paused_and_can_be_resumed() {
    let h = Harness::new(vec![]);
    let id = h.create();
    h.runtime.pause_task(&h.session, id).unwrap();
    assert_eq!(h.step(id).outcome, StepOutcome::Paused);
    let (text, error) = refusal(&h);
    common(&h, id, &text, &error);
    assert!(
        text.contains(&format!("task {id} is paused and holds")),
        "{text}"
    );
    assert!(
        text.contains(&format!("resume it with `mimlys task resume {id}`")),
        "{text}"
    );
}

/// A holder that waits for the person: it is named so, and `task show` says what to do.
#[test]
fn req_task_012_a_waiting_holder_is_named_waiting_for_you() {
    let h = Harness::with_policy(vec![act("write_file", "src/lib.rs")], approval_policy());
    let id = h.create();
    assert_eq!(h.step(id).outcome, StepOutcome::Waited);
    let (text, error) = refusal(&h);
    common(&h, id, &text, &error);
    assert!(
        text.contains(&format!("task {id} is waiting for you and holds")),
        "{text}"
    );
    assert!(
        text.contains(&format!("answer it as `mimlys task show {id}` says")),
        "{text}"
    );
    assert!(!text.contains("task resume"), "{text}");
}

/// A holder that the runtime halted: it is named halted, and `task show` says how it goes on.
#[test]
fn req_task_012_a_halted_holder_is_named_halted() {
    let h = Harness::new(vec![act("read_file", "a")]);
    let id = h.create();
    h.clock.advance_millis(LIM_T5_DEADLINE_MS + 1);
    assert!(matches!(h.step(id).state, TaskState::Halted { .. }));
    let (text, error) = refusal(&h);
    common(&h, id, &text, &error);
    assert!(
        text.contains(&format!("task {id} is halted and holds")),
        "{text}"
    );
    assert!(
        text.contains(&format!("resume it as `mimlys task show {id}` says")),
        "{text}"
    );
}

/// A holder that was created and not started (held): named so, and it can be started.
#[test]
fn req_task_012_a_held_task_is_named_not_started() {
    let h = Harness::new(vec![]);
    let id = h.create_with(|r| r.hold = true);
    let (text, error) = refusal(&h);
    common(&h, id, &text, &error);
    assert!(
        text.contains(&format!("task {id} is created and not started and holds")),
        "{text}"
    );
    assert!(
        text.contains(&format!("start it with `mimlys task resume {id}`")),
        "{text}"
    );
}

/// A holder whose state is a word of a newer release still holds the scope: the words say that
/// this version does not know the state, and still offer the way to end it. (The record of a newer
/// release is read by name: the names this release has are its own states.)
#[test]
fn req_task_012_a_holder_of_a_newer_state_is_named_as_unknown() {
    use super::super::control::holder_refusal;
    use super::super::loop_::HolderState;
    for (name, state) in [
        ("created", HolderState::Created),
        ("running", HolderState::Running),
        ("waiting_user", HolderState::Waiting),
        ("paused", HolderState::Paused),
        ("halted", HolderState::Halted),
        ("recovering", HolderState::Recovering),
        ("adrift", HolderState::Unknown),
    ] {
        assert_eq!(HolderState::of_name(Some(name)), state, "{name}");
    }
    assert_eq!(HolderState::of_name(None), HolderState::Unknown);
    let id = TaskId::new(&ScriptedIds::starting_at(1));
    let text = holder_refusal(id, HolderState::Unknown);
    assert!(
        text.contains("in a state this version of mimlys does not know"),
        "{text}"
    );
    assert!(
        text.contains(&format!("`mimlys task cancel {id}`")) && !text.contains('<'),
        "{text}"
    );
}

/// The fork case keeps its words: a halted source refuses a fork on the same scope and names both
/// ways on, `--scope` elsewhere and `task cancel` of the source first.
#[test]
fn req_task_004_a_halted_source_keeps_its_own_words() {
    let h = Harness::new(vec![act("read_file", "a")]);
    let id = h.create();
    h.clock.advance_millis(LIM_T5_DEADLINE_MS + 1);
    assert!(matches!(h.step(id).state, TaskState::Halted { .. }));
    let error = h
        .runtime
        .create_task(
            &h.session,
            CreateTask {
                from_task: Some(id),
                ..create_request()
            },
        )
        .unwrap_err();
    assert_eq!(error.kind(), "conflict");
    // The halted source is the task `with` names.
    assert_eq!(
        error.detail(),
        Some(serde_json::json!({ "with": id.to_string() }))
    );
    assert_eq!(
        error.to_string(),
        format!(
            "conflict: task {id} is halted and still holds this scope, so a fork of it cannot use the same scope; \
             fork with another --scope, or run `mimlys task cancel {id}` first"
        )
    );
}

/// A task that is over holds nothing: the same scope is free.
#[test]
fn req_task_012_a_cancelled_holder_is_not_a_holder() {
    let h = Harness::new(vec![]);
    let id = h.create();
    h.runtime.cancel_task(&h.session, id).unwrap();
    h.runtime
        .create_task(&h.session, create_request())
        .expect("the scope is free");
}
