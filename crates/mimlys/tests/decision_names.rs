//! A decision names what it answers (REQ-APR-007; RFC 019 Amendment 1; external design §10.4):
//! `approve` and `reject` take `--approval <id>` and `--plan <version>`, and the prompt always
//! names the request or the plan it showed. A decision that names what is no longer pending is
//! refused as `state` and decides nothing; the prompt then reads the task again.
//!
//! The commands of the flags are run through `run_bounded`, so that the served suite
//! (`MIMLYS_TEST_SERVED=1`) runs them against a daemon. The prompt's tests (Unix: a pseudo-terminal
//! types the key) run a daemon of their own: a request can be asked again by **another client**
//! only where two clients share a runtime, and that is a daemon (an embedded command holds the
//! store, so no second command can grant). The key is typed when the test has seen the card and
//! the other client's request has been answered: a state, never a time.

use serde_json::{Value, json};
use std::path::PathBuf;

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    dir: tempfile::TempDir,
    config: PathBuf,
}

fn write_file() -> Value {
    json!({"decision": "act", "tool": "write_file", "arguments": {"path": "notes/out.txt", "content": "hello"}, "reason": "save the notes"})
}

fn complete() -> Value {
    json!({"decision": "complete", "summary": "done"})
}

fn plan(steps: &[&str]) -> Value {
    json!({"decision": "plan", "steps": steps})
}

