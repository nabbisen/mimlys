use std::sync::{Condvar, Mutex};
fn f(m: &Mutex<u8>) -> bool {
    m.is_poisoned()
}
