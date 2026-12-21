//! `status` opens with whether a task can run now (REQ-CLI-010; external design §19.2; RFC 018,
//! handoff 018a item 3), and a command that finds no configuration file says where it looked
//! (item 4). Each reason is met in a world of its own: `HOME`, `XDG_*`, `APPDATA` and
//! `LOCALAPPDATA` name an empty scratch directory (`common::world`), on every platform CI runs.
//! With `MIMLYS_TEST_SERVED=1` the daemon of the world is started first and `status` answers as
//! the daemon's client; the store's holder, which is the daemon, is then not a reason.

use mimlys_model::mock::{MockConfig, MockServer};
use std::path::Path;

mod common;
use common::world::{World, closed_url};

/// The daemon of a world, started for the suite served and stopped when the test ends. The
/// suite's own hook serves a command that writes and ends that daemon with the command, so a
/// reader (`status`) never meets one there: a test that wants `status` as the daemon's client
/// starts its own, as the suites of the daemon do.
struct Daemon<'a> {
    world: &'a World,
    config: std::path::PathBuf,
}

impl Drop for Daemon<'_> {
    fn drop(&mut self) {
        let _ = self.world.run(Some(&self.config), &["daemon", "stop"]);
    }
}

/// Starts the world's daemon when the suite is served (`MIMLYS_TEST_SERVED=1`), and does nothing
/// embedded.
fn serve<'a>(world: &'a World, config: &Path) -> Option<Daemon<'a>> {
    if !common::served::enabled() {
        return None;
    }
    let mut cmd = world.command(Some(config), &["daemon", "start"]);
    // A daemon a test leaves ends by itself.
    cmd.env("MIMLYS_DAEMON_IDLE_MS", "60000");
    let out = common::run_bounded(&mut cmd, world.dir.path());
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    Some(Daemon {
        world,
        config: config.to_path_buf(),
    })
}

/// When the suite is served, `status` is the daemon's client (`mode: served`).
fn assert_mode(stdout: &str) {
    if common::served::enabled() {
        assert!(
            stdout.contains("mode: served"),
            "the suite is served and the daemon answers:\n{stdout}"
        );
    }
}

/// The lines of the text status.
fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

