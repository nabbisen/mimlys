use std::sync::{Condvar, Mutex};
#[cfg(not(test))]
fn f(m: &Mutex<u8>) -> u8 {
    *m.lock().unwrap()
}
