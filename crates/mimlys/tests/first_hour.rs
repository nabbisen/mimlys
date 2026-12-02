//! `mimlys demo` and `mimlys init` (REQ-CLI-011; RFC 018 decision 5; external design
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

use mimlys_model::mock::{MockConfig, MockServer};
use serde_json::Value;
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
        "task.created",
        "A model decides each step",
        "The plan, as mimlys keeps it:",
        "1. \"read greeting.txt\"",
        "Then it reads the file",
        "Then it proposes to write the corrected file",
        "Approval required",
        "Tool         write_file",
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

/// REQ-CLI-011 (external design §19.6, "nothing of yours is touched"): the person's store, their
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
    for (shown, typed) in answers {
        while !terminal.text().contains(shown) && Instant::now() < until {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if !terminal.text().contains(shown) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the prompt `{shown}` was never shown:\n{}", terminal.text());
        }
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
