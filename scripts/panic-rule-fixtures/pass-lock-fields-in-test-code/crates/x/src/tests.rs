use std::sync::Mutex;
struct Probe {
    seen: Mutex<Vec<u8>>,
}
