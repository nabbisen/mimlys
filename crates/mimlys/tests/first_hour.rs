//! `mimlys demo` and `mimlys init` (REQ-CLI-010/011/012; RFC 018 decisions 5 and 6; external design
//! §19.6; handoff 018b). Each is met in a world of its own (`common::world`): the home every
//! platform variable names, a registry, and a configuration file only when a test writes one.
//!
//! What a test judges is state: the exit and the words of the command, the files it made, the
//! person's store and configuration before and after, and what a stand-in engine was asked.
//!
//! The tests that give `init` the answers (`--yes`) run its follow-up, which installs the
//! interpreter and probes the engine in the **default** data directory of the written file. On
//! Linux and macOS the world moves that directory; on Windows the known folder is not moved by
//! variables, so those tests are Unix's, and Windows runs the ones that write the file alone.

use mimlys_model::mock::{MockConfig, MockServer, Reply};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

mod common;
use common::world::{World, closed_url};

/// The demo's file, as the sample project holds it after the promotion.
const AFTER: &str = "Hello, world!\n";

// ---- helpers ----

/// A configuration of the person that no command of `demo` may use: it names an engine at `url`.
fn person_config(world: &World, url: &str) -> PathBuf {
    world.with_engine(url, "test-model")
}

/// Every file under `dir` with its bytes, relative, except what is under `skip` (a top-level name).
fn tree(dir: &Path, skip: &str) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, dir: &Path, skip: &str, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let relative = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if relative == skip {
                continue;
            }
            if path.is_dir() {
                walk(base, &path, skip, out);
            } else if !relative.ends_with(".lock")
                && !relative.ends_with("-wal")
                && !relative.ends_with("-shm")
            {
                out.push((relative, std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, skip, &mut out);
    out.sort();
    out
}

/// The person's store, made by one held task, so that it exists and has something in it.
fn person_store(world: &World, config: &Path) -> Value {
    let scope = world.scope();
    let (code, created) = world.json(
        Some(config),
        &[
            "task",
            "new",
            "the person's own task",
            "--scope",
            &scope,
            "--hold",
        ],
    );
    assert_eq!(code, 0, "{created}");
    created
}

/// `demo` with `args`, in the world with `config`.
fn demo(world: &World, config: &Path, args: &[&str]) -> (i32, String, String) {
    let mut all = vec!["demo"];
    all.extend_from_slice(args);
    world.run(Some(config), &all)
}

/// The demo's directories under `data`.
fn demo_dirs(data: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(data.join("demo"))
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The index of `needle` in `text`, which must be there, after `from`.
fn at(text: &str, needle: &str, from: usize) -> usize {
    match text[from..].find(needle) {
        Some(i) => from + i,
        None => panic!("`{needle}` is not in the text after byte {from}:\n{text}"),
    }
}

// ---- demo ----

/// REQ-CLI-011 (external design §19.6): `demo --yes` runs the whole thing and says each step in
/// order, from the built-in code paths: the sample is copied, a plan is made and read, the write
/// stops at a real approval card, `--yes` approves **and says it did**, the task completes, the
/// patch is shown, the promotion is confirmed and says so, the file reads as fixed, the directory is
/// removed, and the next step is `init`.
#[test]
fn req_cli_011_demo_yes_runs_the_whole_flow_and_says_what_it_approved() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    let (code, stdout, stderr) = demo(&world, &config, &["--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    // In order.
    let mut from = 0;
    for needle in [
        "mimlys demo: one task from start to finish, with no model.",
        "copies the sample project into a private workspace",
        "The lines that begin with a time are mimlys's own record of the task",
        "task.created",
        "A model decides each step",
        "The plan, as mimlys keeps it:",
        "1. \"read greeting.txt\"",
        "Then it reads the file",
        "Then it proposes to write the corrected file",
        "Approval required",
        "Tool         write_file",
        "[r]eject (and halt: this profile's on_reject)",
        "> a (approved by --yes)",
        "Approved: the write runs in the workspace, not in your project.",
        "completed (asserted by the model, no check configured)",
        "Nothing has reached the project yet.",
        "-Hello, wrold!",
        "+Hello, world!",
        "Promotion of task",
        "Write these changes to the project?",
        "y (approved by --yes)",
        "1 path(s) written",
        "project/greeting.txt now reads:",
        "  Hello, world!",
        "On your own project it is the same: nothing reaches it until you run `mimlys promote`.",
        "The demo removed ",
        "To use mimlys with your own model, run `mimlys init`.",
    ] {
        from = at(&stdout, needle, from) + needle.len();
    }
    // `--yes` said it each time it answered, and only then.
    assert_eq!(
        stdout.matches("(approved by --yes)").count(),
        2,
        "the card and the promotion, each said: {stdout}"
    );
    // Nothing is left, and nothing was asked of the person's configuration.
    assert!(
        demo_dirs(&world.data()).is_empty(),
        "{:?}",
        demo_dirs(&world.data())
    );
    // The words never name the scripted stand-in as a model's work.
    assert!(!stdout.contains("a model wrote"), "{stdout}");
}

/// REQ-CLI-011: `demo --yes --json` is one document on standard output, and nothing else: the
/// ordinary lines of the code paths it runs are held back, and the document says what happened.
#[test]
fn req_cli_011_demo_json_is_one_document() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    let (code, stdout, stderr) = demo(&world, &config, &["--yes", "--json"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let value: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("one JSON document ({e}): {stdout}"));
    assert_eq!(stdout.trim().lines().count(), 1, "{stdout}");
    let object = value.as_object().unwrap();
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "demo_dir", "kept", "outcome", "patch", "promoted", "task_id"
        ],
        "{value}"
    );
    assert_eq!(value["outcome"], "completed", "{value}");
    assert_eq!(value["kept"], false, "{value}");
    assert_eq!(value["promoted"], true, "{value}");
    assert_eq!(
        value["patch"],
        "--- a/greeting.txt\n+++ b/greeting.txt\n@@ -1 +1 @@\n-Hello, wrold!\n+Hello, world!\n",
        "{value}"
    );
    assert!(
        value["task_id"].as_str().is_some_and(|id| id.len() == 36),
        "{value}"
    );
    let dir = PathBuf::from(value["demo_dir"].as_str().unwrap());
    assert!(
        !dir.exists(),
        "a demo that was not kept is removed: {dir:?}"
    );
}

/// REQ-CLI-011: `--keep` leaves the directory: the sample project fixed, its configuration, and the
/// commands that read it; the person's own `status` is not asked, a later demo does not remove it,
/// and the kept store answers `task list` with the task completed.
#[test]
fn req_cli_011_keep_leaves_the_directory_and_a_later_demo_leaves_it_alone() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    let (code, value) = world.json(Some(&config), &["demo", "--yes", "--keep"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["kept"], true, "{value}");
    let dir = PathBuf::from(value["demo_dir"].as_str().unwrap());
    assert!(dir.starts_with(world.data().join("demo")), "{dir:?}");
    assert_eq!(
        std::fs::read_to_string(dir.join("project").join("greeting.txt")).unwrap(),
        AFTER,
        "the promotion wrote the demo's own project"
    );
    assert!(dir.join("config.toml").is_file());
    // The text says where it stays and how to look at it.
    let (code, stdout, stderr) = demo(&world, &config, &["--yes", "--keep"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let kept_line = stdout
        .lines()
        .find(|l| l.contains("--config") && l.contains("config.toml"))
        .unwrap_or_else(|| panic!("the kept directory's commands are shown: {stdout}"));
    assert!(kept_line.contains("mimlys"), "{kept_line}");
    assert!(dir.is_dir(), "a later demo leaves a kept directory");
    assert!(
        !stdout.contains("left behind"),
        "a kept demo is not a leftover: {stdout}"
    );
    // The kept store is a store: the task is there, completed.
    let kept_config = dir.join("config.toml");
    let (code, list) = world.json(Some(&kept_config), &["task", "list"]);
    assert_eq!(code, 0, "{list}");
    assert_eq!(list[0]["state"], "completed", "{list}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// REQ-CLI-011: it asks twice (the write and the promotion), so with no terminal and no `--yes` (or
/// with `--json`, which has none) it refuses before anything is made: `invalid_request`, and the
/// person's data directory has no `demo` directory (no data directory at all, in a fresh world).
#[test]
fn req_cli_011_without_a_terminal_or_yes_it_refuses_and_makes_nothing() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    for args in [&["demo"][..], &["demo", "--keep"]] {
        let (code, stdout, stderr) = world.run(Some(&config), args);
        assert_eq!(code, 1, "{stdout}\n{stderr}");
        assert!(
            stderr.starts_with("error (invalid_request): ") && stderr.contains("--yes"),
            "{stderr}"
        );
        assert_eq!(stdout, "", "nothing was shown: {stdout}");
    }
    let (code, value) = world.json(Some(&config), &["demo"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["error"]["kind"], "invalid_request", "{value}");
    assert!(
        !world.data().exists(),
        "nothing was made: {:?}",
        tree(&world.data(), "")
    );
}

/// REQ-CLI-011 (external design §19.6: the demo "reads nothing else of the person's configuration,
/// and never opens the person's store"): the person's store, their
/// tasks, their files and their configuration are what they were: the demo's task is in a store of
/// its own, and the person's `task list` does not show it.
#[test]
fn req_cli_011_the_demo_does_not_touch_the_persons_store_or_configuration() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    let created = person_store(&world, &config);
    let (_, tasks_before) = world.json(Some(&config), &["task", "list"]);
    let files_before = tree(&world.data(), "demo");
    let config_before = std::fs::read(&config).unwrap();
    let scope_before = tree(Path::new(&world.scope()), "");
    let (code, stdout, stderr) = demo(&world, &config, &["--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let (_, tasks_after) = world.json(Some(&config), &["task", "list"]);
    assert_eq!(
        tasks_before, tasks_after,
        "the person's tasks are as they were"
    );
    assert_eq!(tasks_after.as_array().unwrap().len(), 1, "{tasks_after}");
    assert_eq!(
        tasks_after[0]["task_id"], created["task"]["task_id"],
        "{tasks_after}"
    );
    assert_eq!(
        tree(&world.data(), "demo"),
        files_before,
        "the person's data directory holds what it held, the demo's own directory aside"
    );
    assert_eq!(std::fs::read(&config).unwrap(), config_before);
    assert_eq!(tree(Path::new(&world.scope()), ""), scope_before);
}

/// REQ-CLI-011: the person's configuration is not used for the run: its engine is never asked, and
/// the demo has no model of its own to reach (a closed address is no obstacle, and a live engine
/// receives nothing).
#[test]
fn req_cli_011_the_persons_engine_is_never_asked() {
    let world = World::new();
    let engine = MockServer::start(MockConfig::default(), vec![]);
    let config = person_config(&world, engine.url());
    let (code, stdout, stderr) = demo(&world, &config, &["--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        engine.requests().is_empty(),
        "the engine of the person's configuration was asked: {:?}",
        engine.requests().len()
    );
}

/// REQ-CLI-011: a demo that was killed leaves its directory; the next demo removes it, says so, and
/// then runs. The first is held after its task is made (the seam of 014e-5) and killed there.
#[cfg(debug_assertions)]
#[test]
fn req_cli_011_a_killed_demos_leftover_is_removed_by_the_next() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    let marker = world.dir.path().join("held");
    let mut first = world.command(Some(&config), &["demo", "--yes"]);
    first
        .env("MIMLYS_HOLD_BEFORE_FOLLOW", &marker)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = first.spawn().expect("the first demo starts");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !marker.exists() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(marker.exists(), "the first demo reached its held point");
    child.kill().expect("the first demo is killed");
    let _ = child.wait();
    let left = demo_dirs(&world.data());
    let dirs: Vec<&String> = left.iter().filter(|n| !n.ends_with(".lock")).collect();
    assert_eq!(
        dirs.len(),
        1,
        "the killed demo left its directory: {left:?}"
    );
    let leftover = world.data().join("demo").join(dirs[0]);
    assert!(leftover.join("project").is_dir(), "{leftover:?}");
    // `status --storage` lists it, with the way to remove it.
    let (code, storage, stderr) = world.run(Some(&config), &["status", "--storage"]);
    assert_eq!(code, 0, "{storage}\n{stderr}");
    assert!(
        storage.contains("a demo that was stopped left") && storage.contains(dirs[0].as_str()),
        "{storage}"
    );
    let (code, stdout, stderr) = demo(&world, &config, &["--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("an earlier demo that was stopped left behind")
            && stdout.contains(dirs[0].as_str()),
        "{stdout}"
    );
    assert!(!leftover.exists(), "the leftover is gone");
    assert!(
        demo_dirs(&world.data()).is_empty(),
        "{:?}",
        demo_dirs(&world.data())
    );
}

/// `args` of `mimlys` on a pseudo-terminal, as a person runs it, answering each prompt when it is
/// shown: `(the text the prompt shows, the line typed)`. The exit code, and everything the command
/// wrote to the terminal. Unix: the terminal is a pseudo-terminal (Windows has none in the suites).
#[cfg(unix)]
fn on_a_terminal(
    world: &World,
    config: &Path,
    args: &[&str],
    answers: &[(&str, &str)],
) -> (i32, String) {
    use std::time::{Duration, Instant};
    let terminal = common::pty::Terminal::open();
    let mut cmd = world.command(Some(config), args);
    cmd.stdin(terminal.slave.try_clone().unwrap())
        .stdout(terminal.slave.try_clone().unwrap())
        .stderr(terminal.slave.try_clone().unwrap());
    let mut child = cmd.spawn().expect("the command starts");
    let until = Instant::now() + Duration::from_secs(120);
    // Each prompt is looked for after the one before it: a prompt asked again is found again.
    let mut from = 0;
    for (shown, typed) in answers {
        let found = loop {
            let text = terminal.text();
            if let Some(at) = text.get(from..).and_then(|rest| rest.find(shown)) {
                break Some(from + at + shown.len());
            }
            if Instant::now() > until || child.try_wait().unwrap().is_some() {
                break None;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let Some(end) = found else {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the prompt `{shown}` was never shown:\n{}", terminal.text());
        };
        from = end;
        terminal.type_line(typed);
    }
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the command did not end:\n{}", terminal.text());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // What the child wrote last is still on its way from the terminal.
    std::thread::sleep(Duration::from_millis(300));
    (status.code().unwrap_or(-1), terminal.text())
}

/// REQ-CLI-011 (external design §19.6): on a terminal and without `--yes`, the demo asks twice and
/// says nothing of `--yes`: the approval card is the real one and waits for the person, the
/// promotion's question waits too, and the file is fixed in the demo's own project. The terminal
/// shows a line feed as a carriage return and a line feed, which the text is compared without.
#[cfg(unix)]
#[test]
fn req_cli_011_on_a_terminal_it_asks_twice_and_the_person_answers() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    let (code, text) = on_a_terminal(
        &world,
        &config,
        &["demo"],
        &[("[a]pprove", "a"), ("[y/N]", "y")],
    );
    let text = text.replace('\r', "");
    assert_eq!(code, 0, "{text}");
    for needle in [
        "Approval required",
        "Tool         write_file",
        "Approved: the write runs in the workspace, not in your project.",
        "Write these changes to the project?",
        "1 path(s) written",
        "  Hello, world!",
        "The demo removed ",
    ] {
        assert!(text.contains(needle), "`{needle}` is not in:\n{text}");
    }
    assert!(
        !text.contains("--yes)") && !text.contains("With --yes it approves"),
        "nothing of --yes is said when the person answers:\n{text}"
    );
    assert!(demo_dirs(&world.data()).is_empty());
}

/// REQ-CLI-011: rejecting or halting at the card is a valid path: the demo says that nothing was
/// written and ends with exit 0; declining the promotion is too. In each the promotion is not
/// reached (or is not confirmed), and the directory is removed.
#[cfg(unix)]
#[test]
fn req_cli_011_rejecting_halting_or_declining_ends_the_demo_with_nothing_written() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    for (answers, said) in [
        (
            vec![("[a]pprove", "r"), ("Note for the model", "")],
            "You rejected the write, so nothing was written",
        ),
        (
            vec![("[a]pprove", "h"), ("Note for the model", "")],
            "so nothing was written: project/greeting.txt is as it was",
        ),
        (
            vec![("[a]pprove", "a"), ("[y/N]", "n")],
            "You did not promote, so project/greeting.txt is as it was",
        ),
    ] {
        let (code, text) = on_a_terminal(&world, &config, &["demo"], &answers);
        let text = text.replace('\r', "");
        assert_eq!(code, 0, "{answers:?}: {text}");
        assert!(
            text.contains("[r]eject (and halt: this profile's on_reject)"),
            "the demo's profile halts at a rejection, and the card says so: {text}"
        );
        assert!(
            text.contains(said),
            "{answers:?}: `{said}` is not in:\n{text}"
        );
        assert!(
            !text.contains("path(s) written"),
            "{answers:?}: nothing was promoted:\n{text}"
        );
        assert!(text.contains("The demo removed "), "{answers:?}: {text}");
        assert!(demo_dirs(&world.data()).is_empty(), "{answers:?}");
    }
}

/// REQ-CLI-011 (external design §19.6, "what it shows"): one sentence, once, says what the lines
/// that begin with a time are, and it comes before the first of them (and after the sentence of the
/// copy, which the first lines follow).
#[test]
fn req_cli_011_one_sentence_says_what_the_lines_with_a_time_are_before_the_first() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    let (code, stdout, stderr) = demo(&world, &config, &["--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let sentence = "The lines that begin with a time are mimlys's own record of the task";
    assert_eq!(stdout.matches(sentence).count(), 1, "once: {stdout}");
    let is_timed = |line: &str| {
        let b = line.as_bytes();
        b.len() > 9
            && b[2] == b':'
            && b[5] == b':'
            && b[8] == b' '
            && [0, 1, 3, 4, 6, 7].iter().all(|&i| b[i].is_ascii_digit())
    };
    let first_timed: usize = stdout
        .lines()
        .scan(0usize, |at, line| {
            let here = *at;
            *at += line.len() + 1;
            Some((here, line))
        })
        .find(|(_, line)| is_timed(line))
        .map(|(at, _)| at)
        .expect("the demo prints event lines");
    let said = stdout.find(sentence).unwrap();
    assert!(said < first_timed, "before the first such line: {stdout}");
    let copy = stdout.find("mimlys copies the sample project").unwrap();
    assert!(copy < said, "after the first step's sentence: {stdout}");
    // Nothing else stands between that sentence and the first of the lines.
    assert!(
        !stdout[said..first_timed]
            .lines()
            .any(|l| l.starts_with("* ")),
        "{stdout}"
    );
}

/// A configuration of the person whose fake backend proposes a write that the profile asks
/// about, and (when the model is let to propose again) says it is done. `on_reject` is the
/// profile's.
#[cfg(unix)]
fn card_config(world: &World, on_reject: &str, script: &Value) -> PathBuf {
    let path = world.dir.path().join("card-script.json");
    std::fs::write(&path, serde_json::to_string(script).unwrap()).unwrap();
    world.config(&format!(
        "[backends.default]\nkind = \"fake\"\nscript = {:?}\n[policy.profiles.workspace]\napproval_tools = [\"write_file\"]\non_reject = {on_reject:?}\n",
        path.to_string_lossy()
    ))
}

/// REQ-APR-007 (external design §10.1): the card's `[r]eject` leaves the halt to the profile's
/// `on_reject` and the card says which it does; `[h]alt` halts under both. On a terminal, as a
/// person meets it: under `continue` the model proposes again (and here says it is done), under
/// `halt` the task halts.
#[cfg(unix)]
#[test]
fn req_apr_007_the_cards_r_follows_the_profiles_on_reject_and_h_halts_under_both() {
    let script = json!([
        {"decision": "act", "tool": "write_file",
         "arguments": {"path": "notes/out.txt", "content": "hello"}},
        {"decision": "complete", "summary": "done without the write"},
    ]);
    for (on_reject, typed, says, state) in [
        (
            "continue",
            "r",
            "[r]eject (the model proposes again)",
            "completed",
        ),
        (
            "halt",
            "r",
            "[r]eject (and halt: this profile's on_reject)",
            "halted",
        ),
        (
            "continue",
            "h",
            "[r]eject (the model proposes again)",
            "halted",
        ),
        (
            "halt",
            "h",
            "[r]eject (and halt: this profile's on_reject)",
            "halted",
        ),
    ] {
        let world = World::new();
        let config = card_config(&world, on_reject, &script);
        let scope = world.scope();
        let (_, text) = on_a_terminal(
            &world,
            &config,
            &["run", "write a note", "--scope", &scope],
            &[("[a]pprove", typed), ("Note for the model", "")],
        );
        let text = text.replace('\r', "");
        assert!(
            text.contains(says),
            "{on_reject}, {typed}: the card says what r does: {text}"
        );
        let (_, list) = world.json(Some(&config), &["task", "list"]);
        assert_eq!(
            list[0]["state"], state,
            "on_reject {on_reject}, typed {typed}: {text}"
        );
        assert!(
            !scope_has(&scope, "notes/out.txt"),
            "nothing reached the project"
        );
    }
}

/// Whether `relative` exists under `scope`.
#[cfg(unix)]
fn scope_has(scope: &str, relative: &str) -> bool {
    Path::new(scope).join(relative).exists()
}

/// REQ-APR-007, REQ-TASK-015: the plan's card follows the same rule: under `continue` its `r` asks
/// for another plan (a second card, version 2); under `halt` it halts the task at once; `h` halts
/// under both.
#[cfg(unix)]
#[test]
fn req_apr_007_the_plans_card_follows_the_profiles_on_reject_too() {
    let script = json!([
        {"decision": "plan", "steps": ["read a", "write b"]},
        {"decision": "plan", "steps": ["read a only"]},
    ]);
    // (on_reject, what the first card says, whether a second card comes after `r`)
    for (on_reject, says, again) in [
        ("continue", "[r]eject (and ask for another plan)", true),
        (
            "halt",
            "[r]eject (and halt: this profile's on_reject)",
            false,
        ),
    ] {
        let world = World::new();
        let config = card_config(&world, on_reject, &script);
        let scope = world.scope();
        let mut answers = vec![("[a]pprove", "r"), ("Note for the model", "")];
        if again {
            // The second card is answered with `h`, which halts under both.
            answers.extend([("[a]pprove", "h"), ("Note for the model", "")]);
        }
        let (_, text) = on_a_terminal(
            &world,
            &config,
            &["run", "plan it", "--scope", &scope, "--plan-first"],
            &answers,
        );
        let text = text.replace('\r', "");
        assert!(text.contains(says), "{on_reject}: {text}");
        assert_eq!(
            text.contains("version 2"),
            again,
            "{on_reject}: a second plan is asked for only under continue: {text}"
        );
        let (_, list) = world.json(Some(&config), &["task", "list"]);
        assert_eq!(list[0]["state"], "halted", "{on_reject}: {text}");
    }
}

/// `mimlys demo` on a terminal until its card is shown, then `signal`; the exit code and what the
/// terminal showed. Unix.
#[cfg(unix)]
fn stopped_at_the_card(
    world: &World,
    config: &Path,
    args: &[&str],
    signal: rustix::process::Signal,
) -> (i32, String) {
    use std::time::{Duration, Instant};
    let terminal = common::pty::Terminal::open();
    let mut cmd = world.command(Some(config), args);
    cmd.stdin(terminal.slave.try_clone().unwrap())
        .stdout(terminal.slave.try_clone().unwrap())
        .stderr(terminal.slave.try_clone().unwrap());
    let mut child = cmd.spawn().expect("the command starts");
    let until = Instant::now() + Duration::from_secs(120);
    // The card is shown, and the demo waits for the person: its last words are the prompt.
    loop {
        let text = terminal.text();
        if text.contains("[a]pprove") && text.ends_with("> ") {
            break;
        }
        if child.try_wait().unwrap().is_some() || Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the card was never shown:\n{text}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = rustix::process::Pid::from_raw(i32::try_from(child.id()).unwrap()).unwrap();
    rustix::process::kill_process(pid, signal).expect("the signal");
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "the demo did not end after the signal:\n{}",
                terminal.text()
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    std::thread::sleep(Duration::from_millis(300));
    (status.code().unwrap_or(-1), terminal.text())
}

/// REQ-CLI-011, REQ-CLI-005 (external design §19.6, "a stop signal"): a stop signal at the demo's
/// card ends the demo with the exit `mimlys run` gives when stopped at a card (0), says that the task
/// was stopped (and not that it waits for a decision: its directory goes with it), removes its
/// directory, and leaves the person's store as it was. With `--keep` the directory stays, marked
/// kept, and its task waits.
#[cfg(unix)]
#[test]
fn req_cli_011_a_stop_signal_at_the_card_ends_the_demo_and_removes_its_directory() {
    use rustix::process::Signal;
    for (signal, args) in [
        (Signal::INT, vec!["demo"]),
        (Signal::TERM, vec!["demo", "--keep"]),
    ] {
        let world = World::new();
        let config = person_config(&world, &closed_url());
        person_store(&world, &config);
        let (_, tasks_before) = world.json(Some(&config), &["task", "list"]);
        let (code, text) = stopped_at_the_card(&world, &config, &args, signal);
        let text = text.replace('\r', "");
        assert_eq!(code, 0, "{args:?}: as `run` stopped at a card: {text}");
        assert!(
            text.contains(
                "The task was stopped before it ended, so nothing reached project/greeting.txt. The demo ends here."
            ),
            "{args:?}: {text}"
        );
        assert!(
            !text.contains("decide later") && !text.contains("mimlys approve"),
            "{args:?}: nothing tells the person to decide a task that is going: {text}"
        );
        assert!(!text.contains("path(s) written"), "{args:?}: {text}");
        let (_, tasks_after) = world.json(Some(&config), &["task", "list"]);
        assert_eq!(tasks_before, tasks_after, "{args:?}: the person's store");
        let dirs: Vec<String> = demo_dirs(&world.data())
            .into_iter()
            .filter(|n| !n.ends_with(".lock"))
            .collect();
        if args.contains(&"--keep") {
            assert_eq!(dirs.len(), 1, "{args:?}: the directory is kept: {dirs:?}");
            let kept = world.data().join("demo").join(&dirs[0]);
            assert!(kept.join("kept").is_file(), "{args:?}: marked kept");
            assert!(text.contains("The demo kept "), "{args:?}: {text}");
            let (_, list) = world.json(Some(&kept.join("config.toml")), &["task", "list"]);
            assert_eq!(list[0]["state"], "waiting_user", "{args:?}: {list}");
            let _ = std::fs::remove_dir_all(&kept);
        } else {
            assert!(dirs.is_empty(), "{args:?}: removed: {dirs:?}");
            assert!(text.contains("The demo removed "), "{args:?}: {text}");
        }
    }
}

/// REQ-CLI-011 (external design §19.6, `--json`): a demo that a stop signal ended says
/// `outcome: "stopped"`, not `halted`, which says that the person chose to halt at the card; the
/// exit is 0 and nothing but the one document is on standard output. The demo is held after its
/// task is made (the seam of 014e-5) and given the signal there.
#[cfg(all(unix, debug_assertions))]
#[test]
fn req_cli_011_a_demo_a_stop_signal_ended_says_stopped_in_json() {
    use std::io::Read;
    let world = World::new();
    let config = person_config(&world, &closed_url());
    let marker = world.dir.path().join("held");
    let mut cmd = world.command(Some(&config), &["demo", "--yes", "--json"]);
    cmd.env("MIMLYS_HOLD_BEFORE_FOLLOW", &marker)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().expect("the demo starts");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !marker.exists() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if !marker.exists() {
        let _ = child.kill();
        let _ = child.wait();
        panic!("the demo never reached its held point");
    }
    let pid = rustix::process::Pid::from_raw(i32::try_from(child.id()).unwrap()).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::INT).expect("the signal");
    let (mut out, mut err) = (String::new(), String::new());
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(0), "{out}\n{err}");
    let value: Value = serde_json::from_str(out.trim()).expect("one document and nothing else");
    assert_eq!(value["outcome"], "stopped", "{value}");
    assert_eq!(value["promoted"], false, "{value}");
    assert!(
        demo_dirs(&world.data()).is_empty(),
        "{:?}",
        demo_dirs(&world.data())
    );
}

/// REQ-CLI-011 (external design §19.6, `status --storage`): a demo kept with `--keep` is listed
/// as kept (path and size), not as left, in text and in `--json` (`demos_kept`, left out when
/// there is none); a demo that was killed beside it is listed as left: one of each.
#[cfg(debug_assertions)]
#[test]
fn req_cli_011_status_storage_lists_a_kept_demo_as_kept_and_a_killed_one_as_left() {
    let world = World::new();
    let config = person_config(&world, &closed_url());
    // Nothing yet: neither field.
    let (code, none) = world.json(Some(&config), &["status", "--storage"]);
    assert_eq!(code, 0, "{none}");
    assert!(
        none.get("demos_kept").is_none() && none.get("demos_left").is_none(),
        "left out when empty: {none}"
    );
    let id_of = |dir: &str| {
        Path::new(dir)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    // A kept demo.
    let (code, made) = world.json(Some(&config), &["demo", "--yes", "--keep"]);
    assert_eq!(code, 0, "{made}");
    let kept = made["demo_dir"].as_str().unwrap().to_owned();
    let (code, only_kept) = world.json(Some(&config), &["status", "--storage"]);
    assert_eq!(code, 0, "{only_kept}");
    assert_eq!(only_kept["demos_kept"].as_array().unwrap().len(), 1);
    assert_eq!(
        id_of(only_kept["demos_kept"][0]["path"].as_str().unwrap()),
        id_of(&kept)
    );
    assert!(only_kept["demos_kept"][0]["bytes"].as_u64().unwrap() > 0);
    assert!(
        only_kept.get("demos_left").is_none(),
        "a kept demo is not one that was left: {only_kept}"
    );
    // A killed demo beside it.
    let marker = world.dir.path().join("held");
    let mut first = world.command(Some(&config), &["demo", "--yes"]);
    first
        .env("MIMLYS_HOLD_BEFORE_FOLLOW", &marker)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = first.spawn().expect("the second demo starts");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !marker.exists() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(marker.exists(), "the demo reached its held point");
    child.kill().expect("the demo is killed");
    let _ = child.wait();
    let (code, both) = world.json(Some(&config), &["status", "--storage"]);
    assert_eq!(code, 0, "{both}");
    assert_eq!(both["demos_kept"].as_array().unwrap().len(), 1, "{both}");
    assert_eq!(
        id_of(both["demos_kept"][0]["path"].as_str().unwrap()),
        id_of(&kept),
        "{both}"
    );
    assert_eq!(both["demos_left"].as_array().unwrap().len(), 1, "{both}");
    let left = both["demos_left"][0]["path"].as_str().unwrap();
    assert_ne!(id_of(left), id_of(&kept), "one of each: {both}");
    let (code, text, stderr) = world.run(Some(&config), &["status", "--storage"]);
    assert_eq!(code, 0, "{text}\n{stderr}");
    let (kept_line, left_line) = (
        text.lines()
            .find(|l| l.contains("a demo that was kept is at")),
        text.lines()
            .find(|l| l.contains("a demo that was stopped left")),
    );
    assert!(
        kept_line.is_some_and(|l| l.contains(&id_of(&kept)) && !l.contains(&id_of(left))),
        "{text}"
    );
    assert!(
        left_line.is_some_and(|l| l.contains(&id_of(left)) && !l.contains(&id_of(&kept))),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&kept);
    let _ = std::fs::remove_dir_all(left);
}

// ---- init ----

/// A stand-in engine that lists `models`, and says its context is `ctx` tokens (a llama.cpp `/props`).
fn engine(models: &[&str], ctx: u64, script: Vec<Reply>) -> MockServer {
    MockServer::start(
        MockConfig {
            models: models.iter().map(|m| (*m).to_owned()).collect(),
            props: Some(json!({"default_generation_settings": {"n_ctx": ctx}, "total_slots": 1})),
            ..MockConfig::default()
        },
        script,
    )
}

/// The file `init` is to write in a world: not there, in a directory that is not there either.
fn init_path(world: &World) -> PathBuf {
    world.dir.path().join("init").join("config.toml")
}

/// `init` with `args`, writing at `path`.
fn init(world: &World, path: &Path, args: &[&str]) -> (i32, String, String) {
    let mut all = vec!["init"];
    all.extend_from_slice(args);
    world.run(Some(path), &all)
}

/// The pinned interpreter's bytes, from `MIMLYS_QJS_WASM` when CI set it, else the cache that the
/// other suites fill (`m2_demo`).
#[cfg(unix)]
fn qjs_bytes() -> Vec<u8> {
    static BYTES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BYTES
        .get_or_init(|| {
            if let Some(p) = std::env::var_os("MIMLYS_QJS_WASM") {
                return std::fs::read(p).expect("the interpreter module of MIMLYS_QJS_WASM");
            }
            let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/interpreters");
            let data = cache.join("data");
            let pinned = mimlys_exec::interpreters::pinned("javascript").unwrap();
            let module = mimlys_exec::interpreters::default_module_path(&data, pinned.sha256);
            if !module.is_file() {
                std::fs::create_dir_all(&data).unwrap();
                let config = cache.join("config.toml");
                std::fs::write(
                    &config,
                    format!(
                        "config_version = 2\n[runtime]\ndata_dir = {:?}\n[backends.default]\n",
                        data.to_string_lossy()
                    ),
                )
                .unwrap();
                let registry = common::Registry::new();
                let out = common::mimlys_in(&registry)
                    .args([
                        "--config",
                        config.to_str().unwrap(),
                        "interpreters",
                        "install",
                        "javascript",
                    ])
                    .env("MIMLYS_CONFIG", "")
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            std::fs::read(module).unwrap()
        })
        .clone()
}

/// A server that answers every request with the interpreter's module: the stand-in for the
/// download (`MIMLYS_DEBUG_INTERPRETER_URL`, absent from release builds). Its address, and how many
/// requests it got.
#[cfg(unix)]
fn interpreter_download() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/qjs.wasm", listener.local_addr().unwrap());
    let served = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = std::sync::Arc::clone(&served);
    let body = qjs_bytes();
    std::thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    (url, served)
}

/// `init` with the answers given, and the interpreter's download going to the stand-in.
#[cfg(unix)]
fn init_yes(world: &World, path: &Path, args: &[&str], download: &str) -> (i32, String, String) {
    let mut all = vec!["init"];
    all.extend_from_slice(args);
    let mut cmd = world.command(Some(path), &all);
    cmd.env("MIMLYS_DEBUG_INTERPRETER_URL", download);
    let out = common::run_bounded(&mut cmd, world.dir.path());
    (out.code(), out.stdout, out.stderr)
}

/// The decisions a probe's model makes to be classed `acts`.
#[cfg(unix)]
fn probe_script() -> Vec<Reply> {
    vec![
        Reply::Decision(json!({
            "decision": "act", "tool": "replace_in_file",
            "arguments": {"path": "probe.txt", "find": "red", "replace": "blue"},
        })),
        Reply::Decision(json!({"decision": "complete", "summary": "done"})),
    ]
}

/// REQ-CLI-012 (external design §19.6): the engine answers and lists the model: the file is written
/// with that section, the engine's context is checked against what a request needs and said when
/// it is below, the interpreter is installed from the download's stand-in, and the probe runs and
/// says its class. The file is owner-only on Unix, and `check` accepts it.
#[cfg(all(unix, debug_assertions))]
#[test]
fn req_cli_012_a_detected_engine_is_written_checked_and_probed() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let server = engine(&["test-model"], 2048, probe_script());
    let (download, served) = interpreter_download();
    let path = init_path(&world);
    let (code, stdout, stderr) = init_yes(
        &world,
        &path,
        &["--engine", "llama-server", "--url", server.url(), "--yes"],
        &download,
    );
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let mut from = 0;
    for needle in [
        "wrote ",
        "llama-server at ",
        "model test-model",
        "the engine answered and lists this model",
        "warning: the engine's context is 2048 tokens per request",
        "javascript installed at ",
        "probing backend `default`",
        "next: mimlys run",
    ] {
        from = at(&stdout, needle, from) + needle.len();
    }
    assert_eq!(
        served.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "one download"
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("config_version = 2"), "{text}");
    assert!(
        text.contains(&format!("url = \"{}\"", server.url()))
            && text.contains("model = \"test-model\""),
        "{text}"
    );
    assert!(
        !text.lines().any(|l| l.starts_with("# [backends.default]")),
        "the engine's section is the real one, not the commented: {text}"
    );
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600,
        "the file is the owner's"
    );
    let (code, checked, stderr) = world.run(Some(&path), &["check"]);
    assert_eq!(code, 0, "{checked}\n{stderr}");
    assert!(checked.contains(server.url()), "{checked}");
    // The probe was asked its fixed goal, and recorded: `status` shows the class.
    let (_, status, _) = world.run(Some(&path), &["status"]);
    assert!(status.contains("last probe: acts"), "{status}");
}

/// REQ-CLI-012: `--json` holds every field, in each of its states.
#[cfg(all(unix, debug_assertions))]
#[test]
fn req_cli_012_json_holds_every_field() {
    let world = World::new();
    let server = engine(&["test-model"], 32768, probe_script());
    let (download, _) = interpreter_download();
    let path = init_path(&world);
    let (code, stdout, stderr) = init_yes(
        &world,
        &path,
        &[
            "--json",
            "--engine",
            "ollama",
            "--url",
            server.url(),
            "--yes",
        ],
        &download,
    );
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let value: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("one JSON document ({e}): {stdout}"));
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "engine",
            "interpreter",
            "look",
            "model",
            "models_listed",
            "path",
            "probe",
            "url"
        ],
        "{value}"
    );
    assert_eq!(value["look"], "answered", "{value}");
    assert_eq!(value["engine"], "ollama", "{value}");
    assert_eq!(value["url"], server.url(), "{value}");
    assert_eq!(value["model"], "test-model", "{value}");
    assert_eq!(value["models_listed"], json!(["test-model"]), "{value}");
    assert_eq!(value["interpreter"], "installed", "{value}");
    assert_eq!(value["probe"], "acts", "{value}");
    assert_eq!(value["path"], path.to_string_lossy().as_ref(), "{value}");
}

/// REQ-CLI-012: an engine that does not answer: the file is written with the model the person
/// named, and the words say it was not checked and the probe was not run; `next` is to start the
/// engine. With no `--model` the engine's silence leaves nothing to choose from: refused, nothing
/// written.
#[cfg(all(unix, debug_assertions))]
#[test]
fn req_cli_012_an_engine_that_does_not_answer_is_said_and_the_model_is_the_persons() {
    let world = World::new();
    let url = closed_url();
    let (download, _) = interpreter_download();
    let path = init_path(&world);
    let (code, stdout, stderr) = init_yes(
        &world,
        &path,
        &[
            "--engine",
            "llama-server",
            "--url",
            &url,
            "--model",
            "mine",
            "--yes",
        ],
        &download,
    );
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("the engine did not answer, so the model name was not checked"),
        "{stdout}"
    );
    assert!(
        stdout.contains("probe        not run: the engine did not answer"),
        "{stdout}"
    );
    assert!(stdout.contains("next: start the engine"), "{stdout}");
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("model = \"mine\"")
    );
    // The same without a model to name.
    let other = world.dir.path().join("other").join("config.toml");
    let (code, stdout, stderr) = init_yes(
        &world,
        &other,
        &["--engine", "llama-server", "--url", &url, "--yes"],
        &download,
    );
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert!(
        stderr.starts_with("error (invalid_request): ") && stderr.contains("did not answer"),
        "{stderr}"
    );
    assert!(!other.exists(), "nothing was written");
}

/// REQ-CLI-012: more than one model and no `--model`: refused naming them all, nothing written, and
/// the engine was only listed (no completion was asked of it).
#[test]
fn req_cli_012_several_models_without_a_choice_are_refused_naming_them() {
    let world = World::new();
    let server = engine(&["alpha", "beta:7b"], 32768, vec![]);
    let path = init_path(&world);
    let (code, stdout, stderr) = init(
        &world,
        &path,
        &["--engine", "llama-server", "--url", server.url(), "--yes"],
    );
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    assert!(
        stderr.starts_with("error (invalid_request): ")
            && stderr.contains("alpha")
            && stderr.contains("beta:7b")
            && stderr.contains("--model NAME"),
        "{stderr}"
    );
    assert!(!path.exists(), "nothing was written");
    assert!(
        server.decision_requests().is_empty(),
        "only the listing was asked of the engine"
    );
}

/// REQ-CLI-012 (REQ-SEC-010): "none yet" writes a file whose engine section is commented out, which
/// `check` accepts; the same file with a chosen model is accepted too. Nothing is asked of any
/// engine, and no `--yes` is needed.
#[test]
fn req_cli_012_a_file_with_no_engine_yet_is_accepted_by_check() {
    let world = World::new();
    let path = init_path(&world);
    let (code, stdout, stderr) = init(&world, &path, &[]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains("wrote "), "{stdout}");
    assert!(stdout.contains("section is commented out"), "{stdout}");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("config_version = 2"), "{text}");
    let parsed: toml::Value = toml::from_str(&text).unwrap();
    assert!(
        parsed.get("backends").is_none(),
        "no engine is named: {text}"
    );
    // The file cites the published book (§22.2), not the repository (handoff 018d).
    assert!(
        text.contains("https://nabbisen.github.io/mimlys/"),
        "{text}"
    );
    assert!(
        !text.contains("https://github.com/nabbisen/mimlys"),
        "the template names the repository's address: {text}"
    );
    let (code, checked, stderr) = world.run(Some(&path), &["check"]);
    assert_eq!(code, 0, "check accepts the template: {checked}\n{stderr}");
    // The chosen form, the section the template's comment shows, uncommented.
    let named = world.dir.path().join("named").join("config.toml");
    let (code, stdout, stderr) = init(
        &world,
        &named,
        &[
            "--engine",
            "ollama",
            "--url",
            "http://127.0.0.1:11434/v1",
            "--model",
            "m:1b",
        ],
    );
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    // An engine that was not looked at is not said to be down: nothing is known of it.
    assert!(
        stdout.contains("the engine was not looked at")
            && stdout.contains("next: `mimlys status` looks at the engine")
            && !stdout.contains("start the engine"),
        "{stdout}"
    );
    let (code, checked, stderr) = world.run(Some(&named), &["check"]);
    assert_eq!(code, 0, "{checked}\n{stderr}");
    assert!(checked.contains("11434"), "{checked}");
    // The JSON of "none yet": the fields that do not apply are null or skipped.
    let json_path = world.dir.path().join("json").join("config.toml");
    let (code, value) = world.json(Some(&json_path), &["init"]);
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["engine"], "none", "{value}");
    assert_eq!(value["model"], Value::Null, "{value}");
    assert_eq!(value["url"], Value::Null, "{value}");
    assert_eq!(value["models_listed"], Value::Null, "{value}");
    assert_eq!(value["look"], "not_asked", "{value}");
    assert_eq!(value["interpreter"], "skipped", "{value}");
    assert_eq!(value["probe"], "skipped", "{value}");
}

