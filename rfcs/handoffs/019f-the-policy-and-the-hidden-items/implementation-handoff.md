# Handoff 019f: the compatibility policy, the hidden items, the exact pins

**Status (2026-12-23):** reviewed (#337): sound; 019f-2, below, is added to #337 before it lands (review `.git-exclude/reviewed/handoff-019f/README.md`).
**RFC.** 019, decision 8 as amended by Amendment 2 (option B, the owner's choice of 2026-12-23); 1.0 condition 3.
**Spec.** External design §22.6 (the policy, new) and §3 (the tiers are the architecture's boundaries; no `Executor` or `ApprovalChannel` trait). REQ-MAIN-001 and REQ-ARCH-004 are amended.
**For.** The agent. Open one PR from `main`, with one commit per item.
**Not in it:**
- cargo-semver-checks: nothing in Rust is covered, so it would check nothing;
- covering any Rust tier;
- the release's version (019g). Item 3's pins follow the version wherever it is.

**Why.** At 1.0, Cargo's semantic versioning binds every public item of the six crates, whatever the documents say. There are about 2 700 `pub` declarations today (`grep` of `pub fn|struct|enum|trait|type|const|static|mod|use` in `crates/*/src`), and they look like an API that nobody keeps as one. Amendment 2 decides that nothing in Rust is promised. This handoff makes the crates say so, keeps it so mechanically, and pins the crates to each other.

## 1. Every public item hidden; each crate says what it is

- **`#[doc(hidden)]` on every public item at the root of each library crate:**
  - every `pub mod` and `pub use`, and any other `pub` item declared in `lib.rs`;
  - the items under `#[cfg(...)]` too (`fake_admission`, `testserver`, `mock`, `daemon_pipe`, …);
  - `mimlys::cli` already carries it.
- **Only the root needs the attribute.** An item can be reached from outside only through the crate's root, and `#[macro_export]` is used nowhere today. Do not add the attribute inside the modules.
- **The statement opens each crate's top-level documentation** (`//!` in `lib.rs`), in these words, with the crate's name:

  > **Part of the mimlys program, not a library.** The Rust items of `<crate>` are not covered by semantic versioning and may change in any release; only the program's contract is covered (the compatibility policy, external design §22.6, and the contract's page). Depend on the `mimlys` program, not on this crate.

  - The sentence before the first semicolon is the marker that item 2 checks. Keep it word for word.
  - **Keep each crate's explanation of its parts** after the statement, as it is. It is for maintainers, and it is true.
- **Each crate's `description` in `Cargo.toml` begins** "Part of the mimlys program, not a library: " and then says what the crate holds.
  - The `mimlys` crate is the program. Its description stays as it is, and its library's documentation carries the statement.
  - The workspace's description is the program's, and is unchanged.
- **`cargo doc --workspace --no-deps` gives no new warning.**
  - Check the result by reading `target/doc/<crate>/all.html` for each crate: it lists no item.
  - Say in the request what you saw, crate by crate.
- **Nothing else changes.** No path, no visibility and no code: `#[doc(hidden)]` changes only what the documentation shows, and what tools such as cargo-semver-checks treat as public.

## 2. The guard: a check that keeps the hiding whole

- **`scripts/check-hidden.sh`**, run in the `rules` job, after `check-req-tests.sh`. It needs no build. It reads each `crates/*/src/lib.rs` and **fails, naming the file and line**, when:
  - a `pub` item at the root (not `pub(crate)` or `pub(super)`) is not preceded by `#[doc(hidden)]`. Other attributes, comments and blank lines may stand between the attribute and the item, but no other item;
  - a `#[macro_export]` appears anywhere in `crates/*/src`;
  - the crate's top-level documentation lacks the marker, "Part of the mimlys program, not a library."
- **Its test:** `scripts/test-check-hidden.sh`, with fixtures, as `test-check-dco.sh` and the book-blocks fixtures are. Run it in the same job.
  - It shows each refusal with its fixture, and that a correct root passes. The correct roots include an attribute between `#[doc(hidden)]` and the item, a `#[cfg]` item, and a multi-line `pub use`.
- **Mutations, each recorded in the request with the check's output:**
  1. Remove `#[doc(hidden)]` from one module of `mimlys-core`: the check fails, naming it.
  2. Remove the statement from one crate: the check fails.
  3. Add a `#[macro_export]` macro: the check fails.
  4. Weaken the check so that it reads only `pub mod`: the test fails on its `pub use` fixture.
- **One row in `docs/src/maintainers/repository-guards.md`**, as its other checks have: what the check refuses, and why (§22.6).

## 3. The internal pins are exact

- **Every dependency of one mimlys crate on another names exactly the workspace's version** (`=0.15.0` today), in `[dependencies]` and `[dev-dependencies]` alike.
- **Recommended: declare them once,** in the root `Cargo.toml`'s `[workspace.dependencies]` (`mimlys-core = { path = "crates/mimlys-core", version = "=0.15.0" }`, …). Each crate then says `mimlys-core = { workspace = true }`, with `features = [...]` where it has them today.
  - The version is then written in two places of one file: `[workspace.package]` and these lines. A release moves them together.
  - If you find a reason not to do it this way, say it in the request.
- **A version moved without its pins fails loudly.**
  - Set `[workspace.package]`'s version to `0.15.1` alone: `cargo metadata` (and every build) refuses. Record its error in the request, then revert.
  - No release can then pair crates of two versions.
- **The `package` job (packaging dry run) stays green.** Run what the job runs (`cargo publish --workspace --dry-run`) locally, and say what it printed.
- **`Cargo.lock` does not change,** apart from what the move to workspace dependencies writes, which should be nothing. Say so.

## 4. The policy, written for its readers

- **`docs/src/maintainers/contract.md`:**
  - **A new row:** "The Rust items of the six crates". It says that they are hidden and not covered, and that the crates carry the program's version and depend on each other at exactly it (§22.6).
  - **A section "The compatibility policy"** replaces the section "What is not on this page". It is §22.6 in a reader's words, with the same rules:
    - what is covered;
    - what is major, minor and patch from 1.0.0;
    - what is not covered;
    - how long a configuration or store version stays readable;
    - the crates.
  - Link to §22.6 rather than copying its every line. Where the two could disagree, §22.6 decides; say so on the page.
- **`CHANGELOG.md`:**
  - **The header** keeps its first sentence, and then says:
    - that versions follow semantic versioning over the program's contract, whose parts and policy are on the contract's page. Link to `docs/src/maintainers/contract.md` on GitHub (the book's copy appears only at the release);
    - that the crates' Rust items are not covered;
    - that before 1.0.0 a change to the contract that is not an addition is announced under "Changed".
  - **`[Unreleased]`, Changed:** every public item of the six crates is hidden from their documentation and is not covered by semantic versioning, and the crates depend on each other at exactly their own version (RFC 019 Amendment 2).
- **Nothing in the book's other pages** promises a Rust API today. `grep` for "embed", "library" and "API" in `docs/src`, and say what you found.

## Acceptance

- Items 1 to 4, each with its commit.
- Item 2's four mutations and item 3's mutation are recorded with their output.
- `scripts/check-rfcs.sh`, `scripts/check-doc-refs.sh`, `scripts/check-hidden.sh` and its test pass locally.
- Every CI job is green, with the skip lines at their baselines:
  - not served: 28, 28, 21, 25;
  - skipped tests: 0, 0, 0, 2;
  - other skips: 0, 0, 0, 2.

  No code changed, so they must not move.
- If you meet a public item whose hiding would make something untrue, stop and ask in the request: a doc page that tells a reader to use it, or a test outside the workspace that needs it.

## After review: 019f-2 (four small corrections, on #337 before it lands)

**Status (2026-12-23):** open.
**From.** The review of 019f (`.git-exclude/reviewed/handoff-019f/README.md`).
**For.** The lead, or the agent when it is back. Add one commit to **#337**, then push once. #337 lands as one fast-forward once every job of its head is green.

1. **The statement's last sentence, in all six crates.** The handoff's words were mine, and they were wrong for the `mimlys` crate: they told a reader of `mimlys` to depend on the `mimlys` program and not on `mimlys`. Replace "Depend on the `mimlys` program, not on this crate." with:

   > Use the `mimlys` program (a release archive, or `cargo install mimlys --locked`); do not depend on this crate's library.

   The marker sentence is unchanged, so the check needs nothing.
2. **`contract.md`'s definition of "not covered"** (the paragraph under the introduction) still gives one reason only, "when only two processes of one release ever exchange it". The new row has another reason. Make it: "A part is **not covered** when only two processes of one release ever exchange it, or when it is the program's own parts (the Rust items of its crates); the reason is in its row."
3. **The guard misses a macro exported through `cfg_attr`.**
   - The review's mutation was `#[cfg_attr(all(), macro_export)]` over a `macro_rules!` in `mimlys-model`'s `lib.rs`: `check-hidden.sh` exited 0.
   - Refuse `macro_export` wherever it stands in an attribute, not only at an attribute's start. A word in a comment may be refused too: a false refusal costs a reworded comment, and a missed one costs the guard.
   - Add one fixture (`refuse-macro-export-cfg-attr`), and record the mutation's exit before and after.
4. **`CHANGELOG.md`, the three entries of `[Unreleased]`, Changed, that say "the adapter SPI that 1.0 freezes"** (handoffs 019a, 019a-3 and 019b; your question 1). They are no longer true. In each, change "**for integrators who implement or call `Persistence`**, the adapter SPI that 1.0 freezes" to "**for anyone who implements or calls `Persistence`**, which is not covered (external design §22.6)". The rest of each entry stays.

**Not changed (your question 2):** the `classify` link in `probe.rs`. It was a warning before 019f, it is one now, and it is in a module nobody's documentation shows. It changes no reader's view, and a change to a code file is not worth it here.

**Acceptance:**
- The four corrections.
- The guard's new fixture and the mutation recorded.
- `check-hidden.sh`, its test and `--mutants` pass.
- Every CI job is green, with the skip lines at their baselines.
