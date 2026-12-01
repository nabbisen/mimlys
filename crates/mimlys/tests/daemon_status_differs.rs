//! `status`'s sixth reason, `daemon_differs` (REQ-CLI-010; external design §19.2; RFC 018, handoff
//! 018a-4): a daemon serves this data directory and would refuse this client's requests that
//! change state, because it runs another version or another configuration (or another secret:
//! the hello says it the same way, `daemon_refusals`). `next` is `mimlys daemon restart`. The
//! suite is the daemon's own: each test starts the daemon it needs, on every platform.

use serde_json::Value;
use std::path::Path;

mod common;
use common::world::World;

/// The world's daemon, stopped when the test ends (with the variable of a secret it was started
/// with, which a configuration that names one needs to load).
struct Daemon<'a> {
    world: &'a World,
    config: std::path::PathBuf,
    secret: Option<(&'static str, &'static str)>,
}

impl Drop for Daemon<'_> {
    fn drop(&mut self) {
        let mut cmd = self.world.command(Some(&self.config), &["daemon", "stop"]);
        if let Some((key, value)) = self.secret {
            cmd.env(key, value);
        }
        let _ = common::run_bounded(&mut cmd, self.world.dir.path());
    }
}

fn start<'a>(world: &'a World, config: &Path) -> Daemon<'a> {
    start_with_secret(world, config, None)
}

/// A daemon started with the variable of a secret set to `secret`'s value.
fn start_with_secret<'a>(
    world: &'a World,
    config: &Path,
    secret: Option<(&'static str, &'static str)>,
) -> Daemon<'a> {
    let mut cmd = world.command(Some(config), &["daemon", "start"]);
    // A daemon a test leaves ends by itself.
    cmd.env("MIMLYS_DAEMON_IDLE_MS", "60000");
    if let Some((key, value)) = secret {
        cmd.env(key, value);
    }
    let out = common::run_bounded(&mut cmd, world.dir.path());
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    Daemon {
        world,
        config: config.to_path_buf(),
        secret,
    }
}

fn status(world: &World, config: &Path) -> Value {
    let (code, value) = world.json(Some(config), &["status"]);
    assert_eq!(code, 0, "{value}");
    value
}

/// REQ-CLI-010 (handoff 018a-4): a daemon that was started on another configuration than the file
/// now says is `daemon_differs`, with `mimlys daemon restart` as the step, in text and in
/// `--json`, and **the same file restored is not**: the daemon's view and this client's agree
/// again. A client that is served by the daemon is told the same: its reads work, and it is not
/// ready, for what changes state would be refused.
#[test]
fn req_cli_010_a_daemon_on_another_configuration_is_the_sixth_reason_until_the_file_is_restored() {
    let world = World::new();
    let config = world.with_script();
    let original = std::fs::read_to_string(&config).unwrap();
    let _daemon = start(&world, &config);
    // The same file: a task can run, served by the daemon.
    let same = status(&world, &config);
    assert_eq!(same["ready"], true, "{same}");
    assert!(same.get("reason").is_none(), "{same}");
    assert_eq!(same["mode"], "served", "{same}");
    // The file is edited after the daemon started.
    std::fs::write(
        &config,
        format!("{original}# edited after the daemon started\n"),
    )
    .unwrap();
    let edited = status(&world, &config);
    assert_eq!(edited["ready"], false, "{edited}");
    assert_eq!(edited["reason"], "daemon_differs", "{edited}");
    assert!(
        edited["next"]
            .as_str()
            .unwrap()
            .contains("`mimlys daemon restart`"),
        "{edited}"
    );
    assert_eq!(edited["mode"], "served", "what only reads is served");
    let (code, stdout, stderr) = world.run(Some(&config), &["status"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        lines[0].starts_with("ready: no (the daemon (pid ")
            && lines[0].contains("runs another configuration than this file")
            && lines[0].contains("would refuse what changes state"),
        "{stdout}"
    );
    assert!(
        lines[1].starts_with("next: run `mimlys daemon restart`"),
        "{stdout}"
    );
    // The file as it was: not `daemon_differs`.
    std::fs::write(&config, &original).unwrap();
    let restored = status(&world, &config);
    assert_eq!(restored["ready"], true, "{restored}");
    assert!(restored.get("reason").is_none(), "{restored}");
}

/// REQ-CLI-010 (handoff 018a-4): a daemon of another version refuses everything but `stop`, and
/// holds the store: the store is held, and **the daemon is the reason**, decided before
/// `store_in_use` (§19.2's order). Without the difference, the same `status` is ready.
#[test]
fn req_cli_010_a_daemon_of_another_version_is_the_reason_before_the_store_it_holds() {
    let world = World::new();
    let config = world.with_script();
    let _daemon = start(&world, &config);
    let mut cmd = world.command(Some(&config), &["--json", "status"]);
    cmd.env(mimlys::daemon::wire::PRETEND_VERSION_ENV, "0.0.1-other");
    let out = common::run_bounded(&mut cmd, world.dir.path());
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    let other: Value = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(other["ready"], false, "{other}");
    assert_eq!(other["reason"], "daemon_differs", "{other}");
    assert!(
        other["next"]
            .as_str()
            .unwrap()
            .contains("`mimlys daemon restart`"),
        "{other}"
    );
    // The same command with the version it is: ready.
    let same = status(&world, &config);
    assert_eq!(same["ready"], true, "{same}");
    // And in words, the versions of both are said.
    let mut cmd = world.command(Some(&config), &["status"]);
    cmd.env(mimlys::daemon::wire::PRETEND_VERSION_ENV, "0.0.1-other");
    let out = common::run_bounded(&mut cmd, world.dir.path());
    let first = out.stdout.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("ready: no (the daemon (pid ")
            && first.contains("runs mimlys ")
            && first.contains("and this is 0.0.1-other"),
        "{}",
        out.stdout
    );
}

