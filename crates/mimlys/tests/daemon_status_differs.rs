//! `status`'s sixth reason, `daemon_differs` (REQ-CLI-010; external design §19.2; RFC 018, handoff
//! 018a-4): a daemon serves this data directory and would refuse this client's requests that
//! change state, because it runs another version or another configuration (or another secret:
//! the hello says it the same way, `daemon_refusals`). `next` is `mimlys daemon restart`. The
//! suite is the daemon's own: each test starts the daemon it needs, on every platform.

use serde_json::Value;
use std::path::Path;

mod common;
use common::world::World;

/// The world's daemon, stopped when the test ends.
struct Daemon<'a> {
    world: &'a World,
    config: std::path::PathBuf,
}

impl Drop for Daemon<'_> {
    fn drop(&mut self) {
        let _ = self.world.run(Some(&self.config), &["daemon", "stop"]);
    }
}

fn start<'a>(world: &'a World, config: &Path) -> Daemon<'a> {
    let mut cmd = world.command(Some(config), &["daemon", "start"]);
    // A daemon a test leaves ends by itself.
    cmd.env("MIMLYS_DAEMON_IDLE_MS", "60000");
    let out = common::run_bounded(&mut cmd, world.dir.path());
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    Daemon {
        world,
        config: config.to_path_buf(),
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
