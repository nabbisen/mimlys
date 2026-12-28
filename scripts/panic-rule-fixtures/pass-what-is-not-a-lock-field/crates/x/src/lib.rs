use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

pub struct S {
    stop: AtomicBool,
    /// A tokio lock does not poison.
    gate: tokio::sync::Mutex<()>,
    names: Vec<String>,
}

fn f(m: &Mutex<u8>, n: u8) -> u8 {
    let local: Mutex<u8> = Mutex::new(n);
    let _ = local;
    n
}
