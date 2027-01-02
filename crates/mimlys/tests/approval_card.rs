//! The approval request as the user reads it from the command line
//! (REQ-APR-002): every argument is named on the card, and `task show
//! --arguments` and the JSON of `task show` give every argument in full,
//! sanitized, before the decision.

use serde_json::{Value, json};
use std::path::PathBuf;

mod common;
use common::run_bounded;

const CONTENT_CHARS: usize = 5_800;

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    /// A fake backend that proposes `write_file` with a long `content`, a
    /// profile that asks for approval of `write_file`.
    fn new() -> Self {
        Self::with_on_reject(None)
    }

    /// The same, with the profile's `on_reject` (REQ-APR-007) written when given.
    fn with_on_reject(on_reject: Option<&str>) -> Self {
        Self::with_profile("workspace", on_reject)
    }

    /// The same, the profile that asks for approval of `write_file` being named `profile`.
    fn with_profile(profile: &str, on_reject: Option<&str>) -> Self {
        Self::with_action(
            profile,
            on_reject,
            json!({
                "decision": "act",
                "tool": "write_file",
                "arguments": {"path": "notes/out.txt", "content": format!("{}\u{202e}end", "c".repeat(CONTENT_CHARS))},
                "reason": "save the notes",
            }),
        )
    }

    /// The same, the model proposing `action` first.
    fn with_action(profile: &str, on_reject: Option<&str>, action: Value) -> Self {
        let data = tempfile::tempdir().unwrap();
        let script = [action, json!({"decision": "complete", "summary": "done"})];
        let script_path = data.path().join("script.json");
        std::fs::write(&script_path, serde_json::to_string(&script).unwrap()).unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "{}[policy.profiles.{profile}]\n{}approval_tools = [\"write_file\"]\n{}",
                Self::config_head(data.path()),
                // A profile of the person's own lists its tools; a built-in one is built on.
                if profile == "workspace" {
                    ""
                } else {
                    "tools = [\"write_file\"]\n"
                },
                on_reject.map_or_else(String::new, |w| format!("on_reject = {w:?}\n")),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    /// The configuration's first part: the data directory and the fake backend.
    fn config_head(data: &std::path::Path) -> String {
        format!(
            "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
            data.join("data").to_string_lossy(),
            data.join("script.json").to_string_lossy(),
        )
    }

    /// The configuration again with no profile of its own: the one a task was made under is no
    /// longer in it.
    fn remove_the_profile(&self) {
        std::fs::write(&self.config, Self::config_head(self.data.path())).unwrap();
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "");
        let out = run_bounded(&mut cmd, self.data.path());
        (out.code(), out.stdout, out.stderr)
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = self.run(&all);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}\n{stderr}"))
    }

    /// `run` without a terminal: it stops at the approval. Returns the task's id.
    fn waiting_task(&self) -> String {
        self.waiting_task_under(&[])
    }

    /// The same, with more arguments to `run` (a profile).
    fn waiting_task_under(&self, more: &[&str]) -> String {
        let scope = self.data.path().join("scope");
        std::fs::create_dir_all(&scope).unwrap();
        let mut args = vec!["run", "write it", "--scope", scope.to_str().unwrap()];
        args.extend_from_slice(more);
        let (code, stdout, stderr) = self.run(&args);
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        let tasks = self.json(&["task", "list"]);
        assert_eq!(tasks[0]["state"], "waiting_user");
        tasks[0]["task_id"].as_str().unwrap().to_owned()
    }
}

