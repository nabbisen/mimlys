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

/// External design §19.5 (handoff 018g-3, item 6): **`init` removes a dead daemon's socket once
/// it holds the store's lock,** as an embedded command that writes does: its follow-up opens the
/// runtime of the file it wrote. A daemon of the default data directory is killed first. The
/// interpreter's download is pointed at nothing, so the follow-up installs nothing. (Unix: a
/// socket is a file; a debug build: the download's address.) (`mutation: init leaves the dead
/// daemon's socket`)
#[cfg(all(unix, debug_assertions))]
#[test]
fn req_cli_008_init_removes_a_dead_daemons_socket() {
    use std::time::{Duration, Instant};
    let world = World::new();
    let sockets = || -> Vec<std::path::PathBuf> {
        std::fs::read_dir(world.registry.path())
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "sock"))
                    .collect()
            })
            .unwrap_or_default()
    };
    // No file: the daemon of the data directory that the file `init` writes names too.
    let mut start = world.command(None, &["--json", "daemon", "start"]);
    start.env("MIMLYS_DAEMON_IDLE_MS", "60000");
    let started = common::run_bounded(&mut start, world.dir.path());
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    let value: serde_json::Value = serde_json::from_str(started.stdout.trim()).unwrap();
    let pid = u32::try_from(value["daemon"]["pid"].as_u64().unwrap()).unwrap();
    common::kill_pid(pid);
    let begun = Instant::now();
    while common::pid_alive(pid) {
        assert!(begun.elapsed() < Duration::from_secs(30), "not killed");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(sockets().len(), 1, "the socket is left");

    let path = world.dir.path().join("init").join("config.toml");
    let nowhere = common::world::closed_url();
    let mut init = world.command(
        Some(&path),
        &[
            "init", "--yes", "--engine", "other", "--url", &nowhere, "--model", "m",
        ],
    );
    init.env("MIMLYS_DEBUG_INTERPRETER_URL", &nowhere);
    let out = common::run_bounded(&mut init, world.dir.path());
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    assert!(
        sockets().is_empty(),
        "init removed it: {:?}\n{}\n{}",
        sockets(),
        out.stdout,
        out.stderr
    );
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
