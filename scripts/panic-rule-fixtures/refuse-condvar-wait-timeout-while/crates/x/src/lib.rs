use std::sync::{Condvar, Mutex};
fn f(c: &Condvar, g: std::sync::MutexGuard<'_, u8>) {
    let _ = c.wait_timeout_while(g, std::time::Duration::ZERO, |v| *v == 0);
}
