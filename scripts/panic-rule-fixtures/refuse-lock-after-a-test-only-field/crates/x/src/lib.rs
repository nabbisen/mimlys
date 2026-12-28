use std::sync::Mutex;
pub struct S {
    /// Lock: recovered. One assignment.
    a: Mutex<u8>,
    #[cfg(test)]
    b: u8,
}

fn f(m: &Mutex<u8>) -> u8 {
    // the first statement of the function after the struct
    *m.lock().unwrap()
}