/// REQ-APR-002: the card names both arguments, the long one says how much of it
/// is cut, and `task show --arguments` prints both in full.
#[test]
fn req_apr_002_task_show_arguments_prints_every_argument_in_full() {
    let env = Env::new();
    let id = env.waiting_task();

    let (code, plain, stderr) = env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        plain.contains("path = \"notes/out.txt\" (resolved: "),
        "{plain}"
    );
    assert!(plain.contains("content = \""), "{plain}");
    assert!(plain.contains(" more characters)"), "{plain}");
    assert!(
        !plain.contains(messages_heading()),
        "the arguments in full only when asked: {plain}"
    );
    assert!(!plain.contains(&"c".repeat(CONTENT_CHARS)), "{plain}");

    let (code, full, stderr) = env.run(&["task", "show", &id, "--arguments"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(full.contains(messages_heading()), "{full}");
    assert!(
        full.contains(&format!(
            "  content = \"{}end\" (1 invisible character removed)\n",
            "c".repeat(CONTENT_CHARS)
        )),
        "the whole content, sanitized, and the count of what was removed: {full}"
    );
    assert!(
        full.contains("  path = \"notes/out.txt\" (resolved: "),
        "{full}"
    );
    assert!(!full.contains('\u{202e}'), "sanitized");
}

/// REQ-APR-007 (external design §10.1): the card that `task show` prints for a task that waits
/// says what its `[r]eject` does, and which it says is the profile's `on_reject` as the
/// configuration has it: under `continue` (and where the profile says nothing) the model proposes
/// again, under `halt` the task halts. The card is read from the task's profile, not from a
/// default. Run served too (no terminal is used, so the suite's served run covers it).
#[test]
fn req_apr_007_task_show_says_what_the_cards_reject_does_under_each_on_reject() {
    for (on_reject, says, not_says) in [
        (
            None,
            "[r]eject (the model proposes again)",
            "this profile's on_reject",
        ),
        (
            Some("continue"),
            "[r]eject (the model proposes again)",
            "this profile's on_reject",
        ),
        (
            Some("halt"),
            "[r]eject (and halt: this profile's on_reject)",
            "the model proposes again",
        ),
    ] {
        let env = Env::with_on_reject(on_reject);
        let id = env.waiting_task();
        let (code, text, stderr) = env.run(&["task", "show", &id]);
        assert_eq!(code, 0, "{on_reject:?}: {stderr}");
        assert!(
            text.contains(says),
            "{on_reject:?}: the card says what r does: {text}"
        );
        assert!(
            !text.contains(not_says),
            "{on_reject:?}: and not the other: {text}"
        );
    }
}

/// REQ-APR-002: the JSON of `task show` carries the arguments in full, in the
/// order of the card, as an additive field.
#[test]
fn req_apr_002_the_json_of_task_show_carries_the_arguments() {
    let env = Env::new();
    let id = env.waiting_task();
    let view = env.json(&["task", "show", &id]);
    let arguments = view["pending_approval"]["arguments"].as_array().unwrap();
    let names: Vec<&str> = arguments
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["path", "content"]);
    // The value the characters were removed from is followed by the note that counts them.
    assert_eq!(
        arguments[1]["value"],
        format!(
            "\"{}end\" (1 invisible character removed)",
            "c".repeat(CONTENT_CHARS)
        )
    );
    assert_eq!(arguments[0]["value"], "\"notes/out.txt\"");

    assert!(
        arguments[0]["resolved"]
            .as_str()
            .unwrap()
            .ends_with("/notes/out.txt\"")
    );
    // The fields that were there are still there.
    assert!(view["pending_approval"]["rendered"]["lines"].is_array());
    assert_eq!(view["pending_approval"]["status"], "pending");
}

/// REQ-APR-002: with no action waiting, `--arguments` says so and exits 0.
#[test]
fn req_apr_002_task_show_arguments_without_a_pending_request_says_so() {
    let env = Env::new();
    let id = env.waiting_task();
    let rejected = env.json(&["reject", &id, "--halt", "--note", "no"]);
    assert_eq!(rejected["task"]["state"], "halted");
    let (code, shown, stderr) = env.run(&["task", "show", &id, "--arguments"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        shown.contains("no action is waiting for your approval"),
        "{shown}"
    );
    let view = env.json(&["task", "show", &id]);
    assert!(view["pending_approval"].is_null());
}

/// REQ-APR-007 (external design §10.1): a task keeps the profile it was made under, and the
/// configuration may no longer have it. The card `task show` prints then says `[r]eject` with no
/// parenthesis: it claims neither that the model proposes again (a `continue` the runtime would not
/// keep) nor a halt, because the runtime refuses a rejection of that task, `r` or `h`, until the
/// profile is back (`invalid_request`, naming the profile), and leaves the task waiting. Run
/// served too (no terminal is used, so the suite's served run covers it).
#[test]
fn req_apr_007_the_card_for_a_profile_the_configuration_no_longer_has_makes_no_claim() {
    let env = Env::with_profile("scribe", None);
    let id = env.waiting_task_under(&["--profile", "scribe"]);
    let (_, before, stderr) = env.run(&["task", "show", &id]);
    assert!(
        before.contains("[r]eject (the model proposes again)"),
        "while the profile is there the card says what r does: {before}\n{stderr}"
    );

    env.remove_the_profile();

    let (code, text, stderr) = env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        text.contains("   [r]eject   [h]alt (reject and halt)   "),
        "[r]eject with no parenthesis: {text}"
    );
    assert!(!text.contains("the model proposes again"), "{text}");
    assert!(!text.contains("this profile's on_reject"), "{text}");

    // The rejection itself is refused, with or without `--halt`, and the task stays as it was.
    for args in [
        &["reject", &id][..],
        &["reject", &id, "--halt"][..],
        &["reject", &id, "--halt", "--note", "no"][..],
    ] {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (code, stdout, stderr) = env.run(&all);
        assert_ne!(code, 0, "{args:?}: {stdout}\n{stderr}");
        let error: Value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("{args:?}: not JSON ({e}): {stdout}\n{stderr}"));
        assert_eq!(
            error["error"]["kind"], "invalid_request",
            "{args:?}: {error}"
        );
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("profile scribe is not in the policy"),
            "{args:?}: names the profile: {error}"
        );
    }
    let view = env.json(&["task", "show", &id]);
    assert_eq!(view["task"]["state"], "waiting_user");
    assert_eq!(view["pending_approval"]["status"], "pending");
}

