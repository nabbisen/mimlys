//! A test seam for what a panic does (RFC 020, decision 2; handoff 020b, part 1). **Debug builds
//! only:** a release build has [`panic_at`] as an empty function, and no variable is read.
//!
//! The variable `MIMLYS_DEBUG_PANIC_AT` names a place, and the first time the process reaches that
//! place it panics, once. `place#N` panics at the N-th time the place is reached instead (a place
//! that the process also reaches while it starts, as the store's lock, is named by the count that
//! a request makes first). A place reached through [`panic_at_when_armed`] counts only after
//! [`arm`] was called: the daemon arms the seam when it reads a client's first request, so that
//! the place is reached by a request, never by the daemon's own start.
//!
//! `place#A-B` panics from the A-th time to the B-th (a client that sends a request again after
//! a break meets a place that panics twice), and `place:kind` names the kind of a place that has
//! kinds (`daemon_request:create_task`).
//!
//! The places of the panic rule's tests (handoff 020b-2): `daemon_request:<request>` (a request of
//! the control API, before anything of it is done), `store_write` (inside a write's transaction,
//! after its first statement wrote), `store_open_transaction` (a transaction left open on the
//! store's connection), `slots_held` (inside the claims lock of the steps, which is of the ending
//! class), `store_lock` (the store's lock, before the transaction), `runtime_step`,
//! `daemon_idle_watch`, and the worker's `worker_execution` (the handling of one request, inside
//! the containment; the runtime forwards the variable to the worker in debug builds, as it does the
//! probe's).
//!
//! A transaction is also named by its point (handoff 020e): `store_lock:<point>` panics at the
//! first transaction of that point (`store_lock:step_started`, the driver's first), and
//! `store_lock_after_answer:<point>` panics at it **once the daemon has written the answer of a
//! request that changed state** ([`answered`]): the thread that reaches the point waits for that
//! (at most [`ANSWER_WAIT_TICKS`]), so that a test that wants the client to be following when the daemon
//! ends does not depend on which thread is faster. Counting transactions (`store_lock#3`) names
//! the third whichever thread takes it, and the third is the driver's first or the request's
//! answer, by chance.

/// The variable that names the place.
pub const PLACE_ENV: &str = "MIMLYS_DEBUG_PANIC_AT";

/// Arms the places of [`panic_at_when_armed`].
#[cfg(debug_assertions)]
pub fn arm() {
    ARMED.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(debug_assertions)]
static ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Says that the daemon has written the answer of a request that changed state: what
/// [`panic_at_when_armed_after_answer`] waits for.
#[cfg(debug_assertions)]
pub fn answered() {
    ANSWERED.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(debug_assertions)]
static ANSWERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How long [`panic_at_when_armed_after_answer`] waits for an answer at most, in ticks of a
/// millisecond (about 30 s; a count, because this crate reads no clock of its own): a test that
/// never gets one ends by itself (and sees the other outcome, which it judges).
#[cfg(debug_assertions)]
pub const ANSWER_WAIT_TICKS: u32 = 30_000;

/// [`panic_at_when_armed_kind`] for a place that panics only after an answer: the variable names
/// `place_after_answer:kind`, and the thread that reaches it waits until [`answered`] was called.
#[cfg(debug_assertions)]
pub fn panic_at_when_armed_after_answer(place: &str, kind: &str) {
    if !ARMED.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let named = format!("{place}_after_answer:{kind}");
    if reached(&named) {
        for _ in 0..ANSWER_WAIT_TICKS {
            if ANSWERED.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("{PLACE_ENV}: a panic at {named}");
    }
}

/// [`panic_at`], for a place that only counts once [`arm`] was called.
#[cfg(debug_assertions)]
pub fn panic_at_when_armed(place: &str) {
    if ARMED.load(std::sync::atomic::Ordering::SeqCst) {
        panic_at(place);
    }
}

/// [`panic_at_when_armed`] for a place that has a kind: the variable names `place:kind` (the
/// control API's request by its name: `daemon_request:create_task`).
#[cfg(debug_assertions)]
pub fn panic_at_when_armed_kind(place: &str, kind: &str) {
    panic_at_when_armed(&format!("{place}:{kind}"));
}

/// Panics when `place` is the one `MIMLYS_DEBUG_PANIC_AT` names, at the time it names (the first,
/// when it names none), once.
#[cfg(debug_assertions)]
pub fn panic_at(place: &str) {
    if reached(place) {
        panic!("{PLACE_ENV}: a panic at {place}");
    }
}

/// Whether `place` is the one `MIMLYS_DEBUG_PANIC_AT` names, and this is the time it names: for
/// a place that does something before it panics (the store's open transaction). Counts only
/// after [`arm`] was called.
#[cfg(debug_assertions)]
pub fn reached_when_armed(place: &str) -> bool {
    ARMED.load(std::sync::atomic::Ordering::SeqCst) && reached(place)
}

#[cfg(debug_assertions)]
fn reached(place: &str) -> bool {
    use std::sync::atomic::{AtomicU64, Ordering};
    static REACHED: AtomicU64 = AtomicU64::new(0);
    let Ok(named) = std::env::var(PLACE_ENV) else {
        return false;
    };
    let (named, times) = match named.split_once('#') {
        Some((named, times)) => (named.to_owned(), times.to_owned()),
        None => (named, "1".to_owned()),
    };
    if named != place {
        return false;
    }
    // `N`: the N-th time; `A-B`: from the A-th time to the B-th (a client that sends a request
    // again after a break meets a place that panics twice).
    let (from, to) = match times.split_once('-') {
        Some((a, b)) => (a.parse::<u64>().unwrap_or(1), b.parse::<u64>().unwrap_or(1)),
        None => {
            let n = times.parse::<u64>().unwrap_or(1);
            (n, n)
        }
    };
    let nth = REACHED.fetch_add(1, Ordering::SeqCst) + 1;
    (from..=to).contains(&nth)
}

/// A release build: nothing.
#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn panic_at(_place: &str) {}

/// A release build: nothing.
#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn arm() {}

/// A release build: nothing.
#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn panic_at_when_armed(_place: &str) {}

/// A release build: nothing.
#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn reached_when_armed(_place: &str) -> bool {
    false
}

/// A release build: nothing.
#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn panic_at_when_armed_kind(_place: &str, _kind: &str) {}

/// A release build: nothing.
#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn panic_at_when_armed_after_answer(_place: &str, _kind: &str) {}

/// A release build: nothing.
#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn answered() {}
