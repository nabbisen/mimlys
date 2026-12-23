//! **Part of the mimlys program, not a library.** The Rust items of `mimlys` are not covered
//! by semantic versioning and may change in any release; only the program's contract is covered
//! (the compatibility policy, external design §22.6, and the contract's page). Use the `mimlys`
//! program (a release archive, or `cargo install mimlys --locked`); do not depend on this
//! crate's library.
//!
//! The mimlys command line and runtime host (RFC 010; external design §19).
//!
//! The binary embeds the runtime: one process per command, the data
//! directory locked while it runs, the operating-system user as the
//! identity. This library exposes the pieces so that the test harness
//! (`mimlys-testloop`) drives the same code as the commands.

// The output of the command line is written in `output` only, each write with its error handled,
// so that a closed pipe is no panic and no exit 101 (REQ-CLI-009). A `println!` or an
// `eprintln!` would panic on one, and a handle taken with `std::io::stdout()` or `stderr()`
// outside `output` and the prompt's terminal is refused by `clippy.toml`. The unit tests may
// print: a test binary is not the command.
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::disallowed_methods)
)]
#![cfg_attr(
    test,
    allow(clippy::print_stdout, clippy::print_stderr, clippy::disallowed_methods)
)]

#[doc(hidden)]
pub mod app;
#[doc(hidden)]
pub mod backends;
#[doc(hidden)]
pub mod cli;
#[doc(hidden)]
pub mod client;
#[doc(hidden)]
pub mod commands;
#[doc(hidden)]
pub mod config;
#[doc(hidden)]
pub mod daemon;
#[doc(hidden)]
pub mod download;
#[doc(hidden)]
pub mod embedded;
#[doc(hidden)]
pub mod follow;
#[doc(hidden)]
pub mod logging;
#[doc(hidden)]
pub mod machine;
#[doc(hidden)]
pub mod messages;
#[doc(hidden)]
pub mod output;
#[doc(hidden)]
pub mod probe;
#[doc(hidden)]
pub mod probe_results;
#[doc(hidden)]
pub mod prompt;
#[doc(hidden)]
pub mod readiness;
#[doc(hidden)]
pub mod registry;
#[doc(hidden)]
pub mod storage;
#[doc(hidden)]
pub mod target;
#[doc(hidden)]
pub mod toolchain;
#[doc(hidden)]
pub mod workspace;
