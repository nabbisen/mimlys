//! `mimlys demo` beside a daemon (REQ-CLI-011; external design §19.6; handoff 018b): the demo is
//! always embedded, in a store of its own, so a daemon that serves the person's data directory is
//! neither asked nor disturbed, and does not see the demo's task. The suite is the daemon's own:
//! each test starts the daemon it needs, on every platform.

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

/// REQ-CLI-011: a daemon serves the person's data directory, and `demo --yes` runs beside it: it
/// finishes, in its own embedded store, whose task the daemon does not see; the daemon's own tasks
/// are as they were and it still answers (`mode: served`), with the same pid.
#[test]
fn req_cli_011_a_demo_beside_a_daemon_is_embedded_and_the_daemon_does_not_see_it() {
    let world = World::new();
    let config = world.with_script();
    let _daemon = start(&world, &config);
    let scope = world.scope();
    let (code, created) = world.json(
        Some(&config),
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
    let (_, status_before) = world.json(Some(&config), &["status"]);
    assert_eq!(status_before["mode"], "served", "{status_before}");
    let (_, daemon_before) = world.json(Some(&config), &["daemon", "status"]);
    assert!(daemon_before["daemon"]["pid"].is_i64(), "{daemon_before}");
    let (_, tasks_before) = world.json(Some(&config), &["task", "list"]);

    let (code, stdout, stderr) = world.run(Some(&config), &["demo", "--yes"]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(
        stdout.contains("+Hello, world!") && stdout.contains("The demo removed "),
        "the demo ran to its end: {stdout}"
    );

    let (_, tasks_after) = world.json(Some(&config), &["task", "list"]);
    assert_eq!(
        tasks_before, tasks_after,
        "the daemon sees only the person's own tasks"
    );
    assert_eq!(tasks_after.as_array().unwrap().len(), 1, "{tasks_after}");
    let (_, status_after) = world.json(Some(&config), &["status"]);
    assert_eq!(
        status_after["mode"], "served",
        "the daemon still answers: {status_after}"
    );
    let (_, daemon_after) = world.json(Some(&config), &["daemon", "status"]);
    assert_eq!(
        daemon_after["daemon"]["pid"], daemon_before["daemon"]["pid"],
        "the same daemon: {daemon_after}"
    );
}
