//! **Part of the mimlys program, not a library.** The Rust items of `mimlys-core` are not covered
//! by semantic versioning and may change in any release; only the program's contract is covered
//! (the compatibility policy, external design §22.6, and the contract's page). Use the `mimlys`
//! program (a release archive, or `cargo install mimlys --locked`); do not depend on this
//! crate's library.
//!
//! mimlys core: task state machine, decision schema, validation, grants,
//! effects, approvals, context assembly, recovery logic, and the adapter SPI.
//!
//! Behaviour is specified in `docs/src/maintainers/requirements.md` and
//! `docs/src/maintainers/external-design.md`. This crate has no I/O and no
//! protocol dependency (REQ-ARCH-002); everything that needs time or
//! identifiers takes a [`clock::Clock`] and an [`ids::IdSource`]
//! (REQ-ARCH-006).
//!
//! What lives here (milestones M1 to M6b): identifiers, the clock, canonical
//! hashing and the task and action state machines (`task`, `action`, `step`,
//! `event`); the decision schema, strict parsing and the twelve-stage
//! validator (`decision`, `schema`, `tool`, `path`, `validate`); effects,
//! grants, the policy ceiling and approvals (`effect`, `grant`, `policy`,
//! `hooks`, `approval`, `question`); observations and context assembly
//! (`observation`, `context`); snapshots as pure data and the recovery plan
//! (`snapshot`, `recovery`); the confinement vocabulary and host-tool
//! declarations (`confine`, `host_tool`); the runtime's step loop and control
//! API (`runtime`, with its requests and responses in `api`); and the adapter SPI (`spi`).

#[doc(hidden)]
pub mod action;
#[doc(hidden)]
pub mod api;
#[doc(hidden)]
pub mod approval;
#[doc(hidden)]
pub mod bound;
#[doc(hidden)]
pub mod clock;
#[doc(hidden)]
pub mod confine;
#[doc(hidden)]
pub mod context;
#[doc(hidden)]
pub mod debug_seam;
#[doc(hidden)]
pub mod decision;
#[doc(hidden)]
pub mod driver;
#[doc(hidden)]
pub mod effect;
#[doc(hidden)]
pub mod effort;
#[doc(hidden)]
pub mod event;
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod fake_admission;
#[doc(hidden)]
pub mod grant;
#[doc(hidden)]
pub mod guard;
#[doc(hidden)]
pub mod hash;
#[doc(hidden)]
pub mod hooks;
#[doc(hidden)]
pub mod host_tool;
#[doc(hidden)]
pub mod ids;
#[doc(hidden)]
pub mod limits;
#[doc(hidden)]
pub mod log_span;
#[doc(hidden)]
pub mod native;
#[doc(hidden)]
pub mod newer;
#[doc(hidden)]
pub mod observation;
#[doc(hidden)]
pub mod panic_text;
#[doc(hidden)]
pub mod path;
#[doc(hidden)]
pub mod plan_wait;
#[doc(hidden)]
pub mod policy;
#[doc(hidden)]
pub mod question;
#[doc(hidden)]
pub mod recovery;
#[doc(hidden)]
pub mod rejection;
#[doc(hidden)]
pub mod runtime;
#[doc(hidden)]
pub mod schema;
#[doc(hidden)]
pub mod snapshot;
#[doc(hidden)]
pub mod spi;
#[doc(hidden)]
pub mod step;
#[doc(hidden)]
pub mod task;
#[doc(hidden)]
pub mod tool;
#[doc(hidden)]
pub mod validate;

#[cfg(test)]
mod tests;
