use std::sync::{Condvar, Mutex};
fn f(m: &Mutex<u8>) -> u8 {
    *m
        .lock()
        .unwrap()
}