/// REQ-CLI-012 (external design §19.6, `--json`): `look` is `not_asked` when the engine was not
/// looked at (the person named the model and agreed to no look), and `models_listed` is then null.
#[test]
fn req_cli_012_look_is_not_asked_when_the_engine_was_not_looked_at() {
    let world = World::new();
    let server = engine(&["test-model"], 32768, vec![]);
    let path = init_path(&world);
    let (code, value) = world.json(
        Some(&path),
        &[
            "init",
            "--engine",
            "llama-server",
            "--url",
            server.url(),
            "--model",
            "test-model",
        ],
    );
    assert_eq!(code, 0, "{value}");
    assert_eq!(value["look"], "not_asked", "{value}");
    assert_eq!(value["models_listed"], Value::Null, "{value}");
    assert!(
        server.requests().is_empty(),
        "an engine that was not looked at was sent nothing"
    );
}

/// REQ-CLI-012: a file that is there is never changed: a second `init` is refused, in text and in
/// `--json`, naming the file and what to do, and the bytes are what they were.
#[test]
fn req_cli_012_a_second_init_is_refused_and_the_file_is_unchanged() {
    let world = World::new();
    let path = init_path(&world);
    let (code, stdout, stderr) = init(&world, &path, &[]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    // The person edits it.
    let mut edited = std::fs::read_to_string(&path).unwrap();
    edited.push_str("# a comment of the person's\n");
    std::fs::write(&path, &edited).unwrap();
    for args in [
        &[][..],
        &["--engine", "ollama", "--model", "m", "--yes"],
        &[
            "--engine",
            "other",
            "--url",
            "http://127.0.0.1:9/v1",
            "--model",
            "m",
        ],
    ] {
        let (code, stdout, stderr) = init(&world, &path, args);
        assert_eq!(code, 1, "{args:?}: {stdout}\n{stderr}");
        assert!(
            stderr.starts_with("error (invalid_request): ")
                && stderr.contains("already a configuration file")
                && stderr.contains("never changes a file"),
            "{stderr}"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            edited,
            "{args:?}: the bytes are as they were"
        );
    }
    let (code, value) = world.json(Some(&path), &["init"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["error"]["kind"], "invalid_request", "{value}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
}

/// REQ-CLI-012 (REQ-SEC-010): `init` looks at this machine only and never writes an engine
/// elsewhere: a LAN address, a name and a public address are each refused, before anything is sent
/// or written; `localhost`, `127.x` and `::1` are accepted.
#[test]
fn req_cli_012_an_address_that_is_not_this_machines_is_refused_and_nothing_is_written() {
    let world = World::new();
    for url in [
        "http://192.168.1.20:8080/v1",
        "http://10.0.0.5:11434/v1",
        "http://example.com/v1",
        "http://[2001:db8::1]:8080/v1",
        "http://0.0.0.0:8080/v1",
    ] {
        let path = world.dir.path().join("refused").join("config.toml");
        for extra in [&["--model", "m"][..], &["--yes"]] {
            let mut args = vec!["--engine", "other", "--url", url];
            args.extend_from_slice(extra);
            let (code, stdout, stderr) = init(&world, &path, &args);
            assert_eq!(code, 1, "{url}: {stdout}\n{stderr}");
            assert!(
                stderr.starts_with("error (invalid_request): ")
                    && stderr.contains("is not on this machine"),
                "{url}: {stderr}"
            );
            assert!(!path.exists(), "{url}: nothing was written");
        }
    }
    for url in [
        "http://localhost:9/v1",
        "http://127.0.0.2:9/v1",
        "http://[::1]:9/v1",
    ] {
        let path = world.dir.path().join("accepted").join("config.toml");
        let _ = std::fs::remove_file(&path);
        let (code, stdout, stderr) = init(
            &world,
            &path,
            &["--engine", "other", "--url", url, "--model", "m"],
        );
        assert_eq!(code, 0, "{url}: {stdout}\n{stderr}");
        assert!(path.is_file(), "{url}");
    }
}

/// REQ-CLI-012: the flags that do not fit each other, or that ask for what no terminal can give,
/// are refused in words that name the flag, and nothing is written.
#[test]
fn req_cli_012_flags_that_cannot_be_answered_are_refused() {
    let world = World::new();
    let path = init_path(&world);
    for (args, said) in [
        (&["--model", "m"][..], "--engine"),
        (&["--engine", "other"], "--url"),
        (&["--engine", "llama-server"], "--model NAME"),
    ] {
        let (code, stdout, stderr) = init(&world, &path, args);
        assert_eq!(code, 1, "{args:?}: {stdout}\n{stderr}");
        assert!(
            stderr.starts_with("error (invalid_request): ") && stderr.contains(said),
            "{args:?}: {stderr}"
        );
        assert!(!path.exists(), "{args:?}: nothing was written");
    }
}

/// REQ-CLI-012 (external design §19.6, "The questions"): on a terminal and with no flags, init asks
/// in the order of the design: which engine, the address of another server (an address that is not
/// this machine's is said and asked again), whether to look, which model (one listed is confirmed),
/// whether to install the interpreter, whether to check the model. Each answer is what the file and
/// the words then show: "no" to the interpreter installs nothing and says so, "yes" to the check
/// runs the probe.
#[cfg(unix)]
#[test]
fn req_cli_012_on_a_terminal_it_asks_in_order_and_the_answers_are_what_is_written() {
    let world = World::new();
    let server = engine(&["test-model"], 32768, probe_script());
    let path = init_path(&world);
    let (code, text) = on_a_terminal(
        &world,
        &path,
        &["init"],
        &[
            ("Choose 1 to 4", "3"),
            ("Address of the server", "http://192.168.1.2:80/v1"),
            ("Address of the server", server.url()),
            ("Look for the engine at", "y"),
            ("The engine lists one model", "y"),
            ("Install the JavaScript interpreter now?", "n"),
            ("Check that the model acts?", "y"),
        ],
    );
    let text = text.replace('\r', "");
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("192.168.1.2") && text.contains("is not on this machine"),
        "the address that is not this machine's is said, and asked again:\n{text}"
    );
    for needle in [
        "wrote ",
        "the engine answered and lists this model",
        "backend `default`: acts",
        "next: mimlys run",
    ] {
        assert!(text.contains(needle), "`{needle}` is not in:\n{text}");
    }
    assert!(
        !text.contains("downloading"),
        "the interpreter was declined:\n{text}"
    );
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(
        file.contains(&format!("url = \"{}\"", server.url()))
            && file.contains("model = \"test-model\""),
        "{file}"
    );
    assert!(
        !server.requests().is_empty(),
        "the engine was looked at, as agreed"
    );
}

/// REQ-CLI-012 (REQ-SEC-010): a "no" to looking sends nothing to the engine: no request of any
/// kind reaches it, the model is the one the person types, the probe is not offered, and the file
/// says so. "None yet" at the first question writes the template and asks nothing else.
#[cfg(unix)]
#[test]
fn req_cli_012_declining_the_look_sends_nothing_and_none_yet_asks_nothing_more() {
    let world = World::new();
    let server = engine(&["test-model"], 32768, vec![]);
    let path = init_path(&world);
    let (code, text) = on_a_terminal(
        &world,
        &path,
        &["init"],
        &[
            ("Choose 1 to 4", "3"),
            ("Address of the server", server.url()),
            ("Look for the engine at", "n"),
            ("Model name, as the engine names it", "mine"),
            ("Install the JavaScript interpreter now?", "n"),
        ],
    );
    let text = text.replace('\r', "");
    assert_eq!(code, 0, "{text}");
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("model = \"mine\""),
        "{text}"
    );
    assert!(
        !text.contains("Check that the model acts?"),
        "the probe is offered only to an engine that answered:\n{text}"
    );
    assert!(
        server.requests().is_empty(),
        "nothing was sent to an engine the person did not agree to look at: {:?}",
        server.requests().len()
    );
    // None yet.
    let none = world.dir.path().join("none").join("config.toml");
    let (code, text) = on_a_terminal(&world, &none, &["init"], &[("Choose 1 to 4", "4")]);
    let text = text.replace('\r', "");
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("section is commented out"), "{text}");
    let parsed: toml::Value = toml::from_str(&std::fs::read_to_string(&none).unwrap()).unwrap();
    assert!(parsed.get("backends").is_none());
}

