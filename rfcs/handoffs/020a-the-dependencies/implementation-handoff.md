# Handoff 020a: the dependencies, moved unless a covered part would change

**Status (2026-12-27):** done. The eight commits landed (`1ef978f`); 020a-2 landed (`12e6520`).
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

## After review: 020a-2 (jiff with a guard, reqwest 0.13, the CHANGELOG's line)

The review of 2026-12-26 (`.git-exclude/reviewed/handoff-020a/README.md`) found the eight commits of #342 sound. They are on `main`. It decided the request's three questions:
- **D1 (b):** jiff moves with a guard that keeps today's range;
- **D2:** similar waits for 1.1, and its test stays;
- **D3 (a):** reqwest moves to 0.13, with a TLS configuration that mimlys builds and hands over whole.

It also corrected one finding: **`system-proxy` stays off.** hyper-util's `Matcher::from_system` reads the environment's variables without it, and the feature would add macOS's and Windows's system settings to a download. One branch, from `main`'s tip, one commit per step.

1. **jiff 0.2 → 1, with the range of an instant held by mimlys (D1).**
   - **First, on jiff 0.2, one commit:** `mimlys-core/src/clock.rs` gets two constants. Their doc comment says this is the range 0.16.0 accepts, held so that a library cannot move it (RFC 020, decision 1):
     - `INSTANT_MIN_MILLIS = -377_705_023_201_000`;
     - `INSTANT_MAX_MILLIS = 253_402_207_200_000`.
   - `Instant::from_unix_millis` refuses a value outside them, with `InstantError::OutOfRange`, before jiff is called. Nothing else changes.
   - **The test, in `clock/tests.rs`,** names LIM-U4. It holds that:
     - `from_unix_millis` accepts both bounds and refuses each bound ±1 beyond;
     - `to_rfc3339` of the bounds gives `-9999-01-02T01:59:59.000Z` and `9999-12-30T22:00:00.000Z`, or what jiff 0.2 prints for them today (read them, and hold what you read);
     - `Instant::parse` of both of those texts round-trips;
     - `Instant::parse("9999-12-30T22:00:00.001Z")` and `Instant::parse("9999-12-30T22:00:00.999Z")` are refused.

     It passes on jiff 0.2.
   - **Then, one commit:** the move, as held in `b1fe644` (`jiff = "1"`, `to_zoned` → `to_zoned_datetime`). The test passes unchanged.
   - **Mutation:** on jiff 1, remove the guard's check. The test fails. Give its output.
   - The held branch `dev/020a-with-jiff` and its bundle are yours to delete once this lands.
2. **reqwest 0.12 → 0.13, with mimlys's own TLS configuration (D3).**
   - **The manifests:**
     - `reqwest = { version = "0.13", default-features = false, features = ["rustls-no-provider", "json", "charset"] }`;
     - `rustls = { version = "0.23", default-features = false, features = ["ring", "std", "tls12"] }`, today's features of rustls;
     - `webpki-roots = "1"`.

     Do not name `rustls`, `system-proxy`, `http2` or `default-tls` on reqwest.
   - **One function, in `mimlys-model`, builds the `rustls::ClientConfig`** that both clients use. Name it, and read its doc comment against this list:
     - the provider is ring, given explicitly: `ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))`. A process-wide default is never read;
     - the protocol versions are rustls's safe defaults, TLS 1.2 and 1.3, as today;
     - the roots are `webpki_roots::TLS_SERVER_ROOTS`, and only those;
     - there is no client certificate;
     - `alpn_protocols` is `["http/1.1"]` (what 0.12 sets without `http2`);
     - SNI is on.
   - **Both clients take that function's configuration whole,** through `ClientBuilder::tls_backend_preconfigured`:
     - the backend's client (`mimlys-model/src/openai.rs:243-247`) keeps `no_proxy()` and `redirect(Policy::none())`;
     - the download's client (`crates/mimlys/src/download.rs:200`) keeps its timeout and user agent, and reqwest's default proxy (the environment's) and redirect behaviour, as today.

     No other `reqwest::Client` is built in the workspace. Say how you checked.
   - **Shown by `cargo tree`, with `--target all`, each output in the request:**
     - `-i aws-lc-rs` and `-i aws-lc-sys`: nothing;
     - `-i ring`: through rustls;
     - `-i webpki-roots`: `mimlys-model`;
     - `-i h2`: nothing;
     - `-e features -i hyper-util`: no `client-proxy-system`;
     - `-d`: a single `rustls`.

     List the packages that the lock gains and loses against `main`.
   - **Tests:**
     - **the configuration, by state:** the function's configuration has ring's cipher suites (equal to `ring::default_provider()`'s), as many roots as `TLS_SERVER_ROOTS`, and ALPN exactly `http/1.1`;
     - **the verifier, through the binary, on Linux.** Gate it with `cfg(all(unix, not(target_vendor = "apple")))`, and write the reason beside the `cfg`:
       - On Linux the platform verifier reads its roots through `rustls-native-certs`, which honours `SSL_CERT_FILE`, so the test can tell the two verifiers apart there.
       - Start a TLS server on loopback, with a certificate issued by a test certificate authority. Generate the pair at test time, or check in a fixed pair valid for at least 100 years; say which.
       - **Positive control, in the same test:** a rustls client that trusts that authority completes a handshake with the server.
       - Then run `mimlys` against the server, through the backend (`status`, if a backend's `url` may be `https`) or through the download. Name the path and say why.
       - Set `SSL_CERT_FILE` (and `SSL_CERT_DIR`), on the child process only, to name the authority.
       - The request must be refused, with the failure the program gives today for a certificate it does not trust. Show that failure as it is printed.
       - **Mutation:** build that client without `tls_backend_preconfigured`. reqwest's platform verifier then trusts the authority through `SSL_CERT_FILE`, and the test fails. Give its output.
     - **Unchanged and named:**
       - the redirect tests (`crates/mimlys-model/src/openai/tests/redirect.rs` and `crates/mimlys/tests/redirect.rs`);
       - `backend_no_proxy.rs`;
       - the download's tests;
       - the model jobs on CI, which carry every request to a real engine.
   - **Measured:** the time of a clean `cargo install --path crates/mimlys --locked` on Linux, before and after, on this machine under the thermal rule. If the difference is above 10 %, say so before going on.
3. **The CHANGELOG, one line under `[Unreleased]` → "Changed",** below the SQLite line. It names:
   - the dependencies moved, from and to: jiff, base64, windows-sys, cap-std, process-wrap, reqwest, and the patch moves of `cargo update`, as one phrase;
   - those that stay until 1.1: toml 0.8 (TOML 1.1) and similar 2 (the diff text).

   It also says that TLS is unchanged: ring, the built-in roots, HTTP/1.1.

**For the whole PR:**
- `cargo deny check`, with no ignore added;
- `rust-version` stays 1.97, and the "minimum Rust version" job is green;
- Clippy on Linux, `x86_64-pc-windows-gnu` and `aarch64-apple-darwin`;
- full CI with the skip lines at the baselines;
- the model jobs green.

A macOS job that got no runner is the architect's to re-run.

**Return:** `.git-exclude/review-requests/020a-2-jiff-and-reqwest/README.md`. Its table's commit column is checked against `git log`.
