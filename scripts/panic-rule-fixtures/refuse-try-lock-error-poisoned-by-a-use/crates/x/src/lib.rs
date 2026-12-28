use std::sync::TryLockError as T;
fn f(e: T<u8>) -> bool {
    // a rename of the type does not hide where it is named
    matches!(e, std::sync::TryLockError::Poisoned(_))
}
