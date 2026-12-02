use super::*;
use mimlys_core::approval::{Rendered, RenderedLine};
use mimlys_core::clock::Instant;
use mimlys_core::hash::hash_bytes;
use mimlys_core::ids::{ActionId, ApprovalId, ScriptedIds, TaskId};

fn request(reason: Option<&str>) -> ApprovalRequest {
    let ids = ScriptedIds::default();
    ApprovalRequest::new(
        ApprovalId::new(&ids),
        TaskId::new(&ids),
        ActionId::new(&ids),
        hash_bytes(b"action"),
        hash_bytes(b"grants"),
        Rendered {
            lines: vec![
                RenderedLine {
                    label: "Tool".into(),
                    value: "delete_path".into(),
                },
                RenderedLine {
                    label: "Arguments".into(),
                    value: "path = \"build\"".into(),
                },
            ],
        },
        reason,
        Instant::from_unix_millis(0).unwrap(),
        None,
    )
}

fn terminal(input: &str) -> Terminal<Buffered<std::io::Cursor<Vec<u8>>>, Vec<u8>> {
    Terminal::new(
        std::io::Cursor::new(input.as_bytes().to_vec()),
        Vec::new(),
        true,
    )
}

/// REQ-CLI-002: the prompt shows the rendered request in the fixed template
/// and reads the four options; the model's reason is marked untrusted and quoted.
#[test]
fn req_cli_002_template_and_options() {
    let req = request(Some("remove stale \u{202e}outputs"));
    let text = approval_text(&req, Some(7), Some(OnReject::Continue));
    assert!(text.starts_with("Approval required · task "));
    assert!(text.contains("· step 7\n"));
    assert!(text.contains("Tool"));
    assert!(text.contains("delete_path"));
    assert!(text.contains("Model's stated reason (untrusted): \"remove stale"));
    assert!(
        !text.contains('\u{202e}'),
        "bidirectional controls never reach the terminal"
    );
    assert!(text.ends_with(&format!(
        "{}\n",
        messages::approval_options(Some(OnReject::Continue))
    )));

    let mut t = terminal("a\n");
    assert_eq!(
        t.approve(&req, None, Some(OnReject::Continue)),
        Decision::Approve
    );
    let mut t = terminal("x\nr\nnot that file\n");
    assert_eq!(
        t.approve(&req, None, Some(OnReject::Continue)),
        Decision::Reject {
            note: Some("not that file".into()),
            halt: None
        }
    );
    let mut t = terminal("h\n\n");
    assert_eq!(
        t.approve(&req, None, Some(OnReject::Continue)),
        Decision::Reject {
            note: None,
            halt: Some(true)
        }
    );
    let mut t = terminal("g\ntool write_file\n");
    assert_eq!(
        t.approve(&req, None, Some(OnReject::Continue)),
        Decision::Grant(GrantKind::Tool {
            name: "write_file".into()
        })
    );
    let mut t = terminal("");
    assert_eq!(
        t.approve(&req, None, Some(OnReject::Continue)),
        Decision::Leave
    );
}

/// The grant syntax of the prompt and the command line.
#[test]
fn grant_syntax() {
    assert_eq!(
        parse_grant("tool:read_file").unwrap(),
        GrantKind::Tool {
            name: "read_file".into()
        }
    );
    assert_eq!(
        parse_grant("host_tool cargo_test").unwrap(),
        GrantKind::HostTool {
            name: "cargo_test".into()
        }
    );
    // Reserved kinds and the gateway by name are refused with the reason (external design §9.1).
    assert_eq!(
        parse_grant("host_read /home/u/docs"),
        Err(crate::config::HOST_PATH_GRANTS_RESERVED)
    );
    assert_eq!(
        parse_grant("tool run_host_tool"),
        Err(mimlys_core::host_tool::RUN_HOST_TOOL_NOT_A_GRANT)
    );
    assert_eq!(
        parse_grant("network:example.com:8443").unwrap(),
        GrantKind::Network {
            domains: vec!["example.com".into()],
            ports: vec![8443]
        }
    );
    assert_eq!(
        parse_grant("network example.com").unwrap(),
        GrantKind::Network {
            domains: vec!["example.com".into()],
            ports: vec![]
        }
    );
    assert!(parse_grant("tool").is_err());
    assert!(parse_grant("magic wand").is_err());
}

