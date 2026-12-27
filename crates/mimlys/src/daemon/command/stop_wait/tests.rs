use super::*;
use crate::daemon::holder::{CONFIRM, Untold};
use mimlys_persist::sqlite::Holder;

const POLL: Duration = Duration::from_millis(50);
const WAIT: Duration = Duration::from_secs(10);

/// A store whose lock is what `script` says at each moment, on a clock that only `pause` and a
/// daemon's answer move.
struct Fake<S: FnMut(Duration) -> LockState> {
    start: Instant,
    passed: Duration,
    script: S,
    /// The daemons that can be reached while they hold the lock.
    daemons: Vec<u32>,
    stopped: Vec<u32>,
    /// What was left of the wait each time a daemon was stopped, and when that was.
    left: Vec<(Duration, Duration)>,
    last: LockState,
}

impl<S: FnMut(Duration) -> LockState> Fake<S> {
    fn new(daemons: &[u32], script: S) -> Self {
        Self {
            start: Instant::now(),
            passed: Duration::ZERO,
            script,
            daemons: daemons.to_vec(),
            stopped: Vec::new(),
            left: Vec::new(),
            last: LockState::Free,
        }
    }

    /// The end of a wait of `WAIT` that starts now.
    fn until(&self) -> Instant {
        self.start + self.passed + WAIT
    }
}

impl<S: FnMut(Duration) -> LockState> Looks for Fake<S> {
    fn now(&mut self) -> Instant {
        self.start + self.passed
    }

    fn lock_state(&mut self) -> LockState {
        self.last = (self.script)(self.passed);
        self.last.clone()
    }

    fn who(&mut self) -> Held {
        match self.lock_state() {
            LockState::Free => Held::Free,
            LockState::Held(Some(h)) if self.daemons.contains(&h.pid) => Held::Daemon(h.pid),
            LockState::Held(Some(h)) => Held::Other(h.pid),
            LockState::Held(None) => Held::Unknown(Untold::Record),
            LockState::Unknown => Held::Unknown(Untold::Lock),
        }
    }

    fn stop_another(&mut self, left: Duration) {
        let LockState::Held(Some(holder)) = &self.last else {
            return;
        };
        if !self.daemons.contains(&holder.pid) || self.stopped.contains(&holder.pid) {
            return;
        }
        self.stopped.push(holder.pid);
        self.left.push((self.passed, left));
    }

    fn pause(&mut self) {
        // A wait that does not end fails its test; it does not hang it.
        assert!(self.passed < ms(600_000), "the wait did not end");
        self.passed += POLL;
    }
}