/// The variable a configuration of the test names as its secret, and the reference the daemon
/// names for it (as the configuration names it).
const SECRET_KEY: &str = "MIMLYS_STATUS_SECRET_TEST_KEY";
const SECRET_REFERENCE: &str = "backends.default.api_key";
const SECRET_ONE: &str = "secret-value-one-4f9a1c";
const SECRET_TWO: &str = "secret-value-two-8b3e7d";

/// `status` with the secret's variable set to `value`.
fn status_with_secret(world: &World, config: &Path, value: &str, json: bool) -> (i32, String) {
    let mut args = vec!["status"];
    if json {
        args.insert(0, "--json");
    }
    let mut cmd = world.command(Some(config), &args);
    cmd.env(SECRET_KEY, value);
    let out = common::run_bounded(&mut cmd, world.dir.path());
    assert!(
        !out.stdout.contains(SECRET_ONE) && !out.stdout.contains(SECRET_TWO),
        "no value of a secret is ever said: {}",
        out.stdout
    );
    assert!(
        !out.stderr.contains(SECRET_ONE) && !out.stderr.contains(SECRET_TWO),
        "no value of a secret is ever said: {}",
        out.stderr
    );
    (out.code(), out.stdout)
}

/// REQ-CLI-010 (handoff 018a-5; REQ-SEC-016), **the test the review's mutation found missing**: a
/// daemon started with a secret's variable set to one value, and `status` run with another, is
/// `daemon_differs`, naming the reference and never either value, in text and in `--json`; **the
/// same variable restored is ready.** With `status` blind to a changed secret (the `Secret` arm of
/// `difference` returning `None`), every other test passed. Served: the daemon is the one started
/// here, and `status` is its client.
/// (`mutation: the Secret arm of daemon::command::difference returning None`)
#[test]
fn req_cli_010_a_daemon_started_on_another_value_of_a_secret_is_the_sixth_reason_until_it_is_restored()
 {
    use mimlys_model::mock::{MockConfig, MockServer};
    let world = World::new();
    // An engine that lists the configured model, so that nothing before the sixth reason holds.
    let engine = MockServer::start(
        MockConfig {
            models: vec!["alpha".into()],
            ..MockConfig::default()
        },
        vec![],
    );
    let config = world.config(&format!(
        "[backends.default]\nkind = \"openai_compatible\"\nurl = {:?}\nmodel = \"alpha\"\napi_key = \"env:{SECRET_KEY}\"\n",
        engine.url()
    ));
    let _daemon = start_with_secret(&world, &config, Some((SECRET_KEY, SECRET_ONE)));
    // The same value as the daemon was started with: ready, served by it.
    let (code, stdout) = status_with_secret(&world, &config, SECRET_ONE, true);
    assert_eq!(code, 0, "{stdout}");
    let same: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(same["ready"], true, "{same}");
    assert!(same.get("reason").is_none(), "{same}");
    assert_eq!(same["mode"], "served", "{same}");
    // Another value: `daemon_differs`, in `--json`...
    let (code, stdout) = status_with_secret(&world, &config, SECRET_TWO, true);
    assert_eq!(code, 0, "{stdout}");
    let other: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(other["ready"], false, "{other}");
    assert_eq!(other["reason"], "daemon_differs", "{other}");
    assert!(
        other["next"]
            .as_str()
            .unwrap()
            .contains("`mimlys daemon restart`"),
        "{other}"
    );
    assert_eq!(other["mode"], "served", "what only reads is served");
    // ... and in words, which name the reference and neither value.
    let (code, stdout) = status_with_secret(&world, &config, SECRET_TWO, false);
    assert_eq!(code, 0, "{stdout}");
    let first = stdout.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("ready: no (the daemon (pid ")
            && first.contains(&format!(
                "was started with another value of `{SECRET_REFERENCE}` than the one now set"
            ))
            && first.contains("would refuse what changes state"),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .nth(1)
            .is_some_and(|l| l.starts_with("next: run `mimlys daemon restart`")),
        "{stdout}"
    );
    // The variable as it was when the daemon started: not `daemon_differs` again.
    let (code, stdout) = status_with_secret(&world, &config, SECRET_ONE, true);
    assert_eq!(code, 0, "{stdout}");
    let restored: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(restored["ready"], true, "{restored}");
    assert!(restored.get("reason").is_none(), "{restored}");
}