/// REQ-APR-010: a question is quoted, and an empty answer is not accepted.
#[test]
fn req_apr_010_question_prompt() {
    let ids = ScriptedIds::default();
    let q = Question::ask(
        mimlys_core::ids::QuestionId::new(&ids),
        TaskId::new(&ids),
        mimlys_core::ids::StepId::new(&ids),
        "Which\nbranch?",
        Instant::from_unix_millis(0).unwrap(),
        None,
    );
    let text = question_text(&q);
    assert!(text.contains("\"Which\\nbranch?\""));
    let mut t = terminal("\nmain\n");
    assert_eq!(t.answer(&q), Some("main".into()));
}

/// A request that holds the arguments `to`, `subject` and a `body` of `body_chars` characters.
fn request_with_arguments(body_chars: usize) -> ApprovalRequest {
    use mimlys_core::approval::ArgumentView;
    let view = |name: &str, value: String| ArgumentView {
        name: name.into(),
        value,
        resolved: None,
    };
    request(None).with_arguments(vec![
        view("to", "\"ada@example.org\"".into()),
        view("subject", "\"Quarterly numbers\"".into()),
        view("body", format!("\"{}\"", "b".repeat(body_chars))),
    ])
}

/// REQ-APR-002: `v` prints every argument in full and the prompt asks again; the
/// decision that follows is the user's.
#[test]
fn req_apr_002_view_prints_every_argument_in_full_and_asks_again() {
    let req = request_with_arguments(5_800);
    let mut t = terminal("v\nv\na\n");
    assert_eq!(
        t.approve(&req, None, Some(OnReject::Continue)),
        Decision::Approve
    );
    let shown = String::from_utf8(t.output.clone()).unwrap();
    assert_eq!(
        shown.matches(messages::ARGUMENTS_IN_FULL).count(),
        2,
        "once for each `v`"
    );
    assert_eq!(
        shown.matches(&"b".repeat(5_800)).count(),
        2,
        "the whole body each time: {shown}"
    );
    assert!(shown.contains("  to = \"ada@example.org\"\n"), "{shown}");
    assert!(
        shown.contains("  subject = \"Quarterly numbers\"\n"),
        "{shown}"
    );
    assert_eq!(
        shown.matches(messages::PROMPT).count(),
        3,
        "the prompt is shown again after each view"
    );
    assert!(messages::approval_options(Some(OnReject::Continue)).contains("[v]iew"));
}

/// REQ-APR-002: a request with no arguments recorded says so; it never shows
/// "none" for an action that has some.
#[test]
fn req_apr_002_view_without_recorded_arguments_says_they_are_not_available() {
    let req = request(None);
    assert!(req.arguments.is_none());
    let text = arguments_in_full(&req);
    assert!(text.contains(messages::ARGUMENTS_NOT_AVAILABLE), "{text}");
}

/// A prompt over a queue that a stop can be put to, with nothing read.
fn queued() -> (
    Terminal<Queue, Vec<u8>>,
    StopHandle,
    std::sync::mpsc::Sender<Input>,
) {
    let queue = Queue::new();
    let stop = queue.stop_handle().expect("a queue can be stopped");
    let lines = queue.sender();
    (Terminal::with_lines(queue, Vec::new(), true), stop, lines)
}

fn question() -> Question {
    let ids = ScriptedIds::default();
    Question::ask(
        mimlys_core::ids::QuestionId::new(&ids),
        TaskId::new(&ids),
        mimlys_core::ids::StepId::new(&ids),
        "Which branch?",
        Instant::from_unix_millis(0).unwrap(),
        None,
    )
}

