//! `m.lock().unwrap()` is what the rule refuses.
fn f() -> &'static str {
    // m.lock()
    /* c.wait(g) and catch_unwind */
    "m.lock() and m.read() and catch_unwind"
}
