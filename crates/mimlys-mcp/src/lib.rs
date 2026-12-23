//! **Part of the mimlys program, not a library.** The Rust items of `mimlys-mcp` are not covered
//! by semantic versioning and may change in any release; only the program's contract is covered
//! (the compatibility policy, external design §22.6, and the contract's page). Use the `mimlys`
//! program (a release archive, or `cargo install mimlys --locked`); do not depend on this
//! crate's library.
//!
//! mimlys MCP client adapter (RFC 009): MCP servers as child processes with
//! an explicit environment, discovery and import of their tools under
//! bounds, effects from the administrator's declaration, pinning per task,
//! calls with deadlines and cancellation, results validated against the
//! pinned output schema. The protocol SDK (`rmcp`, pinned to the version
//! rypsok ships with) stays inside this crate (REQ-ARCH-002).
//!
//! Behaviour is specified in `docs/src/maintainers/requirements.md` §21
//! (REQ-MCP) and `docs/src/maintainers/external-design.md` §11.1.

#[doc(hidden)]
pub mod client;
#[doc(hidden)]
pub mod import;
#[doc(hidden)]
pub mod lines;
#[doc(hidden)]
pub mod server;
#[doc(hidden)]
pub mod stderr;
#[doc(hidden)]
pub mod tools;

#[cfg(feature = "test-server")]
#[doc(hidden)]
pub mod testserver;

#[doc(hidden)]
pub use server::{Declaration, ServerConfig};
#[doc(hidden)]
pub use tools::{McpTools, ServerStatus};