/// REQ-CLI-005: a stop ends the wait at an approval prompt and at a question
/// prompt, with nothing decided and nothing answered.
#[test]
fn req_cli_005_a_stop_ends_the_wait_for_a_decision_or_an_answer() {
    let (mut t, stop, _) = queued();
    stop.stop();
    assert_eq!(
        t.approve(&request(None), None, Some(OnReject::Continue)),
        Decision::Leave
    );
    let (mut t, stop, _) = queued();
    stop.stop();
    assert_eq!(t.answer(&question()), None);
}

/// REQ-CLI-005: a stop that comes while the prompt waits for the note of a
/// rejection, or for a grant, decides nothing: it is not a rejection without a note.
#[test]
fn req_cli_005_a_stop_during_a_rejection_or_a_grant_decides_nothing() {
    for typed in ["r", "h", "g"] {
        let (mut t, stop, lines) = queued();
        lines.send(Input::Line(typed.into())).unwrap();
        stop.stop();
        assert_eq!(
            t.approve(&request(None), None, Some(OnReject::Continue)),
            Decision::Leave,
            "{typed}"
        );
    }
}

/// REQ-CLI-005: once stopped, the prompt waits for nothing more; a line that
/// came before the stop is read.
#[test]
fn req_cli_005_a_stopped_prompt_waits_for_nothing_more() {
    let (mut t, stop, lines) = queued();
    lines.send(Input::Line("a".into())).unwrap();
    stop.stop();
    assert_eq!(
        t.approve(&request(None), None, Some(OnReject::Continue)),
        Decision::Approve
    );
    assert_eq!(
        t.approve(&request(None), None, Some(OnReject::Continue)),
        Decision::Leave
    );
    assert_eq!(
        t.approve(&request(None), None, Some(OnReject::Continue)),
        Decision::Leave,
        "and again"
    );
    assert_eq!(t.answer(&question()), None);
}

/// REQ-CLI-005: the wait is ended by a stop that comes from another thread,
/// whether it comes before the prompt waits or after: the prompt returns, with
/// no line ever put to it. (The test reads the state, the returned decision,
/// and waits for it with a bound far above anything the stop needs.)
#[test]
fn req_cli_005_a_stop_from_another_thread_ends_a_wait_that_nothing_else_ends() {
    let (mut t, stop, _lines) = queued();
    let (done, finished) = std::sync::mpsc::channel();
    let waiting = std::thread::spawn(move || {
        let decision = t.approve(&request(None), None, Some(OnReject::Continue));
        let _ = done.send(decision);
    });
    stop.stop();
    let decision = finished
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("the stop ended the wait");
    assert_eq!(decision, Decision::Leave);
    waiting.join().unwrap();
}

/// REQ-CLI-005: a prompt over a source that cannot be stopped has no handle,
/// so a channel that answers at once is never given one.
#[test]
fn req_cli_005_a_scripted_channel_has_no_stop_handle() {
    assert!(terminal("").stop_handle().is_none());
    let scripted = Scripted {
        decision: Decision::Approve,
        answer: String::new(),
    };
    assert!(scripted.stop_handle().is_none());
}

fn plan_of(steps: &[&str]) -> PlanVersion {
    let ids = ScriptedIds::default();
    PlanVersion {
        task_id: TaskId::new(&ids),
        version: 2,
        steps: steps.iter().map(|s| (*s).to_owned()).collect(),
        created_at: Instant::from_unix_millis(0).unwrap(),
    }
}

