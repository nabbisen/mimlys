//! A test seam for what a panic does (RFC 020, decision 2; handoff 020b, part 1). **Debug builds
//! only:** a release build has [`panic_at`] as an empty function, and no variable is read.
//!
//! The variable `MIMLYS_DEBUG_PANIC_AT` names a place, and the first time the process reaches that
//! place it panics, once. `place#N` panics at the N-th time the place is reached instead (a place
//! that the process also reaches while it starts, as the store's lock, is named by the count that
//! a request makes first). A place reached through [`panic_at_when_armed`] counts only after
//! [`arm`] was called: the daemon arms the seam when it reads a client's first request, so that
//! the place is reached by a request, never by the daemon's own start.

/// The variable that names the place.
pub const PLACE_ENV: &str = "MIMLYS_DEBUG_PANIC_AT";

/// Arms the places of [`panic_at_when_armed`].
#[cfg(debug_assertions)]
pub fn arm() {
    ARMED.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(debug_assertions)]
static ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// [`panic_at`], for a place that only counts once [`arm`] was called.
#[cfg(debug_assertions)]
pub fn panic_at_when_armed(place: &str) {
    if ARMED.load(std::sync::atomic::Ordering::SeqCst) {
        panic_at(place);
    }
}

/// Panics when `place` is the one `MIMLYS_DEBUG_PANIC_AT` names, at the time it names (the first,
/// when it names none), once.
#[cfg(debug_assertions)]
pub fn panic_at(place: &str) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static REACHED: AtomicU64 = AtomicU64::new(0);
    let Ok(named) = std::env::var(PLACE_ENV) else {
        return;
    };
    let (named, nth) = match named.split_once('#') {
        Some((named, n)) => (named.to_owned(), n.parse::<u64>().unwrap_or(1)),
        None => (named, 1),
    };
    if named == place && REACHED.fetch_add(1, Ordering::SeqCst) + 1 == nth {
        panic!("{PLACE_ENV}: a panic at {place}");
    }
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
