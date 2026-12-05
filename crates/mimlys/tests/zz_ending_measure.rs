//! Throwaway (handoff 018g-3, item 5): in what order a daemon that ends closes its listener,
//! removes its socket and releases the store's lock, and what a client meets in each window.
//! Not part of the product.
#![cfg(unix)]

use mimlys::daemon::connect::{self, Reach};
use mimlys::daemon::wire::{self, Reply, Request};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod common;

struct World {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl World {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let script = data.path().join("script.json");
        std::fs::write(&script, r#"[{"decision": "complete", "summary": "done"}]"#).unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 1\n[runtime]\ndata_dir = {:?}\n[backend]\nkind = \"fake\"\nscript = {:?}\n",
                data.path().join("data").to_string_lossy(),
                script.to_string_lossy(),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd
    }

    fn data_dir(&self) -> PathBuf {
        self.data.path().join("data")
    }
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn socket(run: &Path) -> bool {
    std::fs::read_dir(run).is_ok_and(|d| {
        d.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with("d-") && n.ends_with(".sock")
        })
    })
}

fn record(run: &Path) -> bool {
    std::fs::read_dir(run).is_ok_and(|d| {
        d.flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".daemon"))
    })
}

fn lock(data: &Path) -> &'static str {
    match mimlys_persist::lock_state(data) {
        mimlys_persist::LockState::Free => "free",
        mimlys_persist::LockState::Held(_) => "held",
        mimlys_persist::LockState::Unknown => "unknown",
    }
}

fn normal(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .take(140)
        .collect()
}

/// One look, as a command's first look, then one request.
fn look(run: &Path, data: &Path, loaded: &mimlys::config::Loaded) -> String {
    match connect::reach(run, data, loaded) {
        Err(e) => format!("error: {}", normal(&e.to_string())),
        Ok(Reach::None) => "no socket".into(),
        Ok(Reach::Dead) => "dead (refused connect, lock free)".into(),
        Ok(Reach::Unready) => "unready (refused connect, lock held)".into(),
        Ok(Reach::Daemon(mut d)) => {
            if !d.usable() {
                return format!("greeted, refused {:?}", d.refusal().kind);
            }
            if let Err(e) = wire::write(&mut d.stream, &Request::Status) {
                return format!("greeted, request not written: {}", normal(&e.to_string()));
            }
            match wire::read::<Reply>(&mut d.stream) {
                Ok(Reply::Status { .. }) => "greeted, answered".into(),
                Ok(Reply::Refused { refusal }) => {
                    format!("greeted, request refused {:?}", refusal.kind)
                }
                Ok(_) => "greeted, other reply".into(),
                Err(e) => format!("greeted, no answer: {}", normal(&e.to_string())),
            }
        }
    }
}

fn measure(trigger: &str, rounds: usize) {
    let world = World::new();
    let run = world.registry.path();
    let data = world.data_dir();
    let loaded = mimlys::config::Config::load(Some(&world.config)).unwrap();
    let events: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
    let orders: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
    let jitter = AtomicBool::new(false);
    for round in 0..rounds {
        let idle = if trigger == "idle" { "150" } else { "60000" };
        let mut child = Killed(
            world
                .command(&["daemon", "start", "--foreground"])
                .env("MIMLYS_DAEMON_IDLE_MS", idle)
                .spawn()
                .unwrap(),
        );
        let begun = Instant::now();
        while !(socket(&run) && record(&run)) && begun.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let over = AtomicBool::new(false);
        std::thread::scope(|s| {
            // The watcher: the order in which the traces of the daemon go.
            s.spawn(|| {
                let mut seen: Vec<String> = Vec::new();
                while !over.load(Ordering::SeqCst) {
                    // Read in the order a daemon is expected to remove them, last first, so
                    // that a state seen is never earlier than it looks.
                    let l = lock(&data);
                    let r = record(&run);
                    let k = socket(&run);
                    let state = format!(
                        "socket={} record={} lock={l}",
                        u8::from(k),
                        u8::from(r)
                    );
                    if seen.last() != Some(&state) {
                        seen.push(state);
                    }
                }
                *orders
                    .lock()
                    .unwrap()
                    .entry(seen.join(" -> "))
                    .or_default() += 1;
            });
            let hammers: usize = if trigger == "idle" { 1 } else { 6 };
            for n in 0..hammers {
                let (run, data, loaded, events, over, jitter) =
                    (&run, &data, &loaded, &events, &over, &jitter);
                s.spawn(move || {
                    let mut i = 0u64;
                    while !over.load(Ordering::SeqCst) {
                        i += 1;
                        if trigger == "idle" {
                            // Look about when the idle time passes, so that looks race the exit.
                            let spread = (round as u64 * 7 + i * 13) % 80;
                            std::thread::sleep(Duration::from_millis(130 + spread));
                            jitter.store(true, Ordering::Relaxed);
                        } else {
                            std::thread::sleep(Duration::from_micros(150 * (n as u64 + 1)));
                        }
                        let what = look(run, data, loaded);
                        let state = format!(
                            "socket after={} lock after={}",
                            u8::from(socket(run)),
                            lock(data)
                        );
                        *events
                            .lock()
                            .unwrap()
                            .entry(format!("{what} | {state}"))
                            .or_default() += 1;
                    }
                });
            }
            let stopper = (trigger == "stop").then(|| {
                std::thread::sleep(Duration::from_millis(30));
                world.command(&["daemon", "stop"]).spawn().unwrap()
            });
            let begun = Instant::now();
            while child.0.try_wait().unwrap().is_none() && begun.elapsed() < Duration::from_secs(60)
            {
                std::thread::sleep(Duration::from_millis(1));
            }
            // A few more looks after the end.
            std::thread::sleep(Duration::from_millis(20));
            over.store(true, Ordering::SeqCst);
            if let Some(mut stopper) = stopper {
                let _ = stopper.wait();
            }
        });
    }
    println!("=== trigger {trigger}, {rounds} rounds: events at a client");
    for (event, n) in events.lock().unwrap().iter() {
        println!("{n:8}  {event}");
    }
    println!("=== trigger {trigger}: orders seen (socket file, registry record, store lock)");
    for (order, n) in orders.lock().unwrap().iter() {
        println!("{n:8}  {order}");
    }
}

#[test]
fn zz_measure_stop() {
    let rounds = std::env::var("ZZ_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    measure("stop", rounds);
}

#[test]
fn zz_measure_idle() {
    let rounds = std::env::var("ZZ_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    measure("idle", rounds);
}
