use std::sync::{Arc, TryLockError};
fn f(_: Arc<u8>, e: TryLockError<u8>) -> bool { matches!(e, TryLockError::WouldBlock) }
