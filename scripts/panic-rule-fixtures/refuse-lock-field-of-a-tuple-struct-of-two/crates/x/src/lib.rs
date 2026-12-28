use std::sync::Mutex;
/// Lock: recovered. One push (the struct's doc is not the field's when there are two).
pub struct S(
    Mutex<u8>,
    Mutex<u8>,
);
