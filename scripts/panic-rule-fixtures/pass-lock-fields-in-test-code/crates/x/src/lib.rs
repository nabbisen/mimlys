use std::sync::Mutex;
pub struct S {
    /// Lock: recovered. One assignment.
    a: Mutex<u8>,
    #[cfg(test)]
    /// A test-only field: no class is asked of it.
    hook: Mutex<Option<u8>>,
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    struct Probe {
        seen: Mutex<Vec<u8>>,
    }
}

#[cfg(test)]
type Hook = Box<Mutex<u8>>;
