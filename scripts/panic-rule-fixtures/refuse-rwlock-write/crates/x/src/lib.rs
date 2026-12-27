use std::sync::RwLock;
fn f(m: &RwLock<u8>) {
    *m.write().unwrap() = 1;
}
