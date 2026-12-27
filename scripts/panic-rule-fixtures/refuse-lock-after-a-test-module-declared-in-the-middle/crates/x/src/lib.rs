use std::sync::{Condvar, Mutex};
#[cfg(test)]
mod tests;

fn f(m: &Mutex<u8>) -> u8 {
    *m.lock().unwrap()
}