impl Env {
    /// A fake backend that plays `script`, in a profile that asks for `write_file`'s approval and
    /// goes on after a rejection.
    fn new(script: &[Value]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let script_path = dir.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(script).unwrap()).unwrap();
        let config = dir.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 1\n[runtime]\ndata_dir = {:?}\n[backend]\nkind = \"fake\"\nscript = {:?}\n[policy.profiles.workspace]\napproval_tools = [\"write_file\"]\non_reject = \"continue\"\n",
                dir.path().join("data").to_string_lossy(),
                script_path.to_string_lossy(),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            dir,
            config,
        }
    }

    fn command(&self, args: &[&str]) -> std::process::Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "");
        cmd
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = run_bounded(&mut self.command(args), self.dir.path());
        (out.code(), out.stdout, out.stderr)
    }

    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        let value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"));
        (code, value)
    }

    fn scope(&self) -> PathBuf {
        let scope = self.dir.path().join("scope");
        std::fs::create_dir_all(&scope).unwrap();
        scope
    }

    /// `run` without a terminal stops at the card (or the plan): the task's id.
    fn waiting_task(&self, extra: &[&str]) -> String {
        let scope = self.scope();
        let mut args = vec!["run", "write it", "--scope", scope.to_str().unwrap()];
        args.extend_from_slice(extra);
        let (code, stdout, stderr) = self.run(&args);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        let (_, tasks) = self.json(&["task", "list"]);
        assert_eq!(tasks[0]["state"], "waiting_user", "{tasks}");
        tasks[0]["task_id"].as_str().unwrap().to_owned()
    }

    fn view(&self, id: &str) -> Value {
        let (code, view) = self.json(&["task", "show", id]);
        assert_eq!(code, 0, "{view}");
        view
    }

    /// The id of the approval request that is pending.
    fn pending_approval(&self, id: &str) -> String {
        self.view(id)["pending_approval"]["approval_id"]
            .as_str()
            .unwrap_or_else(|| panic!("no approval is pending: {}", self.view(id)))
            .to_owned()
    }

    fn event_names(&self, id: &str) -> Vec<String> {
        let (_, events) = self.json(&["events", id]);
        events
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["record"]["event"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    /// Another client's grant: the grant set changes, so the pending request is withdrawn and
    /// asked again under a new `approval_id` (external design §16.2). The new id.
    fn ask_again(&self, id: &str) -> String {
        let old = self.pending_approval(id);
        let (code, stdout, stderr) = self.run(&["grant", id, "tool", "read_file"]);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        let new = self.pending_approval(id);
        assert_ne!(old, new, "the grant asked the request again");
        new
    }

    /// What a decision that was refused left: nothing written, the same request pending.
    fn assert_untouched(&self, id: &str, events: &[String], pending: &str) {
        assert_eq!(
            self.event_names(id),
            events,
            "a refused decision wrote events"
        );
        assert_eq!(self.pending_approval(id), pending);
        assert_eq!(self.view(id)["task"]["state"], "waiting_user");
    }
}

/// REQ-APR-007: `approve --approval <id>` and `reject --approval <id>` of a request that was asked
/// again exit 1 with the kind `state`; the detail under `--json` names the task's state, what it
/// waits for, and the request that waits now; nothing is decided, and no event is written. The
/// request that waits now is decided by its own id.
///
/// Mutation: the flag is parsed but not sent (the request names nothing, so it decides whatever is
/// pending).
#[test]
fn req_apr_007_a_stale_approval_flag_is_refused_as_state_and_decides_nothing() {
    for verb in ["approve", "reject"] {
        let env = Env::new(&[write_file(), complete()]);
        let id = env.waiting_task(&[]);
        let old = env.pending_approval(&id);
        let new = env.ask_again(&id);
        let events = env.event_names(&id);
        let (code, error) = env.json(&[verb, &id, "--approval", &old]);
        assert_eq!(code, 1, "{verb}: {error}");
        assert_eq!(error["error"]["kind"], "state", "{verb}: {error}");
        let detail = &error["error"]["detail"];
        assert_eq!(detail["state"], "waiting_user", "{verb}: {error}");
        assert_eq!(detail["pending"]["pending"], "approval", "{verb}: {error}");
        assert_eq!(detail["approval_id"], new.as_str(), "{verb}: {error}");
        assert!(detail.get("plan_version").is_none(), "{verb}: {error}");
        let message = error["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(&old) && message.contains("nothing was decided"),
            "{message}"
        );
        env.assert_untouched(&id, &events, &new);
        // The same words, without `--json`.
        let (code, _, stderr) = env.run(&[verb, &id, "--approval", &old]);
        assert_eq!(code, 1, "{stderr}");
        assert!(
            common::error_line(&stderr).starts_with("error (state): "),
            "{stderr}"
        );
        env.assert_untouched(&id, &events, &new);
        // The request that waits now is decided by its own id.
        let (code, stdout, stderr) = env.run(&[verb, &id, "--approval", &new]);
        assert_eq!(code, 0, "{verb}: {stdout}\n{stderr}");
        assert!(
            env.event_names(&id)
                .contains(&"approval.decided".to_owned()),
            "{verb}: {:?}",
            env.event_names(&id)
        );
    }
}

/// REQ-APR-007: the id may be a prefix of four characters or more, resolved against **all** the
/// task's approval requests, as `revoke` resolves a grant: a prefix of three characters is
/// `invalid_request`, one that matches none is `not_found`, one that matches several asks for more
/// characters (`invalid_request`), and one that matches one is sent whole: the refusal names the
/// full id of the request that was asked again, which is no longer the pending one.
///
/// Mutation: the prefix is sent as it is, or resolved against the pending request only.
#[test]
fn req_apr_007_the_approval_flag_takes_a_prefix_of_four_characters_or_more() {
    let env = Env::new(&[write_file(), complete()]);
    let id = env.waiting_task(&[]);
    let old = env.pending_approval(&id);
    let new = env.ask_again(&id);
    let events = env.event_names(&id);
    let common_len = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    assert!(
        common_len >= 4,
        "{old} {new}: ids made together share their first characters"
    );

    let (code, error) = env.json(&["approve", &id, "--approval", &old[..3]]);
    assert_eq!(code, 1, "{error}");
    assert_eq!(error["error"]["kind"], "invalid_request", "{error}");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("four characters"),
        "{error}"
    );

    // Ambiguous: both requests start with it.
    let (code, error) = env.json(&["approve", &id, "--approval", &old[..common_len]]);
    assert_eq!(code, 1, "{error}");
    assert_eq!(error["error"]["kind"], "invalid_request", "{error}");
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("2 approval requests start with")
            && message.contains("give more characters"),
        "{message}"
    );

    // None: not found.
    let (code, error) = env.json(&["reject", &id, "--approval", "ffffffff"]);
    assert_eq!(code, 1, "{error}");
    assert_eq!(error["error"]["kind"], "not_found", "{error}");

    // One: the old request, which is not pending any more, though it is one of the task's. The
    // full id is what the runtime compared.
    let (code, error) = env.json(&["approve", &id, "--approval", &old[..common_len + 1]]);
    assert_eq!(code, 1, "{error}");
    assert_eq!(error["error"]["kind"], "state", "{error}");
    assert!(
        error["error"]["message"].as_str().unwrap().contains(&old),
        "{error}"
    );
    env.assert_untouched(&id, &events, &new);

    // One, the pending request: decided.
    let (code, stdout, stderr) = env.run(&["approve", &id, "--approval", &new[..common_len + 1]]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
}

