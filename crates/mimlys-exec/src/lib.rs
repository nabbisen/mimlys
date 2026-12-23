//! **Part of the mimlys program, not a library.** The Rust items of `mimlys-exec` are not covered
//! by semantic versioning and may change in any release; only the program's contract is covered
//! (the compatibility policy, external design §22.6, and the contract's page). Use the `mimlys`
//! program (a release archive, or `cargo install mimlys --locked`); do not depend on this
//! crate's library.
//!
//! mimlys execution: built-in tools over capability handles, the worker
//! protocol and the worker's entry point, the Wasmtime sandbox, the
//! confinement interface with its platform backends, and (M6) host tools.
//!
//! Behaviour is specified in `docs/src/maintainers/requirements.md` and
//! `docs/src/maintainers/external-design.md`.

#[doc(hidden)]
pub mod builtin;
#[doc(hidden)]
pub mod confine;
/// The daemon's transport on Windows: a named pipe (REQ-CONF-010's second module of foreign calls).
#[cfg(windows)]
#[doc(hidden)]
pub mod daemon_pipe;
#[doc(hidden)]
pub mod frame;
#[doc(hidden)]
pub mod fsinfo;
#[doc(hidden)]
pub mod host_tool;
#[doc(hidden)]
pub mod interpreters;
#[doc(hidden)]
pub mod panic_hook;
#[doc(hidden)]
pub mod protocol;
#[doc(hidden)]
pub mod sandbox;
#[doc(hidden)]
pub mod tools;
#[doc(hidden)]
pub mod trace;
#[doc(hidden)]
pub mod worker;
#[doc(hidden)]
pub mod worker_main;

/// The skip helper of the unit tests (test code only, never shipped).
#[cfg(test)]
mod test_skip;
