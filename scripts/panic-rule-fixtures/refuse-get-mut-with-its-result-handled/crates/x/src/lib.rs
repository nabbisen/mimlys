fn f(m: &mut std::sync::Mutex<u8>) -> u8 {
    *m.get_mut().unwrap()
}
