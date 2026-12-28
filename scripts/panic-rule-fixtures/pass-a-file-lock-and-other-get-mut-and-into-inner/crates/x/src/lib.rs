use std::fs::File;
fn f(file: &File, cell: &mut std::cell::Cell<u8>, one: std::cell::Cell<u8>) -> bool {
    let _ = cell.get_mut();
    let _ = one.into_inner();
    match file.try_lock() {
        Ok(()) => true,
        Err(std::fs::TryLockError::WouldBlock) => false,
        Err(std::fs::TryLockError::Error(_)) => false,
    }
}
fn g(file: &File) -> bool {
    matches!(file.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
}
