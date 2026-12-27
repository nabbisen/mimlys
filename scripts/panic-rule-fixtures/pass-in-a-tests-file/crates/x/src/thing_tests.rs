fn t(m: &std::sync::Mutex<u8>) {
    let _ = m.lock();
}
