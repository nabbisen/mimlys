//! Whose the store's lock is (external design §19.5; REQ-CLI-008): **a daemon's**, when what the
//! holder recorded of itself matches a daemon's record in the registry, and another's otherwise
//! (an embedded command, `init`, a runtime of an older release that records no daemon).
//!
//! The registry lists a daemon's record only while that daemon holds the record's own lock, so a
//! record that a killed daemon left, and a process id that another process has since been given,
//! match nothing. A daemon records itself as soon as it holds the store's lock, before it
//! recovers, builds its runtime or binds its socket, and takes its record away last, once it has
//! released the store's lock ([`crate::daemon::server`]), so that for as long as it holds the
//! store it can be told from an embedded command.

use crate::config::canonical_lenient;
use crate::registry::{Bounds, DaemonEntry, Registry};
use mimlys_core::clock::SystemClock;
use mimlys_persist::LockState;
use mimlys_persist::sqlite::Holder;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Who holds the store's lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Nobody.
    Free,
    /// A daemon of this data directory, by its process.
    Daemon(u32),
    /// A process that is no daemon, as far as can be told, by what it recorded of itself.
    Other(Option<u32>),
    /// The lock could not be tested: nothing is claimed either way.
    Unknown,
}

/// Whether `holder` is one of `daemons` for `data_dir`: the same process, serving the same
/// directory however either of the two spells it.
fn matches(daemons: &[DaemonEntry], data_dir: &Path, holder: &Holder) -> bool {
    let data_dir = canonical_lenient(data_dir);
    daemons
        .iter()
        .any(|d| d.pid == holder.pid && canonical_lenient(Path::new(&d.data_dir)) == data_dir)
}

/// Whether `holder` is a daemon of `data_dir`, by the registry in `run_dir`. A registry that
/// cannot be read names no daemon.
pub fn is_daemon(run_dir: &Path, data_dir: &Path, holder: &Holder) -> bool {
    Registry::new(
        run_dir.to_path_buf(),
        Bounds::default(),
        Arc::new(SystemClock),
    )
    .daemons()
    .is_ok_and(|daemons| matches(&daemons, data_dir, holder))
}

/// Who holds the lock of the store in `data_dir` now.
#[allow(clippy::print_stderr)]
pub fn who_holds(run_dir: &Path, data_dir: &Path) -> Held {
    // THROWAWAY: say which reading it was.
    let state = mimlys_persist::lock_state(data_dir);
    let shown = format!("{state:?}");
    let held = judge(state, |holder| {
        let registry = Registry::new(
            run_dir.to_path_buf(),
            Bounds::default(),
            Arc::new(SystemClock),
        )
        .daemons();
        let answer = registry
            .as_ref()
            .map(|d| matches(d, data_dir, holder))
            .unwrap_or(false);
        if !answer {
            eprintln!("DIAG not a daemon: holder {holder:?}; registry {registry:?}");
        }
        answer
    });
    if matches!(held, Held::Other(_) | Held::Unknown) {
        eprintln!("DIAG who_holds: state {shown} -> {held:?}");
    }
    held
}

/// [`who_holds`] of a lock already tested.
fn judge(state: LockState, is_daemon: impl FnOnce(&Holder) -> bool) -> Held {
    match state {
        LockState::Free => Held::Free,
        LockState::Held(Some(holder)) if is_daemon(&holder) => Held::Daemon(holder.pid),
        LockState::Held(holder) => Held::Other(holder.map(|h| h.pid)),
        LockState::Unknown => Held::Unknown,
    }
}

/// How long a held lock is seen with no daemon behind it before it is taken as held by something
/// else: longer than a command that reads holds the lock to test it, and than the instant between
/// a daemon's taking the lock and its recording itself as the holder.
pub const CONFIRM: Duration = Duration::from_millis(200);

/// Tells a store that something else holds from one a daemon is taking or leaving.
#[derive(Default)]
pub struct Confirm {
    /// Since when it has been seen held by no daemon, without a break.
    since: Option<Instant>,
}

impl Confirm {
    /// `held`, seen at `now`, as it can be acted on: `None` while a store held by no daemon has
    /// not been so for [`CONFIRM`].
    pub fn look(&mut self, held: Held, now: Instant) -> Option<Held> {
        if !matches!(held, Held::Other(_)) {
            self.since = None;
            return Some(held);
        }
        (now.duration_since(*self.since.get_or_insert(now)) >= CONFIRM).then_some(held)
    }
}

#[cfg(test)]
mod tests;
