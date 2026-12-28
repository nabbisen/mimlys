use std::sync::Mutex;
pub struct S {
    /// Lock: recovered. One assignment.
    a: Mutex<u8>,
    #[cfg(test)]
    b: u8,
    /// The field after the test-only one is production.
    late: Mutex<u8>,
}
