//! The wait after a daemon has answered `stop` (external design §19.5; REQ-CLI-008): `daemon stop`
//! says that the daemon stopped **only when the store's lock is free**. A daemon that was waiting
//! for the lock (the loser of two on-demand starts) can take it a moment after the first one ends,
//! and serve: it is stopped too. A store that is still held when the wait runs out is a failure,
//! never a stop.

use mimlys_persist::LockState;
use mimlys_persist::sqlite::LIM_O3_LOCK_WAIT_MS;
use std::time::{Duration, Instant};

/// How long the lock is seen free, without a break, before it counts as free. A process that waits
/// for the lock tries it again every few milliseconds, for up to LIM-O3 after it began, so a lock
/// that stays free for that long has no such waiter left; the rest is margin.
pub(super) const SETTLE: Duration = Duration::from_millis(LIM_O3_LOCK_WAIT_MS + 100);

/// What the wait looks at and does. The tests give their own, with a clock they move.
pub(super) trait Looks {
    /// The time now.
    fn now(&mut self) -> Instant;
    /// Who holds the store's lock.
    fn lock(&mut self) -> LockState;
    /// Stops a daemon that serves the data directory now and that this command has not stopped.
    /// `true` when one answered the stop.
    fn stop_another(&mut self) -> bool;
    /// Lets a moment pass.
    fn pause(&mut self);
}

/// The wait ran out with the store's lock held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StillHeld {
    /// The holder's process, as it recorded itself; `None` when that cannot be read.
    pub holder: Option<u32>,
}

/// Waits until the store's lock is free and stays so ([`SETTLE`]), stopping each daemon that
/// takes it meanwhile. `wait` is how long a held lock is waited for, counted again from the
/// answer of each daemon stopped here.
pub(super) fn until_free(looks: &mut impl Looks, wait: Duration) -> Result<(), StillHeld> {
    let mut until = looks.now() + wait;
    let mut free_since = None;
    loop {
        let state = looks.lock();
        if state == LockState::Free {
            let now = looks.now();
            if now.duration_since(*free_since.get_or_insert(now)) >= SETTLE {
                return Ok(());
            }
        } else {
            free_since = None;
            if looks.stop_another() {
                until = looks.now() + wait;
            } else if looks.now() >= until {
                // A lock that cannot be tested is not claimed to be free.
                let holder = match state {
                    LockState::Held(holder) => holder.map(|h| h.pid),
                    LockState::Free | LockState::Unknown => None,
                };
                return Err(StillHeld { holder });
            }
        }
        looks.pause();
    }
}

#[cfg(test)]
mod tests;
