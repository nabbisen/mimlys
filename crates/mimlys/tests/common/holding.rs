//! The test as the holder of a store (external design §19.5): it holds the store's lock as a
//! runtime does, and, to be taken for a daemon, records itself in the registry as one does. As a
//! daemon it is one that answers nobody: it has no socket unless the test makes one.

use mimlys::registry::{Bounds, DAEMON_ENTRY_VERSION, DaemonEntry, Handle, Registry};
use mimlys_core::clock::{Clock, SystemClock};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A store this process holds, until this is dropped.
pub struct Holding {
    // In this order: the store is released, then the daemon's record goes.
    _store: mimlys_persist::sqlite::Store,
    _record: Option<Handle>,
}

/// The store of `data`, opened: waited for, as long as a loaded machine may need.
fn store(data: &Path) -> mimlys_persist::sqlite::Store {
    let begun = Instant::now();
    loop {
        match mimlys_persist::open(data) {
            Ok(store) => return store,
            Err(e) => assert!(
                begun.elapsed() < Duration::from_secs(60),
                "the store was not released: {e:?}"
            ),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

impl Holding {
    /// As a command that runs embedded holds it.
    pub fn embedded(data: &Path) -> Self {
        Self {
            _store: store(data),
            _record: None,
        }
    }

    /// As a daemon holds it, recorded in the registry at `run`.
    pub fn daemon(run: &Path, data: &Path) -> Self {
        let store = store(data);
        let record = Registry::new(run.to_path_buf(), Bounds::default(), Arc::new(SystemClock))
            .register_daemon(DaemonEntry {
                v: DAEMON_ENTRY_VERSION,
                pid: std::process::id(),
                data_dir: data.to_string_lossy().into_owned(),
                socket: String::new(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                since: SystemClock.now(),
            })
            .expect("the record is made");
        Self {
            _store: store,
            _record: Some(record),
        }
    }
}
