use std::sync::Mutex;
pub struct S {
    /// Lock: recovered. One assignment.
    a: Mutex<u8>,
    /// What it holds, and nothing of its class.
    b: Mutex<u8>,
}
