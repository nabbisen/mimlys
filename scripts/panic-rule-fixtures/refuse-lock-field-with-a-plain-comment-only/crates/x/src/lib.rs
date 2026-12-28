use std::sync::Mutex;
pub struct S {
    // Lock: recovered. One assignment (a plain comment is not the field's doc).
    a: Mutex<u8>,
}
