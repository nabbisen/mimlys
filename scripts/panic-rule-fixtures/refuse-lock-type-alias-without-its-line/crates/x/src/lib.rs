use std::sync::{Arc, Mutex};
/// A shared list.
pub type Shared = Arc<Mutex<Vec<u8>>>;