fn held(pid: u32) -> LockState {
    LockState::Held(Some(Holder {
        pid,
        since: "2026-12-04T00:00:00Z".into(),
    }))
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// External design §19.5: a lock seen free once is not yet a free store: **a daemon that had not
/// yet tried it takes it a moment later**, and is stopped. (`mutation: one free look is enough`)
#[test]
fn ed_19_5_a_daemon_that_takes_the_lock_after_it_was_seen_free_is_stopped() {
    // Free at once; taken 200 ms later; free again once that one has ended.
    let mut fake = Fake::new(&[7], |at| {
        if at >= ms(200) && at < ms(600) {
            held(7)
        } else {
            LockState::Free
        }
    });
    let until = fake.until();
    assert_eq!(until_free(&mut fake, until), Ok(()));
    assert_eq!(fake.stopped, vec![7]);
    assert!(fake.passed >= ms(600) + SETTLE, "{:?}", fake.passed);
}

/// External design §19.5: **every** daemon that takes the store while the stop waits is stopped, a
/// third one as the second.
#[test]
fn ed_19_5_a_third_daemon_is_stopped_as_the_second_is() {
    let mut fake = Fake::new(&[7, 8], |at| {
        if at < ms(300) {
            held(7)
        } else if at >= ms(500) && at < ms(900) {
            held(8)
        } else {
            LockState::Free
        }
    });
    let until = fake.until();
    assert_eq!(until_free(&mut fake, until), Ok(()));
    assert_eq!(fake.stopped, vec![7, 8]);
}

/// External design §19.5: a holder that is no daemon (an embedded command) is waited for, and one
/// that ends in time leaves a free store.
#[test]
fn ed_19_5_a_holder_that_is_no_daemon_is_waited_for() {
    let mut fake = Fake::new(&[], |at| {
        if at < ms(3000) {
            held(9)
        } else {
            LockState::Free
        }
    });
    let until = fake.until();
    assert_eq!(until_free(&mut fake, until), Ok(()));
    assert!(fake.stopped.is_empty());
}

/// External design §19.5: **a store still held when the wait runs out is a failure**, naming the
/// holder's process; a holder whose record cannot be read, and a lock that cannot be tested, are
/// failures with no name. (`mutation: the wait's end counted as a stop`)
#[test]
fn ed_19_5_a_store_still_held_is_named_when_it_can_be() {
    for (state, holder) in [
        (held(9), Some(9)),
        (LockState::Held(None), None),
        (LockState::Unknown, None),
    ] {
        let mut fake = Fake::new(&[], |_| state.clone());
        let until = fake.until();
        assert_eq!(until_free(&mut fake, until), Err(StillHeld { holder }));
        assert!(fake.passed >= WAIT && fake.passed < WAIT + ms(200));
    }
}

/// External design §19.5: **the wait has one bound.** Daemons that keep taking the store, each
/// stopped in turn, do not move it: at the bound the one that holds the store is named, and no
/// further one is stopped. Each is waited for no longer than what is left. (`mutation: the bound
/// counted again for each daemon stopped`; `mutation: a daemon stopped at the bound`)
#[test]
fn ed_19_5_the_wait_has_one_bound_however_many_daemons_are_stopped() {
    // A new daemon every 400 ms, for good: the pid is the number of its turn.
    let turn = |at: Duration| u32::try_from(at.as_millis() / 400).unwrap() + 1;
    let daemons: Vec<u32> = (1..=100).collect();
    let mut fake = Fake::new(&daemons, |at| held(turn(at)));
    let until = fake.until();
    assert_eq!(
        until_free(&mut fake, until),
        Err(StillHeld {
            holder: Some(turn(WAIT))
        })
    );
    assert_eq!(fake.passed, WAIT);
    assert_eq!(fake.stopped.len(), 25, "{:?}", fake.stopped);
    for (at, left) in &fake.left {
        assert_eq!(*left, WAIT - *at);
    }
}

/// [`first_holder`], with a bound of `WAIT` from now.
fn first(fake: &mut Fake<impl FnMut(Duration) -> LockState>) -> Held {
    let until = fake.until();
    first_holder(fake, until)
}

/// External design §19.5: a stop that found no daemon answering takes a daemon's hold of the
/// store at once, and a free store; something else only once it has stayed so, so that a daemon
/// that had not yet recorded itself, and a reader's test of the lock, are not taken for it.
/// (`mutation: another's taken at once`)
#[test]
fn ed_19_5_a_stop_with_no_daemon_answering_looks_whose_the_store_is() {
    let mut fake = Fake::new(&[7], |_| held(7));
    assert_eq!(first(&mut fake), Held::Daemon(7));
    assert_eq!(fake.passed, ms(0));
    let mut fake = Fake::new(&[7], |_| LockState::Free);
    assert_eq!(first(&mut fake), Held::Free);
    let mut fake = Fake::new(&[7], |_| held(9));
    assert_eq!(first(&mut fake), Held::Other(9));
    assert!(
        fake.passed >= CONFIRM && fake.passed <= CONFIRM + POLL,
        "{:?}",
        fake.passed
    );
    // Held with no record, then recorded as a daemon's: it was a daemon all along.
    let mut fake = Fake::new(&[7], |at| {
        if at < ms(100) {
            LockState::Held(None)
        } else {
            held(7)
        }
    });
    assert_eq!(first(&mut fake), Held::Daemon(7));
    // Held for an instant by a reader's test.
    let mut fake = Fake::new(&[7], |at| {
        if at < ms(50) {
            LockState::Held(None)
        } else {
            LockState::Free
        }
    });
    assert_eq!(first(&mut fake), Held::Free);
    // A lock that cannot be tested is not taken for a free one, nor for another's: it is waited
    // on as a daemon's hold is, within the bound, and only then said to be untold (018f-5).
    // (`mutation: first_holder acts on Unknown at CONFIRM`; `mutation: Unknown acted on as free`)
    let mut fake = Fake::new(&[7], |_| LockState::Unknown);
    assert_eq!(first(&mut fake), Held::Unknown(Untold::Lock));
    assert!(
        fake.passed >= WAIT && fake.passed <= WAIT + POLL,
        "{:?}",
        fake.passed
    );
    // The same for a holder with no record.
    let mut fake = Fake::new(&[7], |_| LockState::Held(None));
    assert_eq!(first(&mut fake), Held::Unknown(Untold::Record));
    assert!(fake.passed >= WAIT && fake.passed <= WAIT + POLL);
    // What cannot be told for longer than CONFIRM, and then is free: the store is free, not untold.
    let mut fake = Fake::new(&[7], |at| {
        if at < CONFIRM * 10 {
            LockState::Unknown
        } else {
            LockState::Free
        }
    });
    assert_eq!(first(&mut fake), Held::Free);
    assert!(fake.passed >= CONFIRM * 10 && fake.passed < WAIT);
    // ... or a daemon's.
    let mut fake = Fake::new(&[7], |at| {
        if at < CONFIRM * 10 {
            LockState::Held(None)
        } else {
            held(7)
        }
    });
    assert_eq!(first(&mut fake), Held::Daemon(7));
    assert!(fake.passed >= CONFIRM * 10 && fake.passed < WAIT);
    // Another's, read and confirmed, is acted on at CONFIRM as before, and not waited on.
    let mut fake = Fake::new(&[7], |at| {
        if at < ms(100) {
            LockState::Unknown
        } else {
            held(9)
        }
    });
    assert_eq!(first(&mut fake), Held::Other(9));
    assert!(fake.passed < WAIT, "{:?}", fake.passed);
    // A look that fails once, and then reads a daemon, is a daemon's hold.
    let mut fake = Fake::new(&[7], |at| {
        if at < ms(100) {
            LockState::Unknown
        } else {
            held(7)
        }
    });
    assert_eq!(first(&mut fake), Held::Daemon(7));
}
