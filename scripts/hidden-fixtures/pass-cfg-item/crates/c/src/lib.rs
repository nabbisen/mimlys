//! **Part of the mimlys program, not a library.** A fixture.
//!
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod fake;
#[doc(hidden)]
#[cfg(windows)]
pub mod pipe;
