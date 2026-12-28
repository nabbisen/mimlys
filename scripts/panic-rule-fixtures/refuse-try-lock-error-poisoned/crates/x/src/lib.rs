use std::sync::Mutex;
fn f(m: &Mutex<u8>) -> u8 {
    match m.try_lock() {
        Ok(g) => *g,
        Err(std::sync::TryLockError::Poisoned(p)) => *p.into_inner(),
        Err(_) => 0,
    }
}
