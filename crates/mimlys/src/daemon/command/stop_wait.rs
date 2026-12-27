//! The wait after a daemon has answered `stop` (external design §19.5; REQ-CLI-008): `daemon stop`
//! says that the daemon stopped **only when the store's lock is free**. A daemon that took the
//! store meanwhile and serves is stopped too. A store that is still held when the wait runs out is
//! a failure, never a stop. The wait has **one bound**, however many daemons are stopped in it.
//!
//! A `stop` that finds no daemon answering looks first at whose the store is ([`first_holder`]),
//! and waits the same way while it is a daemon's.

use crate::daemon::holder::{Confirm, Held};
use mimlys_persist::LockState;
use mimlys_persist::sqlite::LIM_O3_LOCK_WAIT_MS;
use std::time::{Duration, Instant};

/// How long the lock is seen free, without a break, before it counts as free.
///
/// A daemon does not wait for a store that a daemon holds (§19.5), so after a stop none is
/// normally left to take it. This time is for what still can: a daemon that had not yet tried the
/// lock when the one stopped released it (one started a moment before, whose client the first
/// served); one that first tried it in the instant between the removal of the holder's record and
/// the release of the lock; and a daemon of an earlier release, which waits up to LIM-O3 for it
/// (the length is that, with a margin).
pub(super) const SETTLE: Duration = Duration::from_millis(LIM_O3_LOCK_WAIT_MS + 100);

/// What the wait looks at and does. The tests give their own, with a clock they move.
pub(super) trait Looks {
    /// The time now.
    fn now(&mut self) -> Instant;
    /// Whether the store's lock is held.
    fn lock_state(&mut self) -> LockState;
    /// Whose the store's lock is.
    fn who(&mut self) -> Held;
    /// Stops a daemon that serves the data directory now and that this command has not stopped,
    /// when one answers, waiting for its answer for at most `left`.
    fn stop_another(&mut self, left: Duration);
    /// Lets a moment pass.
    fn pause(&mut self);
}

/// The wait ran out with the store's lock held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StillHeld {
    /// The holder's process, as it recorded itself; `None` when that cannot be read.
    pub holder: Option<u32>,
}

/// Who holds the store, for a `stop` that found no daemon answering: nobody, or a daemon, as soon
/// as that is seen; something else only once it has stayed so ([`Confirm`]). What cannot be told
/// is waited on as a daemon's hold is, until `until`: it may be the daemon that is ending, whose
/// record is gone and whose lock is not yet. Only past `until` does it come back as
/// [`Held::Unknown`], never as "nobody".
pub(super) fn first_holder(looks: &mut impl Looks, until: Instant) -> Held {
    let mut confirm = Confirm::default();
    loop {
        let held = looks.who();
        let now = looks.now();
        if let Some(held) = confirm.look(held, now)
            && (!matches!(held, Held::Unknown(_)) || now >= until)
        {
            return held;
        }
        looks.pause();
    }
}

/// Waits until the store's lock is free and stays so ([`SETTLE`]), stopping each daemon that
/// takes it meanwhile. A lock that is held at `until`, or after, ends the wait as a failure:
/// `until` is set once, and no daemon stopped here moves it.
pub(super) fn until_free(looks: &mut impl Looks, until: Instant) -> Result<(), StillHeld> {
    let mut free_since = None;
    loop {
        let state = looks.lock_state();
        if state == LockState::Free {
            let now = looks.now();
            if now.duration_since(*free_since.get_or_insert(now)) >= SETTLE {
                return Ok(());
            }
        } else {
            free_since = None;
            let left = until.saturating_duration_since(looks.now());
            if left.is_zero() {
                // A lock that cannot be tested is not claimed to be free.
                let holder = match state {
                    LockState::Held(holder) => holder.map(|h| h.pid),
                    LockState::Free | LockState::Unknown => None,
                };
                return Err(StillHeld { holder });
            }
            looks.stop_another(left);
        }
        looks.pause();
    }
}

#[cfg(test)]
mod tests;
