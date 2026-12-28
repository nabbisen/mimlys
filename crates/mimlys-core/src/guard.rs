//! The panic rule's helpers (RFC 020, decision 2 and its Amendment 1; external design §20.1).
//!
//! A panic is a defect of mimlys, and **what a panic may have left half-changed is never used
//! again.** Every `std::sync` lock of the program is taken through one of two helpers, and the one
//! way a panic is caught is [`contain`]:
//!
//! - **recovered** ([`Guarded::recovered`]): the lock guards data that one panic cannot leave
//!   half-changed (one assignment, a counter, a cache that is rebuilt, one insert or remove). A
//!   poisoned lock is cleared and used. The field's comment says why its data is whole.
//! - **ending** ([`Guarded::ending`]): the lock guards data that moves in several steps. A
//!   poisoned lock ends the process at its next use, with exit code 101, **even inside a
//!   containment.** A containment catches a panic, so the helper cannot end the process by a
//!   panic of its own: it calls [`end`], which asks the binary's ender (the panic hook's own way
//!   of ending, registered by [`set_ender`]) and then calls `std::process::exit(101)`.
//!
//! The `Condvar` waits follow the lock they wait on ([`Waiting`]).
//!
//! [`contain`] is the **only** place that calls `catch_unwind`. It marks the thread as inside a
//! containment, which the binaries' panic hook reads (`panic_text::inside_containment`): a panic
//! caught here is the caller's to report, and every other panic ends the process at once.
//! `scripts/check-panic-rule.sh` holds both rules.
//!
//! Only `std` is used, and nothing is written here: the way the process ends (its lines, a
//! daemon's socket) is the binary's, handed to this crate by [`set_ender`].

use crate::panic_text::{InsideContainment, payload_text};
use std::any::Any;
use std::panic::{AssertUnwindSafe, Location, catch_unwind};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError, WaitTimeoutResult};
use std::time::Duration;

/// The exit code of a process that ended after a defect: what a panic that nothing caught has
/// always given. It is not one of the covered codes (0, 1 and 2).
pub const EXIT_AFTER_A_DEFECT: i32 = 101;

/// How the binary ends the process: it is given what happened and where, writes what must be
/// written, and never returns.
pub type Ender = fn(what: &str, file: &str, line: u32) -> !;

static ENDER: OnceLock<Ender> = OnceLock::new();

/// Registers the binary's way of ending the process (the panic hook's). Once: a second call is
/// ignored. Without one, [`end`] only exits.
pub fn set_ender(ender: Ender) {
    let _ = ENDER.set(ender);
}

/// Ends the process now, after a defect: the binary's ender if it set one, then exit code 101.
/// `what` says what was found, `at` where.
pub fn end(what: &str, at: &Location<'_>) -> ! {
    if let Some(ender) = ENDER.get() {
        ender(what, at.file(), at.line());
    }
    std::process::exit(EXIT_AFTER_A_DEFECT)
}

/// The two helpers of a `std::sync::Mutex`.
pub trait Guarded<T: ?Sized> {
    /// The lock of data that one panic cannot leave half-changed: a poisoned lock is cleared and
    /// used.
    fn recovered(&self) -> MutexGuard<'_, T>;

    /// As [`Guarded::recovered`], and when the lock was poisoned `whole` must say that what it
    /// guards is whole: when it says not, the process ends. (The store's connection: a recovered
    /// connection with a transaction still open ends the process.)
    #[track_caller]
    fn recovered_if(&self, whole: impl FnOnce(&T) -> bool) -> MutexGuard<'_, T>;

    /// The lock of data that moves in several steps: a poisoned lock ends the process.
    #[track_caller]
    fn ending(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> Guarded<T> for Mutex<T> {
    fn recovered(&self) -> MutexGuard<'_, T> {
        match self.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                self.clear_poison();
                poisoned.into_inner()
            }
        }
    }

    fn recovered_if(&self, whole: impl FnOnce(&T) -> bool) -> MutexGuard<'_, T> {
        match self.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                self.clear_poison();
                let guard = poisoned.into_inner();
                if !whole(&guard) {
                    end(
                        "a lock was left by a panic with its data half-changed",
                        Location::caller(),
                    );
                }
                guard
            }
        }
    }

    fn ending(&self) -> MutexGuard<'_, T> {
        match self.lock() {
            Ok(guard) => guard,
            Err(_) => end(
                "a lock whose data moves in several steps was left by a panic",
                Location::caller(),
            ),
        }
    }
}

/// The waits of a `Condvar`, with the helper of the lock they wait on.
pub trait Waiting {
    /// `wait` on a lock that is recovered.
    fn wait_recovered<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T>;

    /// `wait_timeout_while` on a lock that is recovered.
    fn wait_timeout_while_recovered<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
        condition: impl FnMut(&mut T) -> bool,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult);

    /// `wait` on a lock that ends the process when it is poisoned.
    #[track_caller]
    fn wait_ending<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T>;

    /// `wait_timeout_while` on a lock that ends the process when it is poisoned.
    #[track_caller]
    fn wait_timeout_while_ending<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
        condition: impl FnMut(&mut T) -> bool,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult);
}

impl Waiting for Condvar {
    fn wait_recovered<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
        self.wait(guard).unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_timeout_while_recovered<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
        condition: impl FnMut(&mut T) -> bool,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult) {
        self.wait_timeout_while(guard, timeout, condition)
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_ending<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
        match self.wait(guard) {
            Ok(guard) => guard,
            Err(_) => end(
                "a lock whose data moves in several steps was left by a panic",
                Location::caller(),
            ),
        }
    }

    fn wait_timeout_while_ending<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
        condition: impl FnMut(&mut T) -> bool,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult) {
        match self.wait_timeout_while(guard, timeout, condition) {
            Ok(waited) => waited,
            Err(_) => end(
                "a lock whose data moves in several steps was left by a panic",
                Location::caller(),
            ),
        }
    }
}

/// A panic that [`contain`] stopped. The message is the panic's own text, neither bounded nor
/// redacted yet: whoever reports it does both (`panic_text::bounded_message`).
#[derive(Debug)]
pub struct Panicked {
    /// The panic's message.
    pub message: String,
}

impl Panicked {
    fn from_payload(payload: Box<dyn Any + Send>) -> Self {
        let message = payload_text(payload.as_ref());
        // Dropping the payload is arbitrary code as well.
        let _ = catch_unwind(AssertUnwindSafe(move || drop(payload)));
        Self { message }
    }
}

/// Runs `f`, catching a panic, with the thread marked as inside a containment while it runs: the
/// panic hook is silent for a panic caught here and ends the process for any other. **The one
/// call of `catch_unwind` in production code.**
pub fn contain<R>(f: impl FnOnce() -> R) -> Result<R, Panicked> {
    let inside = InsideContainment::enter();
    let caught = catch_unwind(AssertUnwindSafe(f));
    // The payload is read and dropped **while the thread is still marked**: its destructor is code
    // that can panic, and a panic hook runs before the unwinding of that panic begins, so a hook
    // that finds the thread unmarked ends the process for a panic that is contained here
    // (handoff 020b-3, item 2).
    let result = caught.map_err(Panicked::from_payload);
    drop(inside);
    result
}

#[cfg(test)]
mod tests;
