use std::sync::Mutex;
pub struct S {
    // Lock: recovered. Each of the three is one assignment (a comment, not a doc comment).
    /// Not the class.
    a: Mutex<u8>,
    b: Mutex<u8>,
}
