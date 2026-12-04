use super::*;
use mimlys_persist::sqlite::Holder;

const POLL: Duration = Duration::from_millis(50);
const WAIT: Duration = Duration::from_secs(10);

/// A store whose lock is what `script` says at each moment, on a clock that only `pause` moves.
struct Fake<S: FnMut(Duration) -> LockState> {
    start: Instant,
    passed: Duration,
    script: S,
    /// The daemons that can be reached while they hold the lock.
    daemons: Vec<u32>,
    stopped: Vec<u32>,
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
            last: LockState::Free,
        }
    }
}

impl<S: FnMut(Duration) -> LockState> Looks for Fake<S> {
    fn now(&mut self) -> Instant {
        self.start + self.passed
    }

    fn lock(&mut self) -> LockState {
        self.last = (self.script)(self.passed);
        self.last.clone()
    }

    fn stop_another(&mut self) -> bool {
        let LockState::Held(Some(holder)) = &self.last else {
            return false;
        };
        if !self.daemons.contains(&holder.pid) || self.stopped.contains(&holder.pid) {
            return false;
        }
        self.stopped.push(holder.pid);
        true
    }

    fn pause(&mut self) {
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

/// External design §19.5: a lock seen free once is not yet a free store: **a daemon that waited
/// for it takes it a moment later**, and is stopped. (`mutation: one free look is enough`)
#[test]
fn ed_19_5_a_daemon_that_takes_the_lock_after_it_was_seen_free_is_stopped() {
    // Free at once; taken by a waiter 200 ms later; free again once it has ended.
    let mut fake = Fake::new(&[7], |at| {
        if at >= ms(200) && at < ms(600) {
            held(7)
        } else {
            LockState::Free
        }
    });
    assert_eq!(until_free(&mut fake, WAIT), Ok(()));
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
    assert_eq!(until_free(&mut fake, WAIT), Ok(()));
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
    assert_eq!(until_free(&mut fake, WAIT), Ok(()));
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
        assert_eq!(until_free(&mut fake, WAIT), Err(StillHeld { holder }));
        assert!(fake.passed >= WAIT && fake.passed < WAIT + ms(200));
    }
}

/// The wait is counted again from each daemon's answer: one that was stopped late has as long to
/// end as the first had.
#[test]
fn ed_19_5_the_wait_starts_again_after_each_daemon_stopped() {
    let late = WAIT - ms(500);
    let mut fake = Fake::new(&[8], |at| {
        if at < late {
            held(9)
        } else if at < late + ms(2000) {
            held(8)
        } else {
            LockState::Free
        }
    });
    assert_eq!(until_free(&mut fake, WAIT), Ok(()));
    assert_eq!(fake.stopped, vec![8]);
}
