use std::sync::{Condvar, Mutex};
fn f(c: &Condvar, g: std::sync::MutexGuard<'_, u8>) {
    let _ = c.wait_timeout(g, std::time::Duration::ZERO);
}
