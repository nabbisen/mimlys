use std::sync::{Condvar, Mutex};
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn t() {
        let m = Mutex::new(1);
        assert_eq!(*m.lock().unwrap(), 1);
        let _ = std::panic::catch_unwind(|| 1);
    }
}
