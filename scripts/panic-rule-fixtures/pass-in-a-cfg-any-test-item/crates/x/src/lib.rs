use std::sync::{Condvar, Mutex};
#[cfg(any(test, feature = "test-support"))]
fn helper(m: &Mutex<u8>) -> u8 {
    *m.lock().unwrap()
}