/// REQ-TASK-015: the plan is put to the user in the fixed template, as an approval is: every step
/// on a line of its own, sanitized and JSON-quoted (a newline or a bidirectional control in a
/// step starts no line and reorders none), then the options.
#[test]
fn req_task_015_the_plan_card_names_every_step_and_quotes_it() {
    let plan = plan_of(&["read a", "a\nfake: line \u{202e}drowssap", "c"]);
    let text = plan_card("t1", &plan, Some(OnReject::Continue));
    assert!(text.starts_with("Plan to approve · task t1 · version 2\n"));
    assert!(text.contains("  1. \"read a\"\n"));
    assert!(
        text.contains("  2. \"a\\nfake: line drowssap\"\n"),
        "{text}"
    );
    assert!(text.contains("  3. \"c\"\n"));
    assert!(!text.contains('\u{202e}'));
    assert_eq!(text.lines().count(), 1 + 3 + 1, "{text}");
    assert!(text.ends_with(&format!(
        "{}\n",
        messages::plan_options(Some(OnReject::Continue))
    )));
    assert!(!plan_text("t1", &plan).contains("[a]pprove"));
}

/// REQ-APR-007 (external design §10.1): the card says what `[r]eject` does for this task. Under
/// `continue` the model proposes again; under `halt` the profile's `on_reject` halts it. `[h]alt`
/// is the same under both. The plan's card says the same of its `[r]eject`.
#[test]
fn req_apr_007_the_card_says_what_reject_does_for_the_profile() {
    let req = request(None);
    let kept_going = approval_text(&req, None, Some(OnReject::Continue));
    let halting = approval_text(&req, None, Some(OnReject::Halt));
    assert!(
        kept_going.contains("[r]eject (the model proposes again)   [h]alt (reject and halt)"),
        "{kept_going}"
    );
    assert!(
        halting
            .contains("[r]eject (and halt: this profile's on_reject)   [h]alt (reject and halt)"),
        "{halting}"
    );
    assert!(!halting.contains("proposes again"), "{halting}");
    assert!(!kept_going.contains("on_reject"), "{kept_going}");
    let plan = plan_of(&["read a"]);
    let kept_going = plan_card("t1", &plan, Some(OnReject::Continue));
    let halting = plan_card("t1", &plan, Some(OnReject::Halt));
    assert!(
        kept_going.contains("[r]eject (and ask for another plan)   [h]alt (reject and halt)"),
        "{kept_going}"
    );
    assert!(
        halting
            .contains("[r]eject (and halt: this profile's on_reject)   [h]alt (reject and halt)"),
        "{halting}"
    );
}

/// REQ-APR-007 (external design §10.1): for a profile the configuration no longer has
/// (`on_reject` unknown, `None`) the card's `[r]eject` makes no claim: no parenthesis, on the
/// approval card and on the plan's. `[h]alt` is the same as under the other two.
#[test]
fn req_apr_007_the_card_for_an_unknown_profile_says_nothing_of_what_reject_does() {
    let approval = approval_text(&request(None), None, None);
    assert!(
        approval.contains("   [r]eject   [h]alt (reject and halt)   "),
        "{approval}"
    );
    assert!(!approval.contains("proposes again"), "{approval}");
    assert!(!approval.contains("on_reject"), "{approval}");
    let plan = plan_card("t1", &plan_of(&["read a"]), None);
    assert!(
        plan.contains("   [r]eject   [h]alt (reject and halt)   "),
        "{plan}"
    );
    assert!(!plan.contains("another plan"), "{plan}");
    assert!(!plan.contains("on_reject"), "{plan}");
}

/// REQ-APR-007: the card's `r` leaves the halt to the profile (`None`, as `mimlys reject` without
/// `--halt` sends), under either choice, and `h` halts (`Some(true)`) under either: the prompt's
/// answer does not depend on what the profile says, the runtime applies it. The plan's the same.
#[test]
fn req_apr_007_r_leaves_the_halt_to_the_profile_and_h_halts() {
    for on_reject in [Some(OnReject::Continue), Some(OnReject::Halt), None] {
        assert_eq!(
            terminal("r\nwhy\n").approve(&request(None), None, on_reject),
            Decision::Reject {
                note: Some("why".into()),
                halt: None
            },
            "{on_reject:?}"
        );
        assert_eq!(
            terminal("h\n\n").approve(&request(None), None, on_reject),
            Decision::Reject {
                note: None,
                halt: Some(true)
            },
            "{on_reject:?}"
        );
        let plan = plan_of(&["read a"]);
        assert_eq!(
            terminal("r\n\n").plan("t1", &plan, on_reject),
            PlanDecision::Reject {
                note: None,
                halt: None
            },
            "{on_reject:?}"
        );
        assert_eq!(
            terminal("h\n\n").plan("t1", &plan, on_reject),
            PlanDecision::Reject {
                note: None,
                halt: Some(true)
            },
            "{on_reject:?}"
        );
    }
}

