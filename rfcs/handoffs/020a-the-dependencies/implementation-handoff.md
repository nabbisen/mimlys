# Handoff 020a: the dependencies, moved unless a covered part would change

**Status (2026-12-26):** open.
**RFC.** 020, decision 1.
**Spec.** REQ-ARCH-007 (pinned engines: Wasmtime and rmcp do **not** move here); external design §22.6 (the policy); `docs/src/maintainers/contract.md` (what is covered); `docs/src/upgrading.md` ("Going back").
**For.** The agent. Open one draft PR from `main`, with **one commit per item below**, so that a regression bisects to one crate.
**Return.** `.git-exclude/review-requests/020a-the-dependencies/README.md`.

**The machine's limit:** the handoffs' common rule, `nice -n 40`, `taskset`, and the thermal guard. Read the temperature in its own command, right before each build.

## Why, and the one rule

0.16.0 promised that "1.0.0 follows with no change to any part that the contract's page covers". 1.0.0 is the line people will stay on longest. It should start on current dependencies, so that its patch releases can keep taking fixes.

**The rule (RFC 020 decision 1).** A dependency moves to its current major version **unless the move changes what the program accepts, refuses or prints in a covered part.** Such a move waits for 1.1, where it is announced as an addition.

- When you find such a change, stop that item. Say what changes, with the evidence, and go on with the others.
- Do not work around a change in a way that hides it.

**What the architect measured at `41217b5`,** in a scratch worktree, on Linux, with `cargo check --workspace --all-targets`:
- With reqwest 0.13, rusqlite 0.44, similar 3, base64 0.23, cap-std 4 and process-wrap 11, the workspace type-checks with no change.
- jiff 1 needs one change: `mimlys-core/src/clock.rs:54`, `to_zoned`.
- windows-sys and the Windows paths were not checked.
- No new major raises the Rust floor above mimlys's 1.97. The highest is rusqlite 0.44's, 1.89.

A type-check is not evidence of behaviour. The tests, and the reading below, are.

## The items, in this order

### 1. `cargo update` within the ranges

At `41217b5` it moved 11 packages. List what moved in the request, as `cargo update` printed it.

### 2. jiff 0.2 → 1

- The one call at `clock.rs:54`.
- Say whether any time the program prints or stores changes form. The events' timestamps are covered. A test that holds a timestamp's text must pass unchanged; name it.

### 3. base64 0.22 → 0.23

Say where it is used (`mimlys-exec`), and that what it encodes or decodes is unchanged.

### 4. windows-sys 0.60 → 0.101

- Windows only. CI's Windows job is the check.
- If its API moved for a call mimlys makes, change only the call, and list each one.

### 5. rusqlite 0.41 → 0.44 (the bundled SQLite)

- **The SQLite version.** Name the bundled version (0.41.0 of `libsqlite3-sys` bundles 3.55.0). Read SQLite's release notes from 3.54.1 to it, and report:
  - any change to the file format, or to a default that mimlys relies on: the journal mode, `foreign_keys`, `synchronous`, and whatever the store's open sets;
  - any security fix.
- **Going back.** 0.16.0 must still open a store that the moved build wrote, as `upgrading.md`'s "Going back" paragraph promises for every release. Show it, and say how: steps and output.
  - The store's `SCHEMA_VERSION` and `RECORD_VERSION` do not move. If the move seems to need either to, stop: that is a major change.
- **The CHANGELOG** gets one line under `## [Unreleased]`, "Changed": the bundled SQLite, from 3.54.1 to its new version. If a security fix applies, the line goes under "Security" instead, and says so.

### 6. similar 2 → 3: only with the diffs unchanged, byte for byte

The diffs that `promote` shows and `promote --patch` writes come from `similar::TextDiff::from_lines(…).unified_diff()` (`crates/mimlys/src/workspace/snapshot.rs:859`).

- **First, in its own commit with similar 2:** a test that holds the exact text of the diffs of known changes. Name any existing test that already does, and add only what it lacks. The cases:
  - a line changed;
  - lines added at the start and at the end;
  - a file whose last line has no newline, before and after;
  - a file emptied;
  - CRLF lines;
  - two hunks far apart.
- **Then the move.** The test must pass unchanged.
- **If any byte differs,** stop this item and give the difference. similar then waits for 1.1.
- **Mutation:** change the header's form (`a/` to `x/`). The test must fail.

### 7. cap-std 3 → 4 (the workspace's directory handles)

