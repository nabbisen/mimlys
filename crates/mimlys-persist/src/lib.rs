//! **Part of the mimlys program, not a library.** The Rust items of `mimlys-persist` are not covered
//! by semantic versioning and may change in any release; only the program's contract is covered
//! (the compatibility policy, external design §22.6, and the contract's page). Use the `mimlys`
//! program (a release archive, or `cargo install mimlys --locked`); do not depend on this
//! crate's library.
//!
//! mimlys persistence: the SQLite store (external design §14.1, §16;
//! REQ-PERS-001 … 012) and, from M3, the content-addressed snapshot store.
//!
//! One database per data directory, WAL with synchronous FULL, owner-only
//! permissions, a lock that refuses a second runtime, forward-only
//! migrations, one transaction per transition with the event appended in
//! it, integrity rules at startup, and the recovery procedure.

#[doc(hidden)]
pub mod crash;
#[doc(hidden)]
pub mod integrity;
#[doc(hidden)]
pub mod metrics;
#[doc(hidden)]
pub mod reader;
#[doc(hidden)]
pub mod recovery;
#[doc(hidden)]
pub mod snapshots;
#[doc(hidden)]
pub mod sqlite;
#[doc(hidden)]
pub mod store;

#[doc(hidden)]
pub use reader::{LockState, ReadStore, lock_state, open_read_only};
#[doc(hidden)]
pub use sqlite::{SCHEMA_VERSION, Store, open};