/// REQ-TASK-015: the plan prompt reads its options: approve, approve with a note, reject with a
/// note, reject and halt, cancel; anything else is said and asked again; input that ends leaves
/// the task waiting; a note over the bound is refused and asked for again.
#[test]
fn req_task_015_the_plan_prompt_reads_its_options() {
    let plan = plan_of(&["read a"]);
    let decide = |input: &str| terminal(input).plan("t1", &plan, Some(OnReject::Continue));
    assert_eq!(decide("a\n"), PlanDecision::Approve { note: None });
    assert_eq!(
        decide("n\nonly src\n"),
        PlanDecision::Approve {
            note: Some("only src".into())
        }
    );
    assert_eq!(decide("n\n\n"), PlanDecision::Approve { note: None });
    assert_eq!(
        decide("x\nr\nsmaller\n"),
        PlanDecision::Reject {
            note: Some("smaller".into()),
            halt: None
        }
    );
    assert_eq!(
        decide("h\n\n"),
        PlanDecision::Reject {
            note: None,
            halt: Some(true)
        }
    );
    assert_eq!(decide("c\n"), PlanDecision::Cancel);
    assert_eq!(decide(""), PlanDecision::Leave);
    let long = "x".repeat(mimlys_core::limits::LIM_D2_REASON_CHARS + 1);
    let mut t = terminal(&format!("r\n{long}\na\n"));
    assert_eq!(
        t.plan("t1", &plan, Some(OnReject::Continue)),
        PlanDecision::Approve { note: None }
    );
    let shown = String::from_utf8(t.output.clone()).unwrap();
    assert!(shown.contains(&messages::note_too_long()), "{shown}");
    let mut t = terminal("x\na\n");
    t.plan("t1", &plan, Some(OnReject::Continue));
    let shown = String::from_utf8(t.output.clone()).unwrap();
    assert!(shown.contains(messages::PLAN_PROMPT_UNKNOWN), "{shown}");
}

/// REQ-TASK-015: a stop signal while the plan prompt waits leaves the task waiting (a note still
/// to be read is not a decision), as it does at an approval.
#[test]
fn req_task_015_a_stop_at_the_plan_prompt_leaves_the_task_waiting() {
    let (mut t, stop, lines) = queued();
    lines.send(Input::Line("n".into())).unwrap();
    stop.stop();
    assert_eq!(
        t.plan("t1", &plan_of(&["x"]), Some(OnReject::Continue)),
        PlanDecision::Leave
    );
}

/// The scripted channel decides a plan as it decides an approval.
#[test]
fn req_task_015_the_scripted_channel_decides_plans() {
    let plan = plan_of(&["x"]);
    let mut s = Scripted {
        decision: Decision::Approve,
        answer: String::new(),
    };
    assert_eq!(
        s.plan("t", &plan, Some(OnReject::Continue)),
        PlanDecision::Approve { note: None }
    );
    s.decision = Decision::Reject {
        note: Some("no".into()),
        halt: Some(true),
    };
    assert_eq!(
        s.plan("t", &plan, Some(OnReject::Continue)),
        PlanDecision::Reject {
            note: Some("no".into()),
            halt: Some(true)
        }
    );
    s.decision = Decision::Leave;
    assert_eq!(
        s.plan("t", &plan, Some(OnReject::Continue)),
        PlanDecision::Leave
    );
}
