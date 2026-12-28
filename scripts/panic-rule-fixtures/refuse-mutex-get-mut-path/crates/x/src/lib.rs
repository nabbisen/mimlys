fn f(m: &mut std::sync::Mutex<u8>) -> u8 {
    *std::sync::Mutex::get_mut(m).unwrap_or_else(|e| e.into_inner())
}