- **Read its changes between 3.4.6 and the new version.** Report every change to:
  - path resolution;
  - symbolic links and `..`;
  - opening with or without following;
  - permissions;
  - errors returned for a refused path.
- **Change only calls whose API moved,** and list each one.
- **The hostile corpus and the clause suites run unchanged** on the three platforms. Name them in the request.
- **If a change to what is refused, or how, appears,** stop and report it. A refusal's kind and `detail` are covered.

### 8. process-wrap 10 → 11 (the MCP servers' process trees)

- **Read its changes.** Report every change to:
  - the process group and session (Unix);
  - the Job Object (Windows);
  - kill-on-drop;
  - how a tree is killed and waited for.
- **The MCP tests that kill a server's tree** pass unchanged on the three platforms. Name them.

### 9. reqwest 0.12 → 0.13, keeping today's behaviour

**Today's behaviour, which must not change:**
- **The encryption library is ring, and the trusted roots are the built-in Mozilla roots** (`webpki-roots`). `Cargo.lock` holds `ring` and `webpki-roots`, and neither `aws-lc-rs`, `rustls-native-certs` nor `rustls-platform-verifier`.
- **A model's backend:** no proxy (`no_proxy()`) and no redirect followed (`Policy::none()`, THR-30), `crates/mimlys-model/src/openai.rs:243-247`.
- **A download** (`crates/mimlys/src/download.rs:200`): the environment's proxy, as today, and the user agent.
- **HTTP/1.1 only:** no `http2` feature.
- **The `json` and `charset` features**, or what 0.13 names them.

**What the architect saw:** 0.13's `rustls` feature brings `aws-lc-rs`. Find how 0.13 lets a build keep ring and the built-in roots (a feature without a provider, and the provider and roots chosen explicitly, or what 0.13 offers).

**Show it:**
- `cargo tree -i aws-lc-rs --target all` and `cargo tree -i rustls-platform-verifier --target all` find nothing;
- `cargo tree -i ring` and `cargo tree -i webpki-roots` find reqwest.

**The tests:**
- the redirect tests (`crates/mimlys-model/src/openai/tests/redirect.rs`) pass unchanged;
- name the test that holds `no_proxy` for a backend. If there is none, add one: a proxy variable set to an address that refuses, and a backend on loopback that answers. The request must reach the backend;
- the download's tests pass unchanged.

**If 0.13 cannot keep one of these,** stop this item before taking the alternative, and measure it:
- for aws-lc-rs: the build on the three platforms, the time and needs of a clean `cargo install` (a C compiler, CMake, NASM on Windows), `deny.toml`'s licenses, the Rust floor;
- for other roots: what changes for a user behind a proxy that inspects TLS, and on each platform.

Report it. The architect decides at review.

### 10. toml stays at 0.8 (decided; do not move it)

- Every maintained line of toml, 0.9.12 and 1.x included, reads TOML 1.1, so it accepts files that 0.16.0 refuses. The configuration file is a covered part. toml moves in 1.1, announced as an addition.
- **In the request:** the date of the last release of the 0.8 line, and any open advisory against it. **If an advisory exists, stop and say so.** Do not move it on your own.

### 11. Not moved here

Wasmtime (on its long-term-support line, REQ-ARCH-007) and rmcp (3.17.0).

## The checks, for the whole PR

- **`cargo deny check` is green with no ignore.** Give its tail. Name any new crate in the graph, and its license.
- **`rust-version` stays 1.97,** and the job "minimum Rust version" is green.
- **The full CI is green, with the skip lines at the baselines:**
  - not served: 28, 28, 21, 25 (ubuntu-latest, ubuntu-24.04-arm, macos-latest, windows-latest);
  - skipped tests: 0, 0, 0, 2;
  - other skips of the served run: 0, 0, 0, 2;
  - Rosetta 0; minimum Rust version 0.

  A changed count is explained in the request, by name.
- **The model jobs are green on the three platforms:** reqwest carries every request to the engine.
- **The contract's page's test** (`crates/mimlys/tests/contract_page.rs`) passes unchanged: no version constant moved.

## The request

One section per item, each with:
- the version before and after;
- the date of the last release of the line we leave;
- what you read (changelogs, release notes), and the changes that touch mimlys;
- the calls you changed;
- the tests that hold the behaviour, by name;
- for items 6 and 9, the stops and measurements, if any.

End with the "still open" list: anything not done, and why.
