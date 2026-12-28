use std::collections::HashMap;
use std::sync::{Condvar, Mutex};
use std::sync::Arc;

pub struct S {
    /// What it is.
    /// Lock: recovered. One assignment of a whole value.
    a: Mutex<u8>,
    /// Lock: ending. Two steps under one lock: a panic between them leaves the set changed and
    /// the event not written.
    #[allow(dead_code)]
    b: Arc<Mutex<HashMap<u8,
        Vec<u8>>>>,
    /// Lock: recovered. One push.
    pub(crate) c: (Mutex<u64>, Condvar),
    /// Not a lock, and a tokio lock does not poison: neither needs the line.
    d: u8,
    e: tokio::sync::Mutex<u8>,
}

/// The one lock of this tuple struct is said in the doc of the struct.
/// Lock: recovered. One push or one pop.
#[derive(Default)]
struct T(Mutex<Vec<u8>>);

enum E {
    V {
        /// Lock: recovered. One assignment.
        m: Mutex<u8>,
    },
}

/// Lock: recovered. One insert or one remove.
pub type Shared = Arc<Mutex<Vec<u8>>>;
