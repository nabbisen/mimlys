//! A decision names what it answers (REQ-APR-007; RFC 019 Amendment 1; external design §10.4):
//! `approve` and `reject` take `--approval <id>` and `--plan <version>`, and a decision that names
//! what is no longer pending is refused as `state` and decides nothing. The prompt's own tests,
//! which type a key on a pseudo-terminal against a daemon of their own, are in
//! `daemon_decision_names.rs`.
//!
//! The commands are run through `run_bounded`, so that the served suite (`MIMLYS_TEST_SERVED=1`)
//! runs them against a daemon, and the plain suite embedded.

mod common;
use common::decisions::{Env, complete, plan, write_file};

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

/// REQ-APR-007: `--approval` with `--plan` is a usage error (exit 2); a flag of the kind that the
/// task does not wait for now (`--plan` for a task that waits for an approval) is `state`, deciding
/// nothing, with what waits now in the detail (019h-2); and without a flag `approve` and `reject`
/// mean what they did.
///
/// Mutations: the parser's `conflicts_with` removed; the cross-kind arm kept as `invalid_request`.
#[test]
fn req_apr_007_the_flags_are_exclusive_and_a_flag_of_the_other_kind_is_state() {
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
        assert_eq!(error["error"]["kind"], "state", "{error}");
        let detail = &error["error"]["detail"];
        assert_eq!(detail["pending"]["pending"], "approval", "{error}");
        assert_eq!(detail["approval_id"], pending.as_str(), "{error}");
        assert!(detail.get("plan_version").is_none(), "{error}");
    }
    env.assert_untouched(&id, &events, &pending);
    // Without a flag: what is pending.
    let (code, stdout, stderr) = env.run(&["approve", &id]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
}

/// REQ-APR-007, the plan gate: a plan-first task waits for its plan. `--plan` of another version is
/// `state` with the version that waits in the detail, and so is `--approval` for a plan; nothing is
/// decided; and the version that waits is decided by its number.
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
        assert_eq!(error["error"]["kind"], "state", "{error}");
        assert_eq!(error["error"]["detail"]["plan_version"], 1, "{error}");
        assert_eq!(env.event_names(&id), events);
        assert_eq!(env.view(&id)["task"]["state"], "waiting_user");
    }
    let env = Env::new(&[plan(&["write the notes"]), complete()]);
    let id = env.waiting_task(&["--plan-first"]);
    let (code, stdout, stderr) = env.run(&["approve", &id, "--plan", "1"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert_eq!(env.view(&id)["task"]["plan_approved"], 1);
}

/// REQ-CAP-005, REQ-APR-007 (019h-2, item 3): `revoke` takes a prefix of a grant's id as
/// `--approval` takes a prefix of an approval's: one of fewer than four characters is
/// `invalid_request` with the remedy, in the same words, where it said `no active grant starts with
/// ab` (`not_found`), which could be untrue; one of four or more that matches none is `not_found`;
/// and nothing is revoked.
///
/// Mutation: the prefix of fewer than four characters is dropped by the filter again.
#[test]
fn req_cap_005_a_short_prefix_of_a_grant_is_invalid_request_as_an_approvals_is() {
    let env = Env::new(&[write_file(), complete()]);
    let id = env.waiting_task(&[]);
    let grants = env.view(&id)["grants"].as_array().unwrap().len();
    let events = env.event_names(&id);
    let grant = env.view(&id)["grants"][0]["grant_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (code, error) = env.json(&["revoke", &id, &grant[..3]]);
    assert_eq!(code, 1, "{error}");
    assert_eq!(error["error"]["kind"], "invalid_request", "{error}");
    let message = error["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("is too short: give four characters or more of the grant id"),
        "{message}"
    );
    let (code, error) = env.json(&["revoke", &id, "ffffffff"]);
    assert_eq!(code, 1, "{error}");
    assert_eq!(error["error"]["kind"], "not_found", "{error}");
    assert_eq!(env.view(&id)["grants"].as_array().unwrap().len(), grants);
    assert_eq!(env.event_names(&id), events);
}
