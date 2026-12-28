fn f(m: std::sync::Mutex<u8>) -> u8 {
    m
        .into_inner()
        .expect("not poisoned")
}