/// REQ-CLI-012 (external design §19.6, `--json`): `look` is `no_answer` for an engine that was
/// looked at and did not answer (and `models_listed` is null); it is not `not_asked`.
#[cfg(all(unix, debug_assertions))]
#[test]
fn req_cli_012_look_says_no_answer_for_an_engine_that_did_not_answer() {
    let world = World::new();
    let (download, _) = interpreter_download();
    let url = closed_url();
    let path = init_path(&world);
    let (code, stdout, stderr) = init_yes(
        &world,
        &path,
        &[
            "--json",
            "--engine",
            "llama-server",
            "--url",
            &url,
            "--model",
            "mine",
            "--yes",
        ],
        &download,
    );
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let value: Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("one JSON document ({e}): {stdout}"));
    assert_eq!(value["look"], "no_answer", "{value}");
    assert_eq!(value["models_listed"], Value::Null, "{value}");
}

/// The requests a stand-in engine was sent, as `METHOD /path` lines.
#[cfg(unix)]
fn sent_to(server: &MockServer) -> Vec<String> {
    server.requests().into_iter().map(|r| r.line).collect()
}

/// What `init` asks on a terminal, to look and to install nothing and probe nothing.
#[cfg(unix)]
fn look_but_do_not_probe(server: &MockServer) -> [(&str, &str); 6] {
    [
        ("Choose 1 to 4", "3"),
        ("Address of the server", server.url()),
        ("Look for the engine at", "y"),
        ("The engine lists one model", "y"),
        ("Install the JavaScript interpreter now?", "n"),
        ("Check that the model acts?", "n"),
    ]
}

