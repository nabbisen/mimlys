//! The approval prompt names what it showed (REQ-APR-007; RFC 019 Amendment 1; external design
//! §10.4), against a daemon. A request is asked again by **another client** only where two clients
//! share a runtime, and that is a daemon: an embedded command holds the store, so no second command
//! can grant. Each test starts a daemon of its own (the suites named `daemon_` start their own and
//! have no other beside it: `common::served`), runs `mimlys run` on a pseudo-terminal (Unix), lets
//! another client act, and types the key when that client's request has been answered: a state of
//! the task, never a time. The flags are in `decision_names.rs`.
//!
//! Unix only: the prompt is read on a pseudo-terminal (`common::pty::Terminal`, which is Unix's
//! `openpty`); on Windows the file is empty, and no skip is recorded. (Handoff 020b, part 2: the
//! reason is written here; the `cfg` stays.)
#![cfg(unix)]

use serde_json::Value;

mod common;
use common::decisions::{Env, complete, plan, write_file};

use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

/// A daemon of its own, which the environment stops at its end.
struct Served(Env);

impl Served {
    fn new(script: &[Value]) -> Self {
        let env = Env::new(script);
        let (code, stdout, stderr) = env.run(&["daemon", "start"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        Self(env)
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.run(&["daemon", "stop"]);
    }
}

/// A `mimlys` on a pseudo-terminal, as a person runs it.
struct Person {
    terminal: common::pty::Terminal,
    child: std::process::Child,
    err: PathBuf,
}

impl Drop for Person {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Person {
    fn at(env: &Env, args: &[&str]) -> Self {
        let terminal = common::pty::Terminal::open();
        let err = env.dir.path().join("person.err");
        let mut command = env.command(args);
        command
            .stdin(Stdio::from(terminal.slave.try_clone().unwrap()))
            .stdout(Stdio::from(terminal.slave.try_clone().unwrap()))
            .stderr(Stdio::from(std::fs::File::create(&err).unwrap()));
        let child = command.spawn().expect("the command starts");
        Self {
            terminal,
            child,
            err,
        }
    }

    fn said(&self) -> String {
        self.terminal.text().replace('\r', "")
    }

    /// Waits until `text` has been shown `times` times: a state of the screen, never a time.
    fn wait_for(&mut self, text: &str, times: usize) {
        let until = Instant::now() + Duration::from_secs(120);
        while self.said().matches(text).count() < times {
            assert!(
                Instant::now() < until && self.child.try_wait().unwrap().is_none(),
                "`{text}` (x{times}) was not shown:\n{}\n{}",
                self.said(),
                std::fs::read_to_string(&self.err).unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn type_line(&self, line: &str) {
        self.terminal.type_line(line);
    }

    /// The exit code, once it ends.
    fn ends(&mut self) -> i32 {
        let until = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                // What the child wrote last is still on its way from the terminal.
                std::thread::sleep(Duration::from_millis(300));
                return status.code().unwrap_or(-1);
            }
            assert!(
                Instant::now() < until,
                "the command did not end:\n{}\n{}",
                self.said(),
                std::fs::read_to_string(&self.err).unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

const CARD: &str = "[a]pprove";
const ASKED_AGAIN: &str = "the request was asked again: here it is as it stands now";
const REPLACED: &str = "the plan was replaced: here is the new one";
const KEY_REQUEST: &str = "your key decided nothing: that request is no longer pending";
const KEY_PLAN: &str = "your key decided nothing: that plan is no longer pending";

/// The task's id, once the card is shown.
fn task_of(env: &Env) -> String {
    let (_, tasks) = env.json(&["task", "list"]);
    tasks[0]["task_id"].as_str().unwrap().to_owned()
}

/// REQ-APR-007 (external design §10.4): the card is shown; another client grants, so the
/// request is asked again under a new id; the key is typed. The decision names the request the
/// card showed, so it is refused and decides nothing; the prompt says one line, shows the
/// request as it stands now, and its next key decides the new one: one `approval.decided`,
/// of the new request, and the old one is `approval.invalidated`.
///
/// Mutations: the follower sends `None`, so the first key approves the request it never saw;
/// the refusal path shows the old card again instead of reading the task.
#[test]
fn req_apr_007_a_key_at_a_card_that_was_asked_again_decides_nothing_and_shows_the_new_card() {
    let served = Served::new(&[write_file(), complete()]);
    let env = &served.0;
    let scope = env.scope();
    let mut person = Person::at(
        env,
        &["run", "write it", "--scope", scope.to_str().unwrap()],
    );
    person.wait_for(CARD, 1);
    let id = task_of(env);
    let old = env.pending_approval(&id);
    let new = env.ask_again(&id);
    // The other client's request is answered: the key is typed after it.
    person.type_line("a");
    person.wait_for(ASKED_AGAIN, 1);
    person.wait_for(CARD, 2);
    assert_eq!(
        env.pending_approval(&id),
        new,
        "the first key decided nothing"
    );
    assert_eq!(env.view(&id)["task"]["state"], "waiting_user");
    assert_eq!(
        env.event_names(&id)
            .iter()
            .filter(|n| *n == "approval.decided")
            .count(),
        0,
        "{:?}\n{}",
        env.event_names(&id),
        person.said()
    );
    person.type_line("a");
    assert_eq!(person.ends(), 0, "{}", person.said());
    let said = person.said();
    assert_eq!(said.matches(ASKED_AGAIN).count(), 1, "{said}");
    let (_, events) = env.json(&["events", &id]);
    let decided: Vec<&Value> = events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["record"]["event"] == "approval.decided")
        .collect();
    assert_eq!(decided.len(), 1, "{events}");
    assert_eq!(
        decided[0]["record"]["approval_id"],
        new.as_str(),
        "{}",
        decided[0]
    );
    assert!(
        events
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["record"]["event"] == "approval.invalidated"
                && e["record"]["approval_id"] == old.as_str()),
        "{events}"
    );
    assert_eq!(env.view(&id)["task"]["state"], "completed");
}

/// REQ-APR-007 (019h-2, item 2): another place decides the request while its card is shown. The key
/// is refused; one line says that the key decided nothing and that the request is no longer
/// pending, once, before the task is followed to its end; no line says the request was asked again,
/// or claims a decision, or says who decided. The decision on record is the other client's, once.
///
/// Mutations: the follower reports the refusal as an error (it ends 1 with `error (state)`); the
/// line removed.
#[test]
fn req_apr_007_a_key_at_a_card_decided_elsewhere_is_refused_and_the_task_is_followed() {
    let served = Served::new(&[write_file(), complete()]);
    let env = &served.0;
    let scope = env.scope();
    let mut person = Person::at(
        env,
        &["run", "write it", "--scope", scope.to_str().unwrap()],
    );
    person.wait_for(CARD, 1);
    let id = task_of(env);
    let (code, stdout, stderr) = env.run(&["approve", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    person.type_line("a");
    assert_eq!(person.ends(), 0, "{}", person.said());
    let said = person.said();
    // The one decision the screen shows is the other client's, as the event that records it.
    for line in [ASKED_AGAIN, REPLACED, KEY_PLAN, "error (", "your decision"] {
        assert!(!said.contains(line), "`{line}` in:\n{said}");
    }
    assert_eq!(said.matches(KEY_REQUEST).count(), 1, "{said}");
    // Before anything else: before the events that follow the key.
    let at = said.find(KEY_REQUEST).unwrap();
    assert!(said[at..].contains("approval.decided"), "{said}");
    assert!(
        said[at..].find("approval.decided") > Some(KEY_REQUEST.len()),
        "{said}"
    );
    assert_eq!(said.matches("approval.decided").count(), 1, "{said}");
    assert_eq!(said.matches(CARD).count(), 1, "{said}");
    assert_eq!(
        env.event_names(&id)
            .iter()
            .filter(|n| *n == "approval.decided")
            .count(),
        1,
        "{:?}",
        env.event_names(&id)
    );
    assert_eq!(env.view(&id)["task"]["state"], "completed");
}

/// REQ-APR-007, the plan gate: a plan-first task, the plan's card, and a rejection from another
/// client: the model plans again. The key, for the plan the card showed, is refused; the line
/// says the plan was replaced; the new version is shown, and the next key approves it.
///
/// Mutations: the follower sends `None`; the refusal path shows the old card again.
#[test]
fn req_apr_007_a_key_at_a_plan_that_was_replaced_decides_nothing_and_shows_the_new_plan() {
    let served = Served::new(&[
        plan(&["write the notes"]),
        plan(&["write the notes, then check them"]),
        complete(),
    ]);
    let env = &served.0;
    let scope = env.scope();
    let mut person = Person::at(
        env,
        &[
            "run",
            "write it",
            "--plan-first",
            "--scope",
            scope.to_str().unwrap(),
        ],
    );
    person.wait_for("Plan to approve", 1);
    let id = task_of(env);
    // Another client rejects version 1; the model plans again and version 2 waits.
    let (code, stdout, stderr) = env.run(&["reject", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert_eq!(
        env.view(&id)["task"]["pending"]["version"],
        2,
        "{}",
        env.view(&id)
    );
    person.type_line("a");
    person.wait_for(REPLACED, 1);
    person.wait_for("version 2", 1);
    assert_eq!(env.view(&id)["task"]["state"], "waiting_user");
    assert!(
        env.view(&id)["task"].get("plan_approved").is_none(),
        "the first key approved nothing"
    );
    person.type_line("a");
    assert_eq!(person.ends(), 0, "{}", person.said());
    assert_eq!(env.view(&id)["task"]["plan_approved"], 2);
    assert_eq!(
        person.said().matches(REPLACED).count(),
        1,
        "{}",
        person.said()
    );
}

/// REQ-APR-007: a grant chosen at the card (`[g]`) is not a decision and names nothing: it is
/// sent as it was, the request is asked again, and the card shown after it carries no line of
/// refusal; its key decides.
///
/// Mutation: the grant names the request, or the refusal line is said after every card.
#[test]
fn req_apr_007_a_grant_at_the_card_names_nothing_and_says_no_refusal() {
    let served = Served::new(&[write_file(), complete()]);
    let env = &served.0;
    let scope = env.scope();
    let mut person = Person::at(
        env,
        &["run", "write it", "--scope", scope.to_str().unwrap()],
    );
    person.wait_for(CARD, 1);
    let id = task_of(env);
    let old = env.pending_approval(&id);
    person.type_line("g");
    person.wait_for("Grant", 1);
    person.type_line("tool read_file");
    person.wait_for(CARD, 2);
    assert_ne!(
        env.pending_approval(&id),
        old,
        "the grant asked the request again"
    );
    person.type_line("a");
    assert_eq!(person.ends(), 0, "{}", person.said());
    let said = person.said();
    assert!(said.contains("issued"), "{said}");
    assert!(!said.contains(ASKED_AGAIN), "{said}");
    assert_eq!(env.view(&id)["task"]["state"], "completed");
}

/// REQ-APR-007 (019h-2, item 2): the other place decides the request, and the task goes on to an
/// action of another that waits for approval. The key, refused, says that it decided nothing and
/// that the request is no longer pending, and then the card of the other action is shown: not
/// `asked again`, since that request was not. The next key decides the new card.
///
/// Mutations: the line removed; the comparison of the action removed (`asked again` for any card
/// that waits).
#[test]
fn req_apr_007_a_key_at_a_request_decided_elsewhere_then_shows_the_card_of_another_action() {
    let served = Served::new(&[write_file(), write_file(), complete()]);
    let env = &served.0;
    let scope = env.scope();
    let mut person = Person::at(
        env,
        &["run", "write it", "--scope", scope.to_str().unwrap()],
    );
    person.wait_for(CARD, 1);
    let id = task_of(env);
    let first = env.pending_approval(&id);
    // The other client approves; the task runs, and the second action waits for approval.
    let (code, stdout, stderr) = env.run(&["approve", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let second = env.pending_approval(&id);
    assert_ne!(first, second);
    person.type_line("a");
    person.wait_for(KEY_REQUEST, 1);
    person.wait_for(CARD, 2);
    assert_eq!(env.pending_approval(&id), second, "the key decided nothing");
    let said = person.said();
    assert!(!said.contains(ASKED_AGAIN), "{said}");
    assert!(said.rfind(KEY_REQUEST) < said.rfind(CARD), "{said}");
    person.type_line("a");
    assert_eq!(person.ends(), 0, "{}", person.said());
    assert_eq!(person.said().matches(KEY_REQUEST).count(), 1);
    assert_eq!(env.view(&id)["task"]["state"], "completed");
}

/// REQ-APR-007 (019h-2, items 1 and 2): a plan card is read; another place approves the plan; the
/// task runs and an action waits for approval. The key names `plan_version` 1 for a task that
/// waits for an approval: refused as `state` (not `invalid_request`, which would end the command),
/// the line says that the key decided nothing and that the plan is no longer pending, and the
/// approval card is shown. The next key approves the action.
///
/// Mutation: the cross-kind arm kept as `invalid_request` (the command ends with an error).
#[test]
fn req_apr_007_a_key_at_a_plan_approved_elsewhere_shows_the_action_that_waits() {
    let served = Served::new(&[plan(&["write the notes"]), write_file(), complete()]);
    let env = &served.0;
    let scope = env.scope();
    let mut person = Person::at(
        env,
        &[
            "run",
            "write it",
            "--plan-first",
            "--scope",
            scope.to_str().unwrap(),
        ],
    );
    person.wait_for("Plan to approve", 1);
    let id = task_of(env);
    let (code, stdout, stderr) = env.run(&["approve", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let waiting = env.pending_approval(&id);
    person.type_line("a");
    person.wait_for(KEY_PLAN, 1);
    person.wait_for(CARD, 1);
    assert_eq!(
        env.pending_approval(&id),
        waiting,
        "the key decided nothing"
    );
    let said = person.said();
    assert!(
        !said.contains(REPLACED) && !said.contains("error ("),
        "{said}"
    );
    person.type_line("a");
    assert_eq!(person.ends(), 0, "{}", person.said());
    assert_eq!(env.view(&id)["task"]["state"], "completed");
}