/// REQ-CLI-010 (handoff 018a, Tests): in an empty home, with no configuration, a task cannot run:
/// `ready: no`, `no_backend`, with the path mimlys looked at, in text and in `--json`; the fake
/// backend without a script says `no script`, never `unreachable`; `check` names the same path.
#[test]
fn req_cli_010_an_empty_home_is_not_ready_for_want_of_a_model_and_names_the_path() {
    let world = World::new();
    let path = world.default_config_path().display().to_string();
    let (code, stdout, stderr) = world.run(None, &["status"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let all = lines(&stdout);
    assert!(
        all[0].starts_with("ready: no (") && all[0].contains("no model is configured"),
        "the first line says whether a task can run: {stdout}"
    );
    assert_eq!(
        all[1], "next: run `mimlys init`: it writes a configuration for your model",
        "with no file the step is `mimlys init`: {stdout}"
    );
    let want = format!("configuration: built-in defaults (no file at {path})");
    assert!(all.contains(&want.as_str()), "{want}\n{stdout}");
    let backend = all
        .iter()
        .find(|l| l.starts_with("backend ") && l.contains("default:"))
        .unwrap_or_else(|| panic!("no backend line:\n{stdout}"));
    assert!(
        backend.contains("; no script") && !backend.contains("unreachable"),
        "{backend}"
    );
    let (code, status) = world.json(None, &["status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["ready"], false, "{status}");
    assert_eq!(status["reason"], "no_backend", "{status}");
    assert!(
        status["next"].as_str().unwrap().contains("`mimlys init`"),
        "{status}"
    );
    // The recorded detail of the backend is as it was.
    assert_eq!(status["backends"][0]["detail"], "no_script", "{status}");
    // `check` says where it looked as well.
    let (code, stdout, stderr) = world.run(None, &["check"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains(&want), "{want}\n{stdout}");
}

/// REQ-CLI-010: a fake backend with its script is ready, and says what to run; the headline comes
/// before every other line, embedded and served.
#[test]
fn req_cli_010_a_fake_backend_with_its_script_is_ready() {
    let world = World::new();
    let config = world.with_script();
    let _daemon = serve(&world, &config);
    let (code, stdout, stderr) = world.run(Some(&config), &["status"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let all = lines(&stdout);
    assert_eq!(all[0], "ready: yes", "{stdout}");
    assert!(
        all[1].starts_with("next: ") && all[1].contains("mimlys run"),
        "{stdout}"
    );
    assert_mode(&stdout);
    let (code, status) = world.json(Some(&config), &["status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["ready"], true, "{status}");
    assert!(status.get("reason").is_none(), "{status}");
    assert!(status["next"].as_str().unwrap().contains("mimlys run"));
    // The fields the 0.14 status had are still there, but `backend`, removed in 0.16 (read
    // `backends`, `default` first).
    for key in ["backends", "mode", "store", "version", "data_dir"] {
        assert!(status.get(key).is_some(), "{key} in {status}");
    }
    assert!(status.get("backend").is_none(), "{status}");
}

/// REQ-CLI-010: a backend on a closed loopback port is `backend_unavailable`, and the headline
/// names the URL it tried; the step names the key to correct.
#[test]
fn req_cli_010_an_engine_that_does_not_answer_is_named_with_its_url() {
    let world = World::new();
    let url = closed_url();
    let config = world.with_engine(&url, "small");
    let _daemon = serve(&world, &config);
    let (code, stdout, stderr) = world.run(Some(&config), &["status"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert_mode(&stdout);
    let all = lines(&stdout);
    assert_eq!(
        all[0],
        format!("ready: no (the engine at {url} does not answer)"),
        "{stdout}"
    );
    assert_eq!(
        all[1],
        "next: start the engine, or correct `url` in [backends.default] (`mimlys check` shows the file)"
    );
    let (code, status) = world.json(Some(&config), &["status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["ready"], false);
    assert_eq!(status["reason"], "backend_unavailable", "{status}");
}

/// REQ-CLI-010: an engine that answers and lists other models is `model_not_listed`, and the step
/// names those it lists.
#[test]
fn req_cli_010_a_model_the_engine_does_not_list_names_the_models_it_lists() {
    let world = World::new();
    let engine = MockServer::start(
        MockConfig {
            models: vec!["alpha".into(), "beta:7b".into()],
            ..MockConfig::default()
        },
        vec![],
    );
    let config = world.with_engine(engine.url(), "gamma");
    let daemon = serve(&world, &config);
    let (code, stdout, stderr) = world.run(Some(&config), &["status"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert_mode(&stdout);
    let all = lines(&stdout);
    assert!(
        all[0].starts_with("ready: no (") && all[0].contains("`gamma`"),
        "{stdout}"
    );
    assert!(all[1].contains("alpha, beta:7b"), "{stdout}");
    let (code, status) = world.json(Some(&config), &["status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["reason"], "model_not_listed", "{status}");
    assert!(status["next"].as_str().unwrap().contains("alpha, beta:7b"));
    // The engine lists the model that is configured: ready.
    // (The file is written again, so a daemon started on the first one would run another
    // configuration, which is its own reason, `daemon_differs`: the new file gets its own daemon.)
    drop(daemon);
    let listed = world.with_engine(engine.url(), "alpha");
    let _daemon = serve(&world, &listed);
    let (code, status) = world.json(Some(&listed), &["status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["ready"], true, "{status}");
}

/// REQ-CLI-010: a configuration that does not load is `configuration_invalid`: `status` still opens
/// with the headline, then ends with the error and exit code 1, as it did; in `--json` the one
/// document is the error with `ready`, `reason` and `next` beside it.
#[test]
fn req_cli_010_a_configuration_that_does_not_load_is_the_first_reason() {
    let world = World::new();
    let config = world.config("no_such_key = 1\n");
    let (code, stdout, stderr) = world.run(Some(&config), &["status"]);
    assert_eq!(code, 1, "{stdout}\n{stderr}");
    let all = lines(&stdout);
    assert_eq!(
        all[0],
        format!(
            "ready: no (the configuration at {} does not load)",
            config.display()
        ),
        "{stdout}"
    );
    // Handoff 018a-4: one sentence that is true in the text, where the error follows, and in
    // `--json`, where nothing is below it.
    let next = format!(
        "correct {} as the error says (`mimlys check` shows it again)",
        config.display()
    );
    assert_eq!(all[1], format!("next: {next}"), "{stdout}");
    assert!(
        common::error_line(&stderr).starts_with("error (invalid_request): "),
        "{stderr}"
    );
    let (code, value) = world.json(Some(&config), &["status"]);
    assert_eq!(code, 1, "{value}");
    assert_eq!(value["ready"], false, "{value}");
    assert_eq!(value["reason"], "configuration_invalid", "{value}");
    assert_eq!(value["next"], next.as_str(), "{value}");
    assert!(!next.contains("below"));
    // The report of its own carries the error object beside it (handoff 018a-4, item 4).
    assert_eq!(value["error"]["kind"], "invalid_request", "{value}");
    assert!(value["error"]["message"].is_string(), "{value}");
    assert!(
        value["error"]["detail"].get("parameter").is_some(),
        "{value}"
    );
    // Every other command reports an invalid configuration as before: the error alone.
    let (code, value) = world.json(Some(&config), &["task", "list"]);
    assert_eq!(code, 1, "{value}");
    assert!(value.get("ready").is_none(), "{value}");
}

/// REQ-CLI-010: another embedded runtime that holds the store makes `status` say `store_in_use`,
/// naming its pid (here this process, which holds the store as a runtime does), and nothing else is
/// wrong; when it lets go, a task can run.
#[test]
fn req_cli_010_a_store_held_by_another_runtime_is_the_last_reason() {
    let world = World::new();
    let config = world.with_script();
    let holder = mimlys_persist::open(&world.data()).expect("this test holds the store");
    let pid = std::process::id();
    let (code, stdout, stderr) = world.run(Some(&config), &["status"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let all = lines(&stdout);
    assert_eq!(
        all[0],
        format!("ready: no (runtime {pid} of yours holds the store)"),
        "{stdout}"
    );
    assert!(all[1].contains(&format!("runtime {pid}")), "{stdout}");
    let (code, status) = world.json(Some(&config), &["status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["ready"], false);
    assert_eq!(status["reason"], "store_in_use", "{status}");
    drop(holder);
    let (code, status) = world.json(Some(&config), &["status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["ready"], true, "{status}");
}

/// REQ-CLI-010: the reasons are decided in the design's order through the binary too: an engine
/// that does not answer is reported before the store another runtime holds.
#[test]
fn req_cli_010_an_engine_that_does_not_answer_comes_before_a_held_store() {
    let world = World::new();
    let config = world.with_engine(&closed_url(), "small");
    let _holder = mimlys_persist::open(&world.data()).expect("this test holds the store");
    let (code, status) = world.json(Some(&config), &["status"]);
    assert_eq!(code, 0, "{status}");
    assert_eq!(status["reason"], "backend_unavailable", "{status}");
}
