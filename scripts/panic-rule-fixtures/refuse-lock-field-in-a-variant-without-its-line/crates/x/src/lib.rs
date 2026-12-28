use std::sync::Mutex;
pub enum E {
    V {
        m: Mutex<u8>,
    },
}