/// REQ-APR-003 (THR-21): a card whose reason, path and argument each held characters that are
/// removed says so on each value, in the text of `task show` and in the JSON, and never shows the
/// characters. A card with none says nothing. Run served too (no terminal is used).
#[test]
fn req_apr_003_a_card_says_how_many_characters_it_removed_from_each_value() {
    let env = Env::with_action(
        "workspace",
        None,
        json!({
            "decision": "act",
            "tool": "write_file",
            "arguments": {"path": "notes/o\u{202e}ut.txt", "content": "a\u{200b}\u{200b}b"},
            "reason": "save\u{202e} the notes",
        }),
    );
    let id = env.waiting_task();

    let (code, plain, stderr) = env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{stderr}");
    for hidden in ['\u{202e}', '\u{200b}'] {
        assert!(!plain.contains(hidden), "not shown: {plain}");
    }
    assert!(
        plain.contains("create or overwrite the file \"notes/out.txt\" (1 invisible character removed) in the workspace"),
        "the path in the sentence: {plain}"
    );
    assert!(
        plain.contains("content = \"ab\" (2 invisible characters removed)"),
        "the argument: {plain}"
    );
    assert!(
        plain.contains("path = \"notes/out.txt\" (1 invisible character removed)"),
        "the path argument: {plain}"
    );
    assert!(
        plain.contains("\"save the notes\" (1 invisible character removed)"),
        "the reason: {plain}"
    );

    let view = env.json(&["task", "show", &id]);
    let approval = &view["pending_approval"];
    let lines = approval["rendered"]["lines"].as_array().unwrap();
    let value_of = |label: &str| {
        lines.iter().find(|l| l["label"] == label).unwrap()["value"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(
        value_of("Will").contains("\"notes/out.txt\" (1 invisible character removed)"),
        "{lines:?}"
    );
    assert!(
        value_of("Arguments").contains("content = \"ab\" (2 invisible characters removed)"),
        "{lines:?}"
    );
    // The card has the lines it had.
    let labels: Vec<&str> = lines.iter().map(|l| l["label"].as_str().unwrap()).collect();
    assert_eq!(
        labels,
        [
            "Tool",
            "Effect",
            "Will",
            "Arguments",
            "Grants used",
            "Expires"
        ]
    );
    // The record holds the notes in the words of its values, and no field was added.
    assert_eq!(
        approval["model_reason"],
        "save the notes (1 invisible character removed)"
    );
    assert!(approval.get("reason_removed").is_none(), "{approval}");
    let values: Vec<&str> = approval["arguments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["value"].as_str().unwrap())
        .collect();
    assert_eq!(
        values,
        [
            "\"notes/out.txt\" (1 invisible character removed)",
            "\"ab\" (2 invisible characters removed)"
        ]
    );

    // The same card with nothing to remove has no note anywhere.
    let plain_env = Env::with_action(
        "workspace",
        None,
        json!({
            "decision": "act",
            "tool": "write_file",
            "arguments": {"path": "notes/out.txt", "content": "ab"},
            "reason": "save the notes",
        }),
    );
    let id = plain_env.waiting_task();
    let (code, plain, stderr) = plain_env.run(&["task", "show", &id]);
    assert_eq!(code, 0, "{stderr}");
    assert!(!plain.contains("removed"), "{plain}");
    let view = plain_env.json(&["task", "show", &id]);
    assert_eq!(view["pending_approval"]["model_reason"], "save the notes");
}

fn messages_heading() -> &'static str {
    mimlys::messages::ARGUMENTS_IN_FULL
}
