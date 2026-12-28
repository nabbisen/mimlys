use std::sync::Mutex;
pub struct S {
    /// Lock: recovered.
    a: Mutex<u8>,
}