/// REQ-APR-007: `--approval` with `--plan` is a usage error (exit 2); a flag that does not fit
/// what the task waits for is `invalid_request` and names the field the wire has; `--plan` of a
/// plan that is no longer the one that waits is `state`; and without a flag `approve` and `reject`
/// mean what they did.
///
/// Mutation: the parser's `conflicts_with` removed.
#[test]
fn req_apr_007_the_flags_are_exclusive_and_must_fit_what_the_task_waits_for() {
    let env = Env::new(&[write_file(), complete()]);
    let id = env.waiting_task(&[]);
    let pending = env.pending_approval(&id);
    let events = env.event_names(&id);
    for verb in ["approve", "reject"] {
        let (code, _, stderr) = env.run(&[verb, &id, "--approval", &pending, "--plan", "1"]);
        assert_eq!(code, 2, "{verb}: {stderr}");
        assert!(stderr.contains("cannot be used with"), "{stderr}");
        let (code, error) = env.json(&[verb, &id, "--plan", "1"]);
        assert_eq!(code, 1, "{error}");
        assert_eq!(error["error"]["kind"], "invalid_request", "{error}");
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap()
                .contains("`plan_version`"),
            "{error}"
        );
    }
    env.assert_untouched(&id, &events, &pending);
    // Without a flag: what is pending.
    let (code, stdout, stderr) = env.run(&["approve", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
}

/// REQ-APR-007, the plan gate: a plan-first task waits for its plan. `--plan` of another version is
/// `state` with the version that waits in the detail; `--approval` for a plan is `invalid_request`;
/// nothing is decided; and the version that waits is decided by its number.
///
/// Mutation: the comparison removed from the runtime's decision of a plan.
#[test]
fn req_apr_007_a_plan_flag_names_the_version_it_answers() {
    for verb in ["approve", "reject"] {
        let env = Env::new(&[
            plan(&["write the notes"]),
            plan(&["write the notes, then check"]),
        ]);
        let id = env.waiting_task(&["--plan-first"]);
        let events = env.event_names(&id);
        let (code, error) = env.json(&[verb, &id, "--plan", "2"]);
        assert_eq!(code, 1, "{verb}: {error}");
        assert_eq!(error["error"]["kind"], "state", "{error}");
        assert_eq!(error["error"]["detail"]["plan_version"], 1, "{error}");
        assert_eq!(
            error["error"]["detail"]["pending"]["pending"], "plan",
            "{error}"
        );
        assert_eq!(error["error"]["detail"]["state"], "waiting_user", "{error}");
        assert_eq!(
            env.event_names(&id),
            events,
            "a refused decision wrote events"
        );
        let (code, error) = env.json(&[
            verb,
            &id,
            "--approval",
            "00000000-0000-7000-8000-000000000000",
        ]);
        assert_eq!(code, 1, "{error}");
        assert_eq!(error["error"]["kind"], "invalid_request", "{error}");
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap()
                .contains("`approval_id`"),
            "{error}"
        );
        assert_eq!(env.event_names(&id), events);
        assert_eq!(env.view(&id)["task"]["state"], "waiting_user");
    }
    let env = Env::new(&[plan(&["write the notes"]), complete()]);
    let id = env.waiting_task(&["--plan-first"]);
    let (code, stdout, stderr) = env.run(&["approve", &id, "--plan", "1"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert_eq!(env.view(&id)["task"]["plan_approved"], 1);
}

// The prompt (Unix: a pseudo-terminal).

#[cfg(unix)]
mod prompt {
    use super::*;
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

    /// REQ-APR-007: another place decides the request while its card is shown. The key is refused;
    /// no line says the request was asked again, or claims a decision this prompt did not make;
    /// the follower reads the task and follows it to its end. The decision on record is the other
    /// client's, once.
    ///
    /// Mutation: the follower reports the refusal as an error (it ends 1 with `error (state)`).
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
        for line in [ASKED_AGAIN, REPLACED, "error (", "your decision"] {
            assert!(!said.contains(line), "`{line}` in:\n{said}");
        }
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
}
