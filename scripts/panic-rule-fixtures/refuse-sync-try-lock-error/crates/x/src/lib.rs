use std::sync::TryLockError;
fn f(e: TryLockError<u8>) -> bool { matches!(e, TryLockError::WouldBlock) }
