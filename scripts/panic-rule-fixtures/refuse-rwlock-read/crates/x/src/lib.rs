use std::sync::RwLock;
fn f(m: &RwLock<u8>) -> u8 {
    *m.read().unwrap()
}
