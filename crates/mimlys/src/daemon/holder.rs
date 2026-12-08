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
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Who holds the store's lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Nobody.
    Free,
    /// A daemon of this data directory, by its process.
    Daemon(u32),
    /// A process that is no daemon: its record was read, and the registry was read and names no
    /// daemon of it.
    Other(u32),
    /// Something could not be told, so nothing is claimed either way: the holder is not taken for
    /// a daemon, and not for something else (external design §19.5, "A holder that cannot be told
    /// is not taken for something else").
    Unknown(Untold),
}

/// What could not be told of who holds the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Untold {
    /// The lock could not be tested.
    Lock,
    /// The lock is held, and the holder's record could not be read (it is not there yet, or not
    /// whole, or the read failed).
    Record,
    /// The registry of daemons could not be read, or not in time (LIM-O11).
    Registry,
}

/// Whether `holder` is one of `daemons` for `data_dir`: the same process, serving the same
/// directory however either of the two spells it.
fn matches(daemons: &[DaemonEntry], data_dir: &Path, holder: &Holder) -> bool {
    let data_dir = canonical_lenient(data_dir);
    daemons
        .iter()
        .any(|d| d.pid == holder.pid && canonical_lenient(Path::new(&d.data_dir)) == data_dir)
}

/// Whether `holder` is a daemon of `data_dir`, by the registry in `run_dir`: `Some(false)` when
/// the registry was read, every record of it, and names none; `None` when it could not be read
/// (or not in time, LIM-O11), or a record in it could not and no other matches, which says nothing
/// either way.
pub fn is_daemon(run_dir: &Path, data_dir: &Path, holder: &Holder) -> Option<bool> {
    let seen = Registry::new(
        run_dir.to_path_buf(),
        Bounds::default(),
        Arc::new(SystemClock),
    )
    .daemons_seen()
    .ok()?;
    if matches(&seen.live, data_dir, holder) {
        Some(true)
    } else {
        seen.all_read.then_some(false)
    }
}

/// The test seams of a look at the store (a debug build only, as `MIMLYS_RUN_DIR` is; a release
/// build reads neither): `MIMLYS_PRETEND_LOCK_UNTESTED_MS=<ms>` makes the lock one that cannot be
/// tested, and `MIMLYS_PRETEND_REGISTRY_UNREAD_MS=<ms>` makes the registry one that cannot be
/// read, each for that long from the first look this process makes with [`who_holds`]. A daemon's
/// own look ([`is_daemon`]) is not touched: the seams are a client's.
pub const PRETEND_LOCK_UNTESTED_ENV: &str = "MIMLYS_PRETEND_LOCK_UNTESTED_MS";
/// See [`PRETEND_LOCK_UNTESTED_ENV`].
pub const PRETEND_REGISTRY_UNREAD_ENV: &str = "MIMLYS_PRETEND_REGISTRY_UNREAD_MS";

/// Whether the seam named `var` says "not yet" now: in a debug build only, and for the time it
/// gives, counted from the first look at it (`since`).
fn pretending(var: &str, since: &OnceLock<Instant>) -> bool {
    cfg!(debug_assertions)
        && std::env::var(var)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .is_some_and(|ms| since.get_or_init(Instant::now).elapsed() < Duration::from_millis(ms))
}

/// Who holds the lock of the store in `data_dir` now.
pub fn who_holds(run_dir: &Path, data_dir: &Path) -> Held {
    static LOCK: OnceLock<Instant> = OnceLock::new();
    static REGISTRY: OnceLock<Instant> = OnceLock::new();
    let state = if pretending(PRETEND_LOCK_UNTESTED_ENV, &LOCK) {
        LockState::Unknown
    } else {
        mimlys_persist::lock_state(data_dir)
    };
    judge(state, |holder| {
        if pretending(PRETEND_REGISTRY_UNREAD_ENV, &REGISTRY) {
            None
        } else {
            is_daemon(run_dir, data_dir, holder)
        }
    })
}

/// [`who_holds`] of a lock already tested. **What cannot be told is not taken for something
/// else:** a lock that cannot be tested, a holder whose record cannot be read, and a registry
/// that cannot be read are [`Held::Unknown`], and only a holder that was read, and that the
/// registry (read) names no daemon of, is [`Held::Other`].
fn judge(state: LockState, is_daemon: impl FnOnce(&Holder) -> Option<bool>) -> Held {
    match state {
        LockState::Free => Held::Free,
        LockState::Held(None) => Held::Unknown(Untold::Record),
        LockState::Held(Some(holder)) => match is_daemon(&holder) {
            Some(true) => Held::Daemon(holder.pid),
            Some(false) => Held::Other(holder.pid),
            None => Held::Unknown(Untold::Registry),
        },
        LockState::Unknown => Held::Unknown(Untold::Lock),
    }
}

/// How long a held lock is seen with no daemon behind it, or with nothing told of its holder,
/// before either is acted on: longer than a command that reads holds the lock to test it, than
/// the instant between a daemon's taking the lock and its recording itself as the holder (so that
/// a holder whose record is not there yet is not yet one that cannot be told), and than a look
/// that fails once.
pub const CONFIRM: Duration = Duration::from_millis(200);

/// Tells a store that something else holds, or that cannot be told, from one a daemon is taking
/// or leaving.
#[derive(Default)]
pub struct Confirm {
    /// Since when it has been seen held by no daemon, or untold, without a break.
    since: Option<Instant>,
    /// Since when it has been **read** to be no daemon's, without a break.
    read_since: Option<Instant>,
}

impl Confirm {
    /// `held`, seen at `now`, as it can be acted on. [`Held::Other`] is acted on once it has been
    /// read so for [`CONFIRM`]: a look that could not tell counts for nothing towards it.
    /// [`Held::Unknown`] is acted on once the store has been neither free nor a daemon's for that
    /// long, so that looks that alternate between the two still come to an answer. `None` until
    /// then; anything else is taken at once.
    pub fn look(&mut self, held: Held, now: Instant) -> Option<Held> {
        let from = match held {
            Held::Free | Held::Daemon(_) => {
                *self = Self::default();
                return Some(held);
            }
            Held::Other(_) => {
                self.since.get_or_insert(now);
                *self.read_since.get_or_insert(now)
            }
            Held::Unknown(_) => {
                self.read_since = None;
                *self.since.get_or_insert(now)
            }
        };
        (now.duration_since(from) >= CONFIRM).then_some(held)
    }
}

#[cfg(test)]
mod tests;