/// REQ-CLI-012 (external design §19.6, "looking"): on a terminal, "yes" to the look and "no" to the
/// probe sends the engine `GET` requests only. A llama-server's look is the listing and its
/// `/props`; no completion is asked, the transport is not settled, and the engine's context, which
/// the look read, is still checked against the need and said.
#[cfg(unix)]
#[test]
fn req_cli_012_a_look_without_the_probe_sends_get_requests_only() {
    let world = World::new();
    let server = engine(&["test-model"], 2048, vec![]);
    let path = init_path(&world);
    let (code, text) = on_a_terminal(&world, &path, &["init"], &look_but_do_not_probe(&server));
    let text = text.replace('\r', "");
    assert_eq!(code, 0, "{text}");
    let sent = sent_to(&server);
    assert!(
        sent.iter().any(|l| l.starts_with("GET /v1/models")),
        "the engine was looked at: {sent:?}"
    );
    assert!(
        sent.iter().all(|l| l.starts_with("GET ")),
        "a look sends GET only, no completion: {sent:?}"
    );
    assert!(
        text.contains("warning: the engine's context is 2048 tokens per request"),
        "the context the look read is checked: {text}"
    );
    assert!(!text.contains("probing backend"), "{text}");
}

/// REQ-CLI-012: as above for an engine that answers as Ollama's: the look reads the Modelfile's
/// context with `POST /api/show` (which loads nothing) and asks for no completion, so the model
/// is not loaded by it; the warning names Ollama's remedy.
#[cfg(unix)]
#[test]
fn req_cli_012_a_look_at_ollama_asks_for_no_completion() {
    let world = World::new();
    let server = MockServer::start(
        MockConfig {
            tools: mimlys_model::mock::ToolsSupport::Accept,
            api_show: Some(json!({"parameters": "num_ctx 1024\n"})),
            ps: Some(json!({"models": []})),
            ..MockConfig::default()
        },
        vec![],
    );
    let path = init_path(&world);
    let (code, text) = on_a_terminal(&world, &path, &["init"], &look_but_do_not_probe(&server));
    let text = text.replace('\r', "");
    assert_eq!(code, 0, "{text}");
    let sent = sent_to(&server);
    assert!(
        !sent.iter().any(|l| l.contains("/chat/completions")),
        "no completion request: {sent:?}"
    );
    assert!(
        sent.iter()
            .all(|l| l.starts_with("GET ") || l.starts_with("POST /api/show")),
        "{sent:?}"
    );
    assert!(
        text.contains("warning: the engine's context is 1024 tokens per request")
            && text.contains("num_ctx"),
        "{text}"
    );
}

