//! **Part of the mimlys program, not a library.** The Rust items of `mimlys-model` are not covered
//! by semantic versioning and may change in any release; only the program's contract is covered
//! (the compatibility policy, external design §22.6, and the contract's page). Use the `mimlys`
//! program (a release archive, or `cargo install mimlys --locked`); do not depend on this
//! crate's library.
//!
//! mimlys model backends: the fake backend used in tests and replay (M1) and
//! the OpenAI-compatible HTTP adapter (M4, RFC 008).
//!
//! Behaviour is specified in `docs/src/maintainers/requirements.md` §19.

#[doc(hidden)]
pub mod fake;
#[doc(hidden)]
pub mod openai;
#[doc(hidden)]
pub mod tls;

#[cfg(feature = "mock-server")]
#[doc(hidden)]
pub mod mock;
