fn f(m: std::sync::Mutex<u8>) -> u8 {
    Mutex::into_inner(m).unwrap()
}
