use std::sync::Mutex;
fn f(m: &Mutex<u8>) {
    let _ = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::panic::catch_unwind(|| 1);
}