/// REQ-CLI-012: with `--yes` the only completion requests the engine gets are the probe's: as many
/// as `mimlys model probe` itself sends to an engine of the same behaviour, and none from the look
/// or from the context warning that follows the file.
#[cfg(all(unix, debug_assertions))]
#[test]
fn req_cli_012_with_yes_the_only_completions_are_the_probes() {
    let completions = |server: &MockServer| {
        sent_to(server)
            .iter()
            .filter(|l| l.starts_with("POST") && l.contains("/chat/completions"))
            .count()
    };
    let world = World::new();
    let (download, _) = interpreter_download();
    // `init --yes`.
    let first = engine(&["test-model"], 2048, probe_script());
    let (code, stdout, stderr) = init_yes(
        &world,
        &init_path(&world),
        &["--engine", "llama-server", "--url", first.url(), "--yes"],
        &download,
    );
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains("backend `default`: acts"), "{stdout}");
    let in_init = completions(&first);
    // `model probe` alone, on a file that `init` wrote without looking or probing.
    let second = engine(&["test-model"], 2048, probe_script());
    let other = world.dir.path().join("other").join("config.toml");
    let (code, stdout, stderr) = init(
        &world,
        &other,
        &[
            "--engine",
            "llama-server",
            "--url",
            second.url(),
            "--model",
            "test-model",
        ],
    );
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(second.requests().is_empty(), "nothing was looked at");
    let (code, stdout, stderr) = world.run(Some(&other), &["model", "probe"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let alone = completions(&second);
    assert!(alone > 0, "the probe asks for completions");
    assert_eq!(
        in_init, alone,
        "init --yes asked for no completion beyond the probe's own"
    );
}

/// REQ-CLI-012 (external design §19.6, "the engine's context"): an engine that reports its context
/// only once the model is loaded says nothing at the look; after the probe the person agreed to,
/// which loaded the model, a look again reads it and the gap is named. Said once, after the probe.
#[cfg(all(unix, debug_assertions))]
#[test]
fn req_cli_012_a_context_that_only_a_loaded_model_reports_is_read_after_the_probe() {
    let world = World::new();
    let (download, _) = interpreter_download();
    let server = MockServer::start(
        MockConfig {
            tools: mimlys_model::mock::ToolsSupport::Accept,
            ps: Some(json!({"models": []})),
            ps_after_decision: Some(json!({"models": [
                {"name": "test-model", "model": "test-model", "context_length": 1024}
            ]})),
            ..MockConfig::default()
        },
        probe_script(),
    );
    let (code, stdout, stderr) = init_yes(
        &world,
        &init_path(&world),
        &["--engine", "ollama", "--url", server.url(), "--yes"],
        &download,
    );
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let warning = "warning: the engine's context is 1024 tokens per request";
    assert_eq!(stdout.matches(warning).count(), 1, "said once: {stdout}");
    let probed = at(&stdout, "backend `default`", 0);
    assert!(
        stdout.find(warning).unwrap() > probed,
        "after the probe, which loaded the model: {stdout}"
    );
}

// ---- the transcript ----

/// What the commands of the first hour say, as a runner shows it, for the review of handoff 018b:
/// run by CI with `MIMLYS_TEST_TRANSCRIPT=1` and `-- --nocapture`, and it does nothing otherwise.
/// It judges nothing (every verdict is a test above); it prints. Each block is `=== title`, the
/// command, what it wrote to standard output and to standard error, and its exit code. The
/// answers of `--yes` that install and probe are Unix's (see the header); Windows prints the
/// flags that write the file alone.
#[test]
fn a_transcript_of_the_first_hour_for_the_review() {
    if std::env::var_os("MIMLYS_TEST_TRANSCRIPT").is_none() {
        return;
    }
    fn show(title: &str, args: &[&str], result: &(i32, String, String)) {
        println!("=== {title}");
        println!("$ mimlys {}", args.join(" "));
        println!("--- standard output\n{}", result.1);
        println!("--- standard error\n{}", result.2);
        println!("--- exit {}\n", result.0);
    }
    let world = World::new();
    let config = person_config(&world, &closed_url());
    for (title, args) in [
        ("demo --yes", &["demo", "--yes"][..]),
        ("demo --yes --json", &["--json", "demo", "--yes"]),
        ("demo, no terminal and no --yes", &["demo"]),
    ] {
        show(title, args, &world.run(Some(&config), args));
    }
    // A kept demo, and what `status --storage` says of it.
    let keep = ["demo", "--yes", "--keep"];
    let kept = world.run(Some(&config), &keep);
    show("demo --yes --keep", &keep, &kept);
    for args in [
        &["status", "--storage"][..],
        &["--json", "status", "--storage"],
    ] {
        let storage: Vec<&str> = args.to_vec();
        show(
            "status --storage, with a demo kept",
            &storage,
            &world.run(Some(&config), &storage),
        );
    }
    if let Some(dir) = serde_json::from_str::<Value>(
        &world
            .run(Some(&config), &["--json", "status", "--storage"])
            .1,
    )
    .ok()
    .and_then(|v| v["demos_kept"][0]["path"].as_str().map(PathBuf::from))
    {
        let _ = std::fs::remove_dir_all(dir);
    }
    // A stop signal at the demo's card (Unix).
    #[cfg(unix)]
    {
        let (code, text) =
            stopped_at_the_card(&world, &config, &["demo"], rustix::process::Signal::INT);
        println!("=== demo, stopped at the card by SIGINT");
        println!("$ mimlys demo   (on a terminal; SIGINT sent when the card is shown)");
        println!("--- the terminal\n{}", text.replace('\r', ""));
        println!("--- exit {code}\n");
    }
    let print_file = |path: &Path| {
        println!(
            "--- the file {}\n{}",
            path.display(),
            std::fs::read_to_string(path).unwrap()
        );
    };
    // Detected.
    #[cfg(unix)]
    {
        let server = engine(&["test-model"], 2048, probe_script());
        let (download, _) = interpreter_download();
        let path = init_path(&world);
        let args = [
            "init",
            "--engine",
            "llama-server",
            "--url",
            server.url(),
            "--yes",
        ];
        show(
            "init, the engine detected",
            &args,
            &init_yes(&world, &path, &args[1..], &download),
        );
        print_file(&path);
        let path = world.dir.path().join("json").join("config.toml");
        let second = engine(&["test-model"], 32768, probe_script());
        let args = [
            "--json",
            "--engine",
            "ollama",
            "--url",
            second.url(),
            "--yes",
        ];
        let mut shown = vec!["init"];
        shown.extend_from_slice(&args);
        show(
            "init --json, the engine detected",
            &shown,
            &init_yes(&world, &path, &args, &download),
        );
        // Not reached.
        let url = closed_url();
        let path = world.dir.path().join("unreached").join("config.toml");
        let args = [
            "init",
            "--engine",
            "llama-server",
            "--url",
            &url,
            "--model",
            "mine",
            "--yes",
        ];
        show(
            "init, the engine not reached",
            &args,
            &init_yes(&world, &path, &args[1..], &download),
        );
        let path = world.dir.path().join("unreached-json").join("config.toml");
        let args = [
            "--json",
            "--engine",
            "llama-server",
            "--url",
            &url,
            "--model",
            "mine",
            "--yes",
        ];
        let mut shown = vec!["init"];
        shown.extend_from_slice(&args);
        show(
            "init --json, the engine not reached",
            &shown,
            &init_yes(&world, &path, &args, &download),
        );
    }
    // Not looked at: the person named the model and agreed to no look.
    {
        let quiet = engine(&["test-model"], 32768, vec![]);
        let path = world.dir.path().join("not-asked").join("config.toml");
        let args = [
            "--json",
            "init",
            "--engine",
            "llama-server",
            "--url",
            quiet.url(),
            "--model",
            "test-model",
        ];
        show(
            "init --json, the engine not looked at",
            &args,
            &world.run(Some(&path), &args),
        );
    }
    #[cfg(not(unix))]
    {
        let server = engine(&["test-model"], 2048, vec![]);
        let path = init_path(&world);
        let args = [
            "init",
            "--engine",
            "llama-server",
            "--url",
            server.url(),
            "--model",
            "test-model",
        ];
        show(
            "init, the model named (no --yes: nothing is installed or probed here)",
            &args,
            &init(&world, &path, &args[1..]),
        );
        print_file(&path);
        let url = closed_url();
        let path = world.dir.path().join("unreached").join("config.toml");
        let args = [
            "init",
            "--engine",
            "llama-server",
            "--url",
            &url,
            "--model",
            "mine",
        ];
        show(
            "init, the engine not reached (not looked at: no --yes)",
            &args,
            &init(&world, &path, &args[1..]),
        );
    }
    // None yet.
    let path = world.dir.path().join("none").join("config.toml");
    show("init, none yet", &["init"], &init(&world, &path, &[]));
    print_file(&path);
    show(
        "init --json, none yet",
        &["--json", "init"],
        &world.run(
            Some(&world.dir.path().join("none-json").join("config.toml")),
            &["--json", "init"],
        ),
    );
    // Refused.
    show("init, a second time", &["init"], &init(&world, &path, &[]));
    let refused = world.dir.path().join("refused").join("config.toml");
    let args = [
        "init",
        "--engine",
        "other",
        "--url",
        "http://192.168.1.20:8080/v1",
        "--model",
        "m",
    ];
    show(
        "init, an address that is not this machine's",
        &args,
        &init(&world, &refused, &args[1..]),
    );
    let several = engine(&["alpha", "beta:7b"], 32768, vec![]);
    let args = [
        "init",
        "--engine",
        "llama-server",
        "--url",
        several.url(),
        "--yes",
    ];
    show(
        "init, several models and no --model",
        &args,
        &init(&world, &refused, &args[1..]),
    );
}

/// A task made under the person's own profile `scribe`, waiting at its card (`run` without a
/// terminal stops there), and then the configuration without that profile. Returns the task's id
/// and the configuration that no longer has it. The commands are run by hand, not through the
/// suite's served hook: a daemon started on the configuration that has the profile is not the one
/// that the card is to be read against.
#[cfg(unix)]
fn waiting_under_a_profile_that_is_then_removed(
    world: &World,
    script: &Value,
    run_args: &[&str],
) -> (String, PathBuf) {
    let path = world.dir.path().join("card-script.json");
    std::fs::write(&path, serde_json::to_string(script).unwrap()).unwrap();
    let head = format!(
        "[backends.default]\nkind = \"fake\"\nscript = {:?}\n",
        path.to_string_lossy()
    );
    let with = world.config(&format!(
        "{head}[policy.profiles.scribe]\ntools = [\"write_file\", \"read_file\"]\napproval_tools = [\"write_file\"]\n"
    ));
    let scope = world.scope();
    let mut args = vec!["run", "do it", "--scope", &scope, "--profile", "scribe"];
    args.extend_from_slice(run_args);
    let made = world.command(Some(&with), &args).output().unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let listed = world
        .command(Some(&with), &["--json", "task", "list"])
        .output()
        .unwrap();
    let list: Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(list[0]["state"], "waiting_user", "{list}");
    let id = list[0]["task_id"].as_str().unwrap().to_owned();
    (id, world.config(&head))
}

/// REQ-APR-007 (external design §10.1): the card the follower puts to a person for a task whose
/// profile the configuration no longer has says `[r]eject` and nothing of what it does (neither
/// that the model proposes again nor that it halts): the runtime refuses a rejection of that task,
/// and the person who types `r` is told so, naming the profile; the task stays waiting. The card
/// is reached by `grant`, which follows the task it grants to. Unix: it is met on a terminal.
#[cfg(unix)]
#[test]
fn req_apr_007_the_followers_card_for_a_profile_the_configuration_no_longer_has_makes_no_claim() {
    let world = World::new();
    let script = json!([
        {"decision": "act", "tool": "write_file",
         "arguments": {"path": "notes/out.txt", "content": "hello"}},
        {"decision": "complete", "summary": "done"},
    ]);
    let (id, config) = waiting_under_a_profile_that_is_then_removed(&world, &script, &[]);
    let (code, text) = on_a_terminal(
        &world,
        &config,
        &["grant", &id, "tool", "read_file"],
        &[("[a]pprove", "r"), ("Note for the model", "")],
    );
    let text = text.replace('\r', "");
    assert!(
        text.contains("   [r]eject   [h]alt (reject and halt)   "),
        "[r]eject with no parenthesis: {text}"
    );
    assert!(!text.contains("the model proposes again"), "{text}");
    assert!(!text.contains("this profile's on_reject"), "{text}");
    assert_ne!(code, 0, "the rejection was refused: {text}");
    assert!(
        text.contains("invalid_request") && text.contains("profile scribe is not in the policy"),
        "{text}"
    );
    let (_, list) = world.json(Some(&config), &["task", "list"]);
    assert_eq!(list[0]["state"], "waiting_user", "{text}");
}

/// REQ-APR-007, REQ-TASK-015: the plan's card, too, says `[r]eject` and nothing of what it does,
/// for a task whose profile the configuration no longer has; a rejection of it is refused.
#[cfg(unix)]
#[test]
fn req_apr_007_the_plans_card_for_a_profile_the_configuration_no_longer_has_makes_no_claim() {
    let world = World::new();
    let script = json!([
        {"decision": "plan", "steps": ["read a", "write b"]},
        {"decision": "plan", "steps": ["read a only"]},
    ]);
    let (id, config) =
        waiting_under_a_profile_that_is_then_removed(&world, &script, &["--plan-first"]);
    let (code, text) = on_a_terminal(
        &world,
        &config,
        &["grant", &id, "tool", "read_file"],
        &[("[a]pprove", "r"), ("Note for the model", "")],
    );
    let text = text.replace('\r', "");
    assert!(
        text.contains("   [r]eject   [h]alt (reject and halt)   "),
        "[r]eject with no parenthesis: {text}"
    );
    assert!(!text.contains("another plan"), "{text}");
    assert!(!text.contains("this profile's on_reject"), "{text}");
    assert_ne!(code, 0, "the rejection was refused: {text}");
    assert!(
        text.contains("invalid_request") && text.contains("profile scribe is not in the policy"),
        "{text}"
    );
    assert!(
        !text.contains("version 2"),
        "no second plan was asked for: {text}"
    );
    let (_, list) = world.json(Some(&config), &["task", "list"]);
    assert_eq!(list[0]["state"], "waiting_user", "{text}");
}
