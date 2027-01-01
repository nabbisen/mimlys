//! The links left out of a workspace are said to the model (RFC 022 decision 19; REQ-WS-005,
//! CLR-11): the context of its first step holds one runtime segment, `feedback kind="links_omitted"`,
//! with the runtime's sentence, the whole count and the paths the workspace's record names, until
//! the model has finished a step. The record is read at every step, so a restart before the first
//! step still gives it. A task whose workspace left no link out gets none.

use super::rejection_feedback::restarted;
use super::*;

const MARK: &str = "<<feedback kind=\"links_omitted\">>";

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

/// The whole text the model received in request `n`.
fn context(h: &Harness, n: usize) -> String {
    h.backend.requests()[n]
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The body of the segment in request `n`, when it has one.
fn segment(h: &Harness, n: usize) -> Option<Value> {
    let text = context(h, n);
    assert!(text.matches(MARK).count() <= 1, "once at most: {text}");
    text.split(MARK)
        .nth(1)
        .and_then(|rest| rest.split("<</feedback>>").next())
        .map(|body| serde_json::from_str(body.trim()).expect("the body is JSON"))
}

/// The first context says it, with the paths and the whole count and nothing of a target; the
/// second does not.
#[test]
fn req_ws_005_the_first_context_says_the_links_left_out_once() {
    let h = harness(3);
    h.workspaces
        .leave_out_links(2, &["config/shared", "data/cache"]);
    let id = h.create();
    h.step(id);
    h.step(id);
    let body = segment(&h, 0).expect("the first context holds the segment");
    assert_eq!(body["count"], 2, "{body}");
    assert_eq!(
        body["paths"],
        json!(["config/shared", "data/cache"]),
        "{body}"
    );
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|m| m.contains("point outside") && m.contains("not copied")),
        "{body}"
    );
    let mut keys: Vec<&String> = body.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["count", "message", "paths"],
        "a link's target is never said"
    );
    assert_eq!(segment(&h, 1), None, "not again: {}", context(&h, 1));
}

/// A task that was created and whose runtime started again before its first step still gets it:
/// the runtime reads the record, not what it remembers.
#[test]
fn req_ws_005_a_restart_before_the_first_step_still_gives_it() {
    let h = harness(2);
    h.workspaces.leave_out_links(1, &["shared"]);
    let id = h.create();
    let again = restarted(&h);
    futures_block(again.run_step(id)).unwrap();
    let body = segment(&h, 0).expect("the segment, from the record");
    assert_eq!(body["count"], 1);
    assert_eq!(body["paths"], json!(["shared"]));
    futures_block(again.run_step(id)).unwrap();
    assert_eq!(segment(&h, 1), None);
}

/// A record names at most twenty paths and holds the whole count; the segment says both.
#[test]
fn req_ws_005_more_than_twenty_links_name_twenty_and_count_all() {
    let h = harness(1);
    let names: Vec<String> = (0..20).map(|n| format!("l{n:02}")).collect();
    let named: Vec<&str> = names.iter().map(String::as_str).collect();
    h.workspaces.leave_out_links(25, &named);
    let id = h.create();
    h.step(id);
    let body = segment(&h, 0).expect("the segment");
    assert_eq!(body["count"], 25);
    assert_eq!(body["paths"].as_array().unwrap().len(), 20, "{body}");
}

/// A path is cleaned as text from the workspace is: a tag character is removed and nothing else.
#[test]
fn req_ws_005_a_path_with_a_tag_character_is_said_without_it() {
    let h = harness(1);
    h.workspaces
        .leave_out_links(1, &["da\u{E0041}ta/\u{200C}cache"]);
    let id = h.create();
    h.step(id);
    let body = segment(&h, 0).expect("the segment");
    assert_eq!(body["paths"], json!(["data/\u{200C}cache"]), "{body}");
}

/// A path is redacted as an observation's text is.
#[test]
fn req_ws_005_a_path_is_redacted_like_an_observations_text() {
    let h = Harness::with_context(
        vec![act("read_file", "f0")],
        Policy::shipped(),
        vec![("TOKEN".to_owned(), "s3cr3t-value".to_owned())],
        crate::limits::LIM_C1_CONTEXT_CHARS,
    );
    h.tools.script(
        "read_file",
        ExecutionOutcome::succeeded(json!({"content": "x"}), 1),
    );
    h.workspaces.leave_out_links(1, &["keys/s3cr3t-value"]);
    let id = h.create();
    h.step(id);
    let text = context(&h, 0);
    assert!(!text.contains("s3cr3t-value"), "{text}");
    assert!(text.contains("keys/[redacted:TOKEN]"), "{text}");
}

/// A workspace that left no link out gives no segment, in any step.
#[test]
fn req_ws_005_a_workspace_with_no_link_left_out_gives_no_segment() {
    let h = harness(2);
    let id = h.create();
    h.step(id);
    h.step(id);
    assert_eq!(segment(&h, 0), None);
    assert_eq!(segment(&h, 1), None);
}
