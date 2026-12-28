//! The helpers of the panic rule. A helper that ends the process is run in a child process (the
//! test binary itself, running one test with the variable set), and its exit code is read.

use super::*;
use std::process::Command;
use std::sync::Arc;

const CHILD: &str = "MIMLYS_GUARD_TEST_CHILD";

/// Runs the test `name` again as a child (the child sees the variable `CHILD`) and returns its
/// exit code and standard error. **A child that is not over within 30 s is killed and the test
/// fails** (a helper that waits for ever where it should end the process is a defect, not a hang
/// of the suite).
fn child(name: &str) -> (Option<i32>, String) {
    use std::io::Read;
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("guard::tests::{name}"), "--nocapture"])
        .env(CHILD, "1")
        .stderr(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    // 1500 looks of 20 ms: 30 s, counted (the clock is `Clock`'s alone, REQ-ARCH-006).
    let mut looks = 0;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        looks += 1;
        if looks > 1500 {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the child test {name} did not end within 30 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    (status.code(), reader.join().unwrap())
}

fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

fn poisoned<T: Send + 'static>(value: T) -> Arc<Mutex<T>> {
    let lock = Arc::new(Mutex::new(value));
    let held = Arc::clone(&lock);
    let _ = std::thread::spawn(move || {
        let _guard = held.lock().unwrap();
        panic!("the panic that poisons the lock");
    })
    .join();
    assert!(lock.is_poisoned());
    lock
}

#[test]
fn a_recovered_lock_is_cleared_and_used_after_a_panic() {
    let lock = poisoned(7_u32);
    {
        let mut guard = lock.recovered();
        assert_eq!(*guard, 7);
        *guard = 8;
    }
    assert!(!lock.is_poisoned(), "the poison is cleared, not met again");
    assert_eq!(*lock.recovered(), 8);
}

#[test]
fn a_recovered_lock_with_whole_data_is_used() {
    let lock = poisoned(1_u32);
    assert_eq!(*lock.recovered_if(|n| *n == 1), 1);
}

#[test]
fn a_recovered_lock_whose_data_is_not_whole_ends_the_process() {
    if is_child() {
        let lock = poisoned(1_u32);
        drop(lock.recovered_if(|_| false));
        unreachable!("the process ended");
    }
    let (code, _) = child("a_recovered_lock_whose_data_is_not_whole_ends_the_process");
    assert_eq!(code, Some(EXIT_AFTER_A_DEFECT));
}

#[test]
fn an_ending_lock_that_no_panic_touched_is_used() {
    let lock = Mutex::new(3_u32);
    assert_eq!(*lock.ending(), 3);
}

#[test]
fn an_ending_lock_left_by_a_panic_ends_the_process_with_code_101() {
    if is_child() {
        let lock = poisoned(1_u32);
        drop(lock.ending());
        unreachable!("the process ended");
    }
    let (code, _) = child("an_ending_lock_left_by_a_panic_ends_the_process_with_code_101");
    assert_eq!(code, Some(101));
}

#[test]
fn an_ending_lock_ends_the_process_inside_a_containment_too() {
    if is_child() {
        let lock = poisoned(1_u32);
        // A panic here would be caught by the containment, so the helper must not rely on one.
        let _ = contain(|| {
            drop(lock.ending());
        });
        unreachable!("the containment did not stop the process from ending");
    }
    let (code, _) = child("an_ending_lock_ends_the_process_inside_a_containment_too");
    assert_eq!(code, Some(101));
}

#[test]
fn the_binarys_ender_is_asked_first_and_is_told_what_and_where() {
    fn ender(what: &str, file: &str, line: u32) -> ! {
        eprintln!("ENDER|{what}|{}|{}", file.ends_with("tests.rs"), line > 0);
        std::process::exit(7)
    }
    if is_child() {
        set_ender(ender);
        let lock = poisoned(1_u32);
        drop(lock.ending());
        unreachable!("the process ended");
    }
    let (code, stderr) = child("the_binarys_ender_is_asked_first_and_is_told_what_and_where");
    assert_eq!(code, Some(7), "the ender's own way of ending is used");
    assert!(
        stderr.contains(
            "ENDER|a lock whose data moves in several steps was left by a panic|true|true"
        ),
        "{stderr}"
    );
}

#[test]
fn a_wait_on_an_ending_lock_ends_the_process_when_the_lock_is_poisoned() {
    if is_child() {
        let pair = Arc::new((Mutex::new(false), Condvar::new()));
        let held = Arc::clone(&pair);
        let _ = std::thread::spawn(move || {
            let _guard = held.0.lock().unwrap();
            panic!("the panic that poisons the lock");
        })
        .join();
        // The lock is poisoned, so taking it ends the process before any wait.
        let guard = pair.0.ending();
        drop(pair.1.wait_ending(guard));
        unreachable!("the process ended");
    }
    let (code, _) = child("a_wait_on_an_ending_lock_ends_the_process_when_the_lock_is_poisoned");
    assert_eq!(code, Some(101));
}

#[test]
fn a_wait_on_a_recovered_lock_goes_on_after_a_panic() {
    let pair = Arc::new((Mutex::new(0_u32), Condvar::new()));
    let held = Arc::clone(&pair);
    let _ = std::thread::spawn(move || {
        let _guard = held.0.lock().unwrap();
        panic!("the panic that poisons the lock");
    })
    .join();
    let guard = pair.0.recovered();
    let (guard, timeout) =
        pair.1
            .wait_timeout_while_recovered(guard, Duration::from_millis(10), |n| *n == 0);
    assert!(timeout.timed_out());
    drop(guard);
    let waker = Arc::clone(&pair);
    let t = std::thread::spawn(move || {
        *waker.0.recovered() = 1;
        waker.1.notify_all();
    });
    let mut guard = pair.0.recovered();
    while *guard == 0 {
        guard = pair.1.wait_recovered(guard);
    }
    t.join().unwrap();
    assert_eq!(*guard, 1);
}

#[test]
fn a_contained_panic_is_returned_with_its_text_and_the_thread_is_marked_meanwhile() {
    use crate::panic_text::inside_containment;
    assert!(!inside_containment());
    assert!(contain(inside_containment).unwrap());
    assert!(!inside_containment(), "and no longer after it");
    let panicked =
        contain(|| -> u8 { panic!("the adapter's own text") }).expect_err("the panic is caught");
    assert_eq!(panicked.message, "the adapter's own text");
    assert!(!inside_containment());
}

/// The text, and that the panic is stopped. **No ending hook is installed in this test**, so it
/// cannot tell where the thread's mark is dropped: that is
/// `mimlys-exec`'s `a_panic_in_the_payloads_drop_is_contained_with_the_binaries_hook_installed`,
/// which has the binaries' hook (handoff 020b-3, item 2).
#[test]
fn a_panic_in_the_payloads_drop_is_stopped_too() {
    struct Bad;
    impl Drop for Bad {
        fn drop(&mut self) {
            panic!("a destructor of the payload");
        }
    }
    let panicked = contain(|| -> u8 { std::panic::panic_any(Bad) }).expect_err("caught");
    assert_eq!(panicked.message, "a panic with a payload that is not text");
}
