use std::sync::{Condvar, Mutex};
fn f(m: &Mutex<u8>) {
    m.clear_poison();
}
