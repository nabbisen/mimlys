# Repository guards

**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG. First baseline 2026-10-02.
**Informative**, except where it cites a requirement.
The checks that keep the repository honest: what each one checks, what it must not do, and the requirement it holds.
A guard that is not listed here is not part of the gate.
The jobs of the release, the book, the tested blocks, the sign-off and the model jobs, and the rules for landing a change, are in [Landing and releasing](./releasing.md).

Every guard has the same fields, in the same order:

- **Runs:** when it runs.
  "Every change" is every push to `main` and every pull request.
- **Where:** the workflow and job, the script, the files it reads.
- **Checks:** what it fails on.
- **Must not:** what it may not do, or what it cannot see.
- **Holds:** the requirement or rule it keeps.

## The guards at a glance

| Guard | Runs | Checks | Section |
|---|---|---|---|
| `check` job | every change; four platforms | formatting, lints, build, tests, the tests served by a daemon | [The check job](#the-check-job) |
| Linux full tier | `check`, Linux | no skip whose reason is the tier | [The Linux full tier](#the-linux-full-tier) |
| Real rypsok | `check`, `ubuntu-latest` | the pinned rypsok starts, is pinned and is called | [The real rypsok](#the-real-rypsok) |
| Delegated cgroup | `check`, `ubuntu-latest` | the CPU, memory and tree-kill clauses on a real cgroup | [The delegated cgroup](#the-delegated-cgroup) |
| `rosetta` job | every change | the Intel macOS build and tests under translation | [The rosetta job](#the-rosetta-job) |
| `msrv` job | every change | build and tests on the stated minimum Rust version | [The msrv job](#the-msrv-job) |
| `package` job | every change | the six crates package and verify | [The package job](#the-package-job) |
| `deny` job | every change | advisories, licenses, bans and sources of the dependencies | [The deny job](#the-deny-job) |
| `rules` job | every change | the scripts and the book's build listed in the next rows | [The rules job](#the-rules-job) |
| `check-core-deps.sh` | `rules` | the core depends on no I/O or protocol crate | [check-core-deps.sh](#check-core-depssh) |
| `check-unsafe.sh` | `rules` | `unsafe` only where allowed, each block justified | [check-unsafe.sh](#check-unsafesh) |
| `check-rfcs.sh` | `rules` | the RFCs' status, numbers, index and links | [check-rfcs.sh](#check-rfcssh) |
| `check-doc-refs.sh` | `rules` | every id cited is defined | [check-doc-refs.sh](#check-doc-refssh) |
| `check-req-tests.sh` | `rules` | every requirement marked `T` and every invariant is named by a test | [check-req-tests.sh](#check-req-testssh) |
| `check-hidden.sh` | `rules` | every public item at a crate's root is hidden | [check-hidden.sh](#check-hiddensh) |
| `check-panic-rule.sh` | `rules` | every lock and every caught panic goes through the helper | [check-panic-rule.sh](#check-panic-rulesh) |
| `check-license-files.sh` | `rules` | each crate carries the root's LICENSE and NOTICE | [check-license-files.sh](#check-license-filessh) |
| `check-doc-rules.sh` | `rules` | the pages keep no history and no words of the work | [check-doc-rules.sh](#check-doc-rulessh) |
| `verus` job | every change | the Verus proof of the permission-lock decision, and its vacuity guard | [The Verus proof](#the-verus-proof) |
| The hostile corpus | `check`, every change | hostile inputs are refused as written | [The hostile corpus](#the-hostile-corpus) |
| The timing rule | every test | a test decides by state, never by a short elapsed time | [Tests decide by state](#tests-decide-by-state) |
| `interpreters` workflow | monthly and on demand | the pinned interpreter rebuilds to its hash | [The pinned interpreter](#the-pinned-interpreter) |
| Downloads | every job that downloads | what is downloaded, and how it fails | [Downloads in the workflows](#downloads-in-the-workflows) |
| `release` workflow | tag; pull request that changes it | the tag, the build, the smoke test, the draft release | [The release](./releasing.md#the-release) |
| `book` workflow | `main`, release, demand, dry run | the book builds, links resolve, every page names its version | [The book](./releasing.md#the-book) |
| `book-blocks`, `book-blocks-run` jobs | every change | every command block is marked, twinned, and run | [The tested blocks](./releasing.md#the-tested-blocks) |
| `dco` job | pull request | every commit is signed off by its author | [The sign-off](./releasing.md#the-sign-off) |
| `model-pins`, `model-job` jobs | every change | the pinned model and engines, and a real model's task | [The model jobs](./releasing.md#the-model-jobs) |

### Where each script is

| Script or folder | Where it is described |
|---|---|
| `check-book-blocks.sh`, `test-check-book-blocks.sh`, `book-blocks-fixtures/` | [The tested blocks](./releasing.md#the-tested-blocks) |
| `check-core-deps.sh` | [check-core-deps.sh](#check-core-depssh) |
| `check-dco.sh`, `test-check-dco.sh` | [The sign-off](./releasing.md#the-sign-off) |
| `check-doc-refs.sh` | [check-doc-refs.sh](#check-doc-refssh) |
| `check-doc-rules.sh` | [check-doc-rules.sh](#check-doc-rulessh) |
| `check-hidden.sh`, `test-check-hidden.sh`, `hidden-fixtures/` | [check-hidden.sh](#check-hiddensh) |
| `check-license-files.sh`, `test-check-license-files.sh`, `license-fixtures/` | [check-license-files.sh](#check-license-filessh) |
| `check-panic-rule.sh`, `test-check-panic-rule.sh`, `panic-rule-fixtures/` | [check-panic-rule.sh](#check-panic-rulesh) |
| `check-req-tests.sh`, `req-test-map.txt` | [check-req-tests.sh](#check-req-testssh) |
| `check-rfcs.sh` | [check-rfcs.sh](#check-rfcssh) |
| `check-skip-tier.sh` | [The Linux full tier](#the-linux-full-tier) |
| `check-unsafe.sh` | [check-unsafe.sh](#check-unsafesh) |
| `fetch-interpreter.sh`, `pinned-interpreter.sh` | [The pinned interpreter](#the-pinned-interpreter) |
| `fetch-verus.sh`, `verify/` | [The Verus proof](#the-verus-proof) |
| `model-engine.sh`, `model-pins.sh`, `model-job-pins.txt`, `test-model-pins.sh` | [The model jobs](./releasing.md#the-model-jobs) |
| `verify-release-tag.sh`, `test-verify-release-tag.sh` | [The release](./releasing.md#the-release) |
| `with-delegated-cgroup.sh` | [The delegated cgroup](#the-delegated-cgroup) |
| `book/` (`check-links.py`, `decorate.py`, `check-decorated.py`, `test-links.sh`, `test-decorate.sh`) | [The book](./releasing.md#the-book) |

## The check job

- **Runs:** every change, on four platforms: Linux x86_64 (`ubuntu-latest`), Linux aarch64 (`ubuntu-24.04-arm`), Windows (`windows-latest`) and macOS (`macos-latest`).
  A platform's failure does not cancel the others.
- **Where:** `.github/workflows/ci.yml`, job `check`, with a Rust cache that this job writes and the other jobs read.
  A plain `cargo test --workspace` (default features) does not build the test binaries (`required-features = ["test-bins"]`), so it skips the suites that need them; the gate is `--all-features`, and the CI jobs run that.
- **Checks,** in order:
  - `cargo fmt --all --check`;
  - `cargo clippy --workspace --all-targets --all-features -- -D warnings`;
  - `cargo build --workspace --all-targets`;
  - the pinned interpreter is fetched once with retries and verified, cached by its SHA-256, and the tests use it through `MIMLYS_QJS_WASM` (see [The pinned interpreter](#the-pinned-interpreter));
  - `cargo test --workspace --all-features --no-fail-fast -- --skip req_eng_009_the_tested_blocks_of_every_page_run --skip model_job_`: the pages' test and the model tests have jobs of their own;
  - **the suite served:** `MIMLYS_TEST_SERVED=1 cargo test -p mimlys --all-features --tests --no-fail-fast`, with the same skips: every integration test of `mimlys` again, its commands going through a daemon that the harness starts (`crates/mimlys/tests/common/served.rs`), on every platform of the matrix (a socket on Linux and macOS, a pipe on Windows).
    A test that cannot be served says why, by name, in its skip;
  - the steps of the next three sections, on Linux;
  - **the first hour, as the runner shows it:** `MIMLYS_TEST_TRANSCRIPT=1 cargo test -p mimlys --all-features --test first_hour a_transcript_of_the_first_hour -- --nocapture`, which prints what `mimlys demo` and `mimlys init` print on the platform.
    It judges nothing (each verdict is a test of `first_hour.rs`) and records no skip; the log is the record.
- **The skips are counted for each platform** in the job's summary:
  - `skipped tests on <os>: N` counts the embedded run alone;
  - `not served on <os>: N` counts the tests that the served run cannot serve, by name;
  - `other skips of the served run on <os>: N` is expected to be 0, except on Windows, where the two tests the embedded run skips run again and skip again.

  The served run keeps its skips in a file of its own (`skips-served.log`), so that the first count is the embedded run's.
- **Must not:** let a test download the interpreter itself, or run the model tests or the pages' test here (their jobs run them).
- **Holds:** REQ-TEST-014 (the gate itself); REQ-PLAT-002 for Linux, Windows and macOS on their own processors (`scripts/req-test-map.txt`).

## The Linux full tier

- **Runs:** in the `check` job, on the two Linux platforms, after the count of skipped tests, whatever happened before.
- **Where:** `sh scripts/check-skip-tier.sh target/tmp/skips.log`, then the same over `target/tmp/skips-served.log`.
  Tested by `crates/mimlys/tests/skip_tier_rule.rs`, which runs the script over crafted logs (Unix).
- **Checks:** that no skip's *reason* is the tier.
  A Linux runner is at the `full` tier, so a skip whose reason names a tier below it (`this machine is tier core …`) fails the job: a runner below `full` does not pass by skipping the tests that need it.
  - Only the reason is read: a test with `tier` in its name may skip for another cause.
  - Allowed by name: `m6a_demonstration_cargo_test_offline` when its reason begins `no rustup toolchain` (its skip on the tier is not allowed), and the opt-in tests `m5_real_rypsok` (`MIMLYS_RYPSOK_BIN`) and `m4_real_engine_repairs_the_defect` (`MIMLYS_M4_BACKEND_URL`, `MIMLYS_M4_MODEL`), which skip on every CI machine on purpose and print their skip without writing the file.
  - A line that is not `SKIPPED <test>: <reason>` fails too; a missing or empty file is 0 skips.
  - The Landlock unit test (`req_conf_012_landlock_tcp_layer_…`, in `mimlys-exec`) writes to the same file through the crate's test-only `test_skip` helper, so the count covers it; its reason is the kernel's (`no Landlock`, `ABI below 4`), not the tier, so it is counted and not a failure.
- **Must not:** assert Windows or macOS: their skips are expected and counted.
  A test of the full tier that cannot run returns through `common::skip`, never through an `eprintln!`, so that the count includes it.
- **Holds:** REQ-PLAT-003.

## The real rypsok

- **Runs:** in the `check` job, on `ubuntu-latest` only, after the served run.
- **Where:** steps of the job, not a job of their own.
- **Checks:**
  - `cargo install rypsok --locked --version =0.10.0 --root "$RUNNER_TEMP/rypsok"`, cached by `actions/cache` and keyed on the version, the OS and the compiler's version;
  - the version is the one [External tools: rypsok](../reference/external-tools.md) names, and the step fails when the book names another;
  - the installed version is printed and compared;
  - `cargo test -p mimlys --all-features --test m5_mcp -- --exact m5_real_rypsok --nocapture --skip …`, with `MIMLYS_RYPSOK_BIN` set, fails when the line `skipped: set MIMLYS_RYPSOK_BIN` appears or the test did not pass.
- **Must not:** reach anything outside the runner (rypsok's Wikipedia is a server on loopback), or record a skip: the test is an opt-in test, which `scripts/check-skip-tier.sh` names.
  Its `cargo test` line carries the two skips that `req_eng_009_the_page_runner_runs_in_its_own_job_only` holds every such line to.
- **Holds:** the real rypsok starts, is imported and pinned, and is called (REQ-MCP-002, REQ-TEST-012).

## The delegated cgroup

- **Runs:** in the `check` job, on `ubuntu-latest` only, after the tests and before the count of skipped tests.
- **Where:** `sudo systemd-run --wait --pipe --collect -p Delegate=yes -p User="$USER" … sh scripts/with-delegated-cgroup.sh sh -ec '…'`, a step of the job and not a job of its own.
  The job's own cgroup is not writable, so without this step the suites never reach the cgroup rung.
- **Checks:** the step runs `cargo test --workspace --all-features --test m7b_cpu_part --test m6a_host_tools`, then `m6a_clauses_hold_inside_a_host_tool` again with `--nocapture`, in a unit with delegation owned by the runner user.
  - `scripts/with-delegated-cgroup.sh` moves itself into a sibling cgroup `runner` (a cgroup that holds a process cannot pass a controller on), enables `cpu`, `pids` and `memory`, makes an empty `base`, sets `memory.swap.max` to 0 on it (the limit is hierarchical), and names it (`MIMLYS_TEST_CGROUP_BASE`, and `MIMLYS_PROBE_CGROUP_BASE` for the workers of a test build).
  - The worker stands in its leaf `worker` beside `tool`, `cpu.max` is set on `tool` as the kernel holds it, the controller is enabled for the leaves, and the whole of `m6a_host_tools` (tree kill by `cgroup.kill`, the process limit) runs through that layout.
  - Clause M takes its cgroup rung (`memory.max`): `m6a_clauses_hold_inside_a_host_tool` touches 3000 MiB with the probe's `alloc-touch` (`memory.max` counts resident pages, not the address space, and ends the tool only where swap cannot absorb the excess), and on this job it fails unless the rung is `cgroup_memory_max` and swap is off.
    The second run's output carries the clause table with that rung.
- **Must not:** record a skip where `MIMLYS_TEST_CGROUP_BASE` is not set: the test that asks the kernel (`req_conf_013_in_a_delegated_cgroup_…`) prints that it did not run, like the opt-in engine tests.
- **Holds:** REQ-CONF-013 on a real cgroup.

## The rosetta job

- **Runs:** every change, on `macos-latest` (an arm runner), 90 minutes at most.
- **Where:** `.github/workflows/ci.yml`, job `rosetta`, a job of its own so that a Rosetta problem never hides the native macOS result.
- **Checks:** it installs Rosetta (`softwareupdate --install-rosetta --agree-to-license`), adds the `x86_64-apple-darwin` target, and runs `cargo test --workspace --all-features --target x86_64-apple-darwin --no-fail-fast` with the same two skips as the `check` job.
  The skips are counted as `skipped tests on macOS x86_64 under Rosetta: N`.
- **Must not:** claim more than it shows.
  Rosetta runs Intel user code on Apple's kernel; it does not show an Intel Mac's kernel, so the Intel kernel's confinement is untested.
- **Holds:** REQ-PLAT-002 (macOS x86_64).

## The msrv job

- **Runs:** every change, on `ubuntu-latest`, 60 minutes at most.
- **Where:** `.github/workflows/ci.yml`, job `msrv`.
- **Checks:** it reads `rust-version` from the workspace manifest, so that the version is written once, installs that toolchain, and runs `cargo build --workspace --all-targets` and `cargo test --workspace --all-features --no-fail-fast` with the same two skips as the `check` job.
  The skips are counted as `skipped tests on the minimum Rust version: N`.
- **Must not:** use a newer toolchain than the one `rust-version` names.
- **Holds:** REQ-PLAT-001 and REQ-TEST-014: the stated minimum is real.

## The package job

- **Runs:** every change, on `ubuntu-latest`, 60 minutes at most.
- **Where:** `.github/workflows/ci.yml`, job `package`.
- **Checks:** `cargo publish --workspace --dry-run`: the six crates package and verify in dependency order.
- **Must not:** upload anything, or write a cache.
  The job reads the Rust cache of the `check` job of Linux (`shared-key: check`, `save-if: false`), because the repository's one cache of 10 GB is shared by every job.
- **Holds:** REQ-TEST-014.

## The deny job

- **Runs:** every change, on `ubuntu-latest`.
- **Where:** `.github/workflows/ci.yml`, job `deny`.
- **Checks:** `cargo deny --all-features --log-level warn check advisories licenses bans sources`.
  cargo-deny 0.20.2 is installed from crates.io (`cargo install cargo-deny --locked --version 0.20.2`) and cached (key `cargo-deny-0.20.2-<OS>`); it is not a Docker action.
- **Must not:** fall back to a stale advisory database.
  cargo-deny fetches the database itself, from github.com/RustSec/advisory-db, on every run; with the network down it logs `failed to fetch advisory database … Could not connect` and exits 1, so a failed fetch fails the job, closed.
  `--disable-fetch` would fall back, and is not used.
  A GitHub outage can still fail this one job.
- **Holds:** REQ-SEC-012.

## The rules job

- **Runs:** every change, on `ubuntu-latest`.
- **Where:** `.github/workflows/ci.yml`, job `rules`, with the Rust toolchain and cache.
- **Checks,** in order, each in its own section:
  1. `scripts/check-core-deps.sh`;
  2. `scripts/check-unsafe.sh`;
  3. `scripts/check-rfcs.sh`;
  4. `scripts/check-doc-refs.sh`;
  5. `scripts/check-req-tests.sh`;
  6. `scripts/check-hidden.sh`, `scripts/test-check-hidden.sh` and `scripts/test-check-hidden.sh --mutants`;
  7. `scripts/check-panic-rule.sh`, `scripts/test-check-panic-rule.sh` and `scripts/test-check-panic-rule.sh --mutants`;
  8. `scripts/check-license-files.sh`, `scripts/test-check-license-files.sh` and `scripts/test-check-license-files.sh --mutants`;
  9. `scripts/check-doc-rules.sh`, `scripts/test-check-doc-rules.sh` and `scripts/test-check-doc-rules.sh --mutants`;
  10. `mdbook build docs`: mdbook 0.5.4, installed from crates.io (`cargo install mdbook --version 0.5.4 --locked`) and cached (key `mdbook-0.5.4-<OS>`), never a GitHub release download.
- **Must not:** build the product: the scripts need no build, and none changes the repository.
- **Holds:** REQ-ARCH-002, REQ-ENG-001, REQ-SEC-004, REQ-TEST-001, RFC 000, the registers and the book.

## check-core-deps.sh

- **Runs:** in the `rules` job, first.
- **Where:** `scripts/check-core-deps.sh`, from the repository root.
- **Checks:** `cargo tree -p mimlys-core -e normal` lists none of `wasmtime`, `wasmtime-wasi`, `wasmtime-wasi-http`, `rusqlite`, `sqlx`, `libsqlite3-sys`, `reqwest`, `hyper`, `hyper-util`, `rmcp`, `mcp` and `clap`: the core depends on no engine, store, transport, protocol SDK or CLI framework.
- **Must not:** change anything; it reads the dependency tree.
- **Holds:** REQ-ARCH-002.

## check-unsafe.sh

- **Runs:** in the `rules` job.
- **Where:** `scripts/check-unsafe.sh`.
- **Checks:** `unsafe` appears only under `crates/mimlys-exec/src/confine/` and in the daemon's pipe module, `crates/mimlys-exec/src/daemon_pipe.rs`; every `unsafe` block or impl there has a `SAFETY:` comment on one of the two lines before it.
  Every other crate forbids `unsafe` through the workspace lints; the script keeps the exception honest.
- **Must not:** count the word in a comment or a lint attribute as a use.
- **Holds:** REQ-ENG-001, REQ-CONF-010.

## check-rfcs.sh

- **Runs:** in the `rules` job.
- **Where:** `scripts/check-rfcs.sh`, over `rfcs/`.
- **Checks:**
  - an RFC's status line matches its folder (`proposed`: Proposed; `accepted`: Accepted; `done`: Implemented; `archive`: Withdrawn or Superseded);
  - RFC numbers are unique, and every RFC is listed in `rfcs/README.md`;
  - every relative link in `rfcs/**/*.md` resolves (fenced and inline code are skipped: RFC 000 shows example links);
  - every directory of an RFC's work orders under `rfcs/` belongs to an RFC with the same number in some state folder, and holds no state subfolder.
    Work without an RFC has no such directory.
- **Must not:** change anything.
- **Holds:** RFC 000, the optional invariants.

## check-doc-refs.sh

- **Runs:** in the `rules` job.
- **Where:** `scripts/check-doc-refs.sh`, over `docs/src/maintainers/*.md` and `rfcs/`.
- **Checks:**
  - every `REQ-`, `LIM-` and `THR-` id cited is defined: a `### REQ-` heading of the requirements, a `| LIM-` row of the limits register, a `| THR-` row of the threat register;
    the citations checked are those of the maintainers' pages and of the records under `rfcs/` (the RFCs and their work orders); no page for users is read;
  - an id that nothing defines is therefore never written in full, an unused one included;
  - every requirement is named somewhere in the external design (the check reads the whole page, not §24 alone).
- **Must not:** judge `rfcs/proposed/`, where an RFC may cite the ids it proposes; they must resolve from its acceptance on.
- **Holds:** REQ-TEST-014.

## check-req-tests.sh

- **Runs:** in the `rules` job.
- **Where:** `scripts/check-req-tests.sh` and the mapping file `scripts/req-test-map.txt`.
- **Checks:** it lists every requirement marked `T` (the code after `·` in a requirement's heading) that no test names, and every invariant `INV-01` … `INV-14` that no test names.
  A test names a requirement by its identifier in its function name (`req_task_002_…`) or its doc comment.
  - **What is searched:** the tests only: a `tests.rs` beside a module, everything under a crate's `tests/`, and a test module written inline at the end of a source file (`#[cfg(test)]`, then `mod tests {` at the start of a line, to the end of the file).
    A mention in ordinary source (a doc comment on an implementation) is documentation, not a test, and does not count.
    `scripts/test-check-req-tests.sh` makes a root of its own and judges the script on it, inline modules included.
  - **The invariants line fails the job:** an invariant that no test names makes the script exit 1, with `FAIL: … invariant(s) named by no test` on standard error.
  - **The requirements list fails the job in CI:** the `rules` job runs `scripts/check-req-tests.sh --strict`, which exits 1 when a requirement marked `T` is named by no test.
    Without the flag the script prints the list and exits 0, for a reader who wants to see it.
  - **The mapping file** holds the requirements met structurally, one line each with the reason (REQ-TEST-014 is the CI gate itself; REQ-ENG-001 is `check-unsafe.sh`; REQ-ENG-008 is the book's workflow).
    A mapped requirement is not listed.
    The file is reviewed like code: a line without a reason, or one that names an id that is neither a `T` requirement nor an invariant, is an error.
  - The script prints the current counts; no page repeats them.
- **Must not:** be emptied by writing tests that name a requirement they do not verify: such a test is worse than a listed gap.
  It writes nothing but a temporary directory it removes.
- **Holds:** REQ-TEST-001, REQ-SEC-004.

## Tests that hold a page to the code

Each of these is a test in `crates/mimlys/tests/` that reads a page and the code and fails when they differ.
The first group is the test job's, on every platform; each names the class of point it holds.

| Test | Holds |
|---|---|
| `code_citations.rs` | every `REQ-`, `LIM-`, `THR-`, `INV-` and `§` cited in the code of the six crates exists; a `§` names the external design unless the words before it name the requirements, an RFC or a report; a citation of a requirements section that names a group (`requirements.md §20 (REQ-MCP)`) names the section where the group is |
| `limits_register.rs` | each constant named for a limit (`LIM_T1_STEPS`) equals its row's default, and each `_RANGE` constant its row's range; units are read from the text (`ms`, `KiB`, `MiB`, …) |
| `contract_page.rs` | the JSON table has a row for each command of the grammar; each variable the contract page lists is in the sources, and each variable the sources read (test seams and debug-only reads apart) is on the page |
| `error_detail_page.rs` | the keys of an error's `detail` in external design §18 are the keys the code puts there; the reasons of `denied` on §18 and on the command reference are the code's |
| `confine_lists_page.rs` | the read sets and the self-check reasons external design §13.3 states are the confinement's, for Linux and macOS |
| `book_toml.rs` | each `toml` block of the book is a whole file that the loader reads (an unmarked block), or is marked `toml,fragment` and holds no `config_version` |
| `check_req_tests_rule.rs` | `scripts/check-req-tests.sh` reads the inline test modules, and only them |

A dependency's reads (the environment variables a library reads for us) cannot be found in our sources.
The contract page names them by their crate, and a dependency update re-reads them: the test lists the ones the page names as read by a library.

## check-hidden.sh

- **Runs:** in the `rules` job, after `check-req-tests.sh`.
- **Where:** `scripts/check-hidden.sh [<root>]`, which needs no build: it reads each `crates/*/src/lib.rs`.
  Its test is `scripts/test-check-hidden.sh`, over the fixtures of `scripts/hidden-fixtures/`.
- **Checks,** failing with the file and the line:
  - an item at the root of a crate is `pub` (not `pub(crate)`, `pub(super)` or `pub(in …)`) and no `#[doc(hidden)]` precedes it.
    Other attributes, comments and blank lines may stand between them, but no other item: the attribute hides the next item only, and a multi-line `pub use` is one item;
  - the crate's top-level documentation (`//!`) lacks "Part of the mimlys program, not a library.";
  - the word `macro_export` appears anywhere in `crates/*/src`, as `#[macro_export]`, inside another attribute such as `cfg_attr`, or in a comment.
- **Its test** runs the check on each directory of `scripts/hidden-fixtures/` (a root of its own, with its verdict in `expect`) and shows each refusal with its fixture, and that a correct root passes: an attribute with `#[cfg]`, other attributes, comments and a documentation comment between it and its item; a multi-line `pub use`; an inner attribute over several lines; the restricted forms of `pub`.
  `--mutants` removes each of the three checks in turn (the items, the statement, the exported macro), reads only `pub mod` as an item, and lets the attribute hide every item after it; the verdicts must fail each time.
- **Must not:** reach an item through anything but the root: an item can be reached from outside only through the root, and a `#[macro_export]` macro whatever the root says.
- **Holds:** REQ-MAIN-001: no Rust item of the six crates is covered by semantic versioning (external design §22.6 and [The contract](./contract.md)): every item at a crate's root is hidden from its documentation, each crate says it is part of the program, and no macro is exported.

## check-panic-rule.sh

- **Runs:** in the `rules` job, after `check-hidden.sh`'s steps.
- **Where:** `scripts/check-panic-rule.sh [<root>]`, which needs no build.
  Its test is `scripts/test-check-panic-rule.sh`, over the fixtures of `scripts/panic-rule-fixtures/`.
  It reads the production code of each `crates/*/src`: not a `tests` directory, a `tests.rs` or `*_tests.rs` file, an item under `#[cfg(test)]` or `#[cfg(any(test, …))]`, the test doubles that no release ships, nor the helper's own file `crates/mimlys-core/src/guard.rs`; comments and strings are not code.
- **Checks,** failing with the file and the line:
  - a `.lock()` of a `std::sync` mutex, a `.read()` or `.write()` with no argument, a `Condvar` wait that is not the helper's;
  - the poison handled by hand (`PoisonError`, `is_poisoned`, `clear_poison`);
  - `catch_unwind` or `resume_unwind`;
  - the other ways a `std` lock's poison is met: `sync::TryLockError`, `TryLockError::Poisoned`, `Mutex::get_mut` and `Mutex::into_inner` in a path, and `.get_mut()` or `.into_inner()` whose `Result` is handled on the spot (the file lock's `std::fs::TryLockError` is not one of them);
  - **a field (or a type alias) whose type is a `std` `Mutex<..>` or `RwLock<..>` and whose own doc comment has no `Lock: recovered.` or `Lock: ending.` line with a reason after it.**

  A lock is taken through `.recovered()`, `.recovered_if(..)` or `.ending()` of `mimlys_core::guard`, and the one containment is `guard::contain`.
- **Its test** runs the check on each directory of `scripts/panic-rule-fixtures/` (a root of its own and the verdict in `expect`: `pass`, or `refuse: <file:line and what>`) and prints one verdict for each.
  `--mutants` removes each of the ten checks and weakens the readers of tests (and of a test-only field), of `cfg(not(test))`, of text, of the class line (its reason, its doc comment, a tuple struct's doc, `tokio`'s locks) and of the helper's path, and requires every verdict set to fail.
- **Must not:** be trusted past what it can see, having no type checker: a `.try_lock()` or a `.get_mut()` whose result is bound and read later, a lock that is a `static`, a local or a parameter, a lock named by another name than `Mutex`/`RwLock`, and a bare `Mutex<` that is `tokio`'s because of a `use` (the program writes `tokio::sync::Mutex`).
- **Holds:** REQ-ENG-004 and external design §20.1.
  A lock taken some other way, or a panic caught some other way, is how a poisoned lock became an error that every later write met ([RFC 020](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/020-current-dependencies-and-the-panic-rule.md), decision 2).

## check-license-files.sh

- **Runs:** in the `rules` job, after `check-panic-rule.sh`'s steps.
- **Where:** `scripts/check-license-files.sh [<root>]`, which needs no build.
  Its test is `scripts/test-check-license-files.sh`, over the fixtures of `scripts/license-fixtures/`.
- **Checks,** failing with the crate and the file:
  - the root has no `LICENSE` or no `NOTICE`, or there is no crate under `crates/`;
  - a crate's directory has no `LICENSE` or no `NOTICE`;
  - a crate's `LICENSE` or `NOTICE` is not the root's, byte for byte.
- **Its test** runs the check on each directory of `scripts/license-fixtures/` (a root of its own, with its verdict in `expect`: `pass`, or `refuse: <text>` that the refusal must contain) and prints one verdict for each: the identical control (`pass-identical`); a crate with no `LICENSE`; a crate with no `NOTICE`; a `LICENSE` that differs by a character; a `NOTICE` that differs by a final newline; a root with no `NOTICE`; no crate at all.
  `--mutants` removes each of four checks in turn (the root's files, the crates, a file's presence, byte equality), and the verdicts must fail each time, with the control still accepted.
- **Must not:** change a file; it only compares.
- **Holds:** what `cargo publish` uploads is a redistribution: a person who gets a crate from crates.io gets `LICENSE` and `NOTICE` with it, the root's, byte for byte (RFC 021, decision 13).

## check-doc-rules.sh

- **Runs:** in the `rules` job, after `check-license-files.sh`'s steps.
- **Where:** `scripts/check-doc-rules.sh [<root>]`, which needs no build.
  Its allow-list is `scripts/doc-rules-allow.txt`, and its test is `scripts/test-check-doc-rules.sh`, with fixtures.
- **Checks,** failing with the file and the line, over `README.md`, `CONTRIBUTING.md`, `SECURITY.md` and every page under `docs/src/` except the records (the six reports, [Baseline and milestones](./milestones.md) and [Threat reviews](./threat-reviews.md)): the words that rules 1, 5, 6 and 9 of "Writing the documentation" in `CONTRIBUTING.md` forbid (a release aside, the words of the work, a path a clone does not have, a promise of 1.0).
  `upgrading.md` is the one page that may name a release; the other rules hold there too.
- **The allow-list** names each line the check must accept, as `<path>|<text the line contains>|<the reason>`: a command that prints such words, quoted as printed, and the rules' own text.
  An entry that accepts no line is stale, and fails too.
- **Its test** shows each refusal on fixtures, and `--mutants` removes each check in turn; the verdicts must fail each time.
- **Must not:** accept a line without an entry that names it and its reason.
- **Holds:** rules 1, 5, 6 and 9 of "Writing the documentation" (RFC 021, decision 2).

## The Verus proof

- **Runs:** every change, job `verus`, on `ubuntu-latest`, 20 minutes at most.
- **Where:** `.github/workflows/ci.yml`, job `verus`; `verify/` (`run.sh`, `guard.sh`, `dacl_wait.rs` and its `README.md`), which is outside the workspace's members and is not packaged; `scripts/fetch-verus.sh`.
  The proof is of `decide` and its pure core in `crates/mimlys-exec/src/confine/dacl_wait.rs`.
  Its specifications are in that file under `cfg_attr(verus_keep_ghost, …)` and `#[cfg(verus_keep_ghost)]`, which only Verus sets, so the product's compiler does not see them and no crate depends on Verus.
  `verify/dacl_wait.rs` includes the production module with `#[path]`: the checker reads the text that ships, never a copy.
- **Checks,** in order:
  - the Rust toolchain `1.99.1`, the one Verus names, is installed; the Verus release is fetched by `scripts/fetch-verus.sh` and cached by that script's hash;
  - `sh verify/run.sh --time` must end with `verification results:: N verified, 0 errors`;
  - **the vacuity guard,** `sh verify/guard.sh`: it applies mutation m1 to the production file, runs the proof, requires it to fail with an unmet postcondition, restores the file and compares it.
    A Verus that proved everything, or a mutation whose target text has changed, turns the job red;
  - `git diff --exit-code`: the production file is untouched.
- **The property:**
  - **P1.** `decide_from` returns `Write` only if the first attempt returned `Acquired`, or the first was `Held` and the second `Acquired`; the same for `WriteAfterAbandoned` and `Abandoned`.
    No write without a lock that was given.
  - **P2.** A lock `Held` on both attempts is `Refuse(Held)`.
  - **P3.** A `Failed` attempt that decides (the first, or the second after a `Held`) is `Refuse(LockUnavailable)`.
  - **P4, in part, and under a hypothesis.**
    Every call of the attempt inside `decide` passes `0` or the limit saturated at `u32::MAX` (`wait_ms` is proved to saturate), and the one second call in the code sits in the `Held` branch (an assertion).
    The hypothesis is `decide`'s `requires` on the closure (its precondition admits exactly those two values).
    No caller of `decide` is verified, so the contract is not checked against the real closure.
- **Must not:** be read as more than it proves.
  - `decide` has no postcondition: its call of `decide_from` is inspected, not proved.
  - Not proved, and held by the tests of the module: an attempt added outside the `Held` branch, the order of the calls, and their number.
  - The caller in `windows::acl`, which acts on the decision, is outside the proof, and what Windows does with the mutex is the system's.
  - The book and the threat register say "proved" only of P1 to P3 and of the part of P4 above.
  - The proof guards the decision that the permission-lock remedy rests on; it would not have caught the lost update in a write that had no lock.
- **Holds:** REQ-TEST-018 ([RFC 016](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/016-formal-proofs-with-verus.md)); REQ-CONF-008, external design §13.5 and THR-36 for the decision itself.

### What the mutations show

Each mutation is applied alone to the production file, the proof run, the file restored and compared byte for byte (Verus 0.2026.11.02.8bf68ee).

| Mutation | Result |
|---|---|
| m1 a second `Held` mapped to `Write` | fails: P1 and P2 unmet |
| m2 `Failed` mapped to `Write` | fails: P1 and P3 unmet |
| m3 the second attempt's wait `limit_ms / 2` | fails: the call does not meet the closure's precondition |
| x1 the wait wraps instead of saturating | fails: `wait_ms`'s postcondition |
| x2 `Abandoned` mapped to `Write` | fails: P1 |
| x3 a `Held` first with no second one written as `Acquired` | fails: P1 |
| x4 the second attempt made whatever the first gave | fails: the assertion that it follows a `Held` |
| x6 the second attempt's result ignored | fails: P3 |
| **x5** the first attempt called with the wait instead of `0` | **survives**; held by `req_conf_008_held_then_released_writes_after_the_wait` (it asserts the timeouts `[0, 60000]`; the mutation fails it, and three more) |
| **y1** an extra attempt in the branch where the first was not `Held` | **survives** (`3 verified, 0 errors`); held by `req_conf_008_free_lock_writes_without_waiting` (it asserts exactly one attempt; the mutation fails it, and two more) |

### The proof's pin and run time

- **The pin** (`scripts/fetch-verus.sh` is the only place that names them): Verus release `0.2026.11.02.8bf68ee`, `verus-0.2026.11.02.8bf68ee-x86-linux.zip`, SHA-256 `f3a0119292df8855e4435da8130bee1873b0e6a60c306accf81a08ea687bba3c`, **compared** before unpacking (a mismatch fails; the download is retried as in [Downloads in the workflows](#downloads-in-the-workflows)); the unpacked directory is cached by the hash of that script.
- **The toolchain** is `1.99.1`, pinned in the job; it moves only with a Verus upgrade, which is its own change and re-runs the proof and the mutations above.
  A change to `decide` or `decide_from` re-runs both in the same job; a change of meaning is a change to the `ensures` lines beside the code.
- **Run time:** about 0.4 s for the proof when warm (Verus total 334 ms; the SMT part 2 ms).
  On CI the job takes about 40 s, almost all of it building `mimlys-core` with the pinned toolchain; the Verus download is cached.

How a maintainer watches this job is in [Landing a change](./releasing.md#landing-a-change).

## The hostile corpus

- **Runs:** every change, as tests of the `mimlys` crate in the `check` job (`cargo test --all-features`); there is no `build.rs`.
- **Where:** the corpus is **data**: one directory of case files, `crates/mimlys/tests/corpus/hostile/<kind>/*.json`, read by one harness, `crates/mimlys/tests/hostile_corpus.rs`.
  The harness lives in the `mimlys` crate because it is the one crate that depends on core, exec and mcp, whose public interfaces the cases attack; the cases need no private item and no copy of a fixture.
  The format and the fields of each check are in the corpus's `README.md`.
- **The kinds** are the families of REQ-SEC-013:
  - `decisions/`: the strict parser, the loop's rejections of model output, the approval display; model text changes no authority;
  - `paths/`: traversal, absolute and Windows forms, case and normalization, the existence leak, symbolic links;
  - `tool-results/`: the sanitizer, the context markers, a five-megabyte hostile result through the loop;
  - `mcp-descriptions/`: THR-25;
  - `modules/`: the sandbox's malformed modules.
- **A case** is a small JSON file: a `check` naming the production function it runs against, a `note`, the hostile input and the expected outcome (the rejection code, the denial reason, the cleaned text, the refusal).
  The harness runs every file, compares, and fails naming the file (`paths/canonicalize-dotdot-escapes.json: path error: expected "escapes", got ...`).
  **To add a case, add a file:** copy one of the same `check`, write the expectation from what the product must do, and run `cargo test -p mimlys --test hostile_corpus`.
- **Checks:**
  - every field of the expected outcome is required and an unknown field is an error, so a case that lost its expectation fails instead of passing weaker; this holds for the symbolic-link scenario's steps too (`failed` and the seven lists and maps, empty when a step expects nothing of them);
  - the harness fails when a kind directory has no case, when a check has no case, and when a file is not a well-formed case;
  - `scripts/check-req-tests.sh` reports a requirement that no test names and does not fail on it, so the harness's doc comment naming REQ-SEC-013 and REQ-TEST-017 is kept by review.
- **What is not data:** two hostile tests stay tests, the Seatbelt generator's escaping of a hostile path (macOS only, and the functions are private to the generator) and the test of a hostile description and bad output from a real external server process (it drives the `mimlys` binary and a server).
  Both name REQ-SEC-013.
  A new hostile test of that kind names REQ-SEC-013 in its doc comment; a new hostile *input* for a function the harness already attacks is a case file.
- **Must not:** pass a weaker case.
  Each of these makes the corpus fail, naming the case files, when applied alone to the production file (the harness run, the file restored and compared byte for byte):
  - the strict parser's size bound removed (`decisions/parse-too-large.json`), or its duplicate-key classification (`parse-duplicate-*.json`);
  - `WorkspacePath` not refusing a `..` that leaves the root (seven cases, among them `paths/canonicalize-dotdot-escapes.json`, `decisions/loop-traversal.json` and the existence-leak case) or a control character;
  - the sanitizer not removing the right-to-left override (the sanitizer case, the approval display, the five-megabyte result and the MCP description);
  - the import not cutting a description to LIM-I2;
  - a module without `_start` reported as another fault;
  - a search not skipping and counting symbolic links.

  Deleting an expected field from a case (`removed`, `closing_line_count`, a field of a symbolic-link step: `missing field`), changing an expected value, removing a case's `check`, moving every case of a kind or of a check away, adding a field the check does not know and adding a stray file each fail too.
- **Holds:** REQ-SEC-013, REQ-TEST-017.

## Tests decide by state

- **Runs:** in every test of the workspace.
- **Where:** the tests under each crate's `tests/` and `tests.rs` files.
- **Checks:** a test decides by a process's or the store's state: a marker written, a file that stops growing, a process that is gone, the outcome that only the defect would change.
  Any duration it holds (a stand-in that hangs, a give-up) is far longer than anything it waits for, so a slow runner cannot fail a correct test and a short bound cannot hide a defect.
- **Where a limit is the contract** (LIM-O2, a cancellation seen within 2 000 ms), the test measures from the state change and asserts **five times the limit**: the tight figure is the product's, not a CI runner's.
- **Must not:** assert a wall-clock property finer than that (a poll interval) until the product has a clock to inject.
  A lower bound (a refusal after the wait, never before) stays as it is: a slow runner can only lengthen it.
- **Holds:** a rule of how tests are written, kept by review: no script checks it.

## The pinned interpreter

- **Runs:** the `interpreters` workflow monthly (`17 4 1 * *`) and on demand (`workflow_dispatch`), with `contents: read`.
  The download scripts run in every job that needs the interpreter's file: `check`, `rosetta`, `msrv`, `book-blocks-run` and `model-job`.
- **Where:** `.github/workflows/interpreters.yml`; the recipe in `tools/interpreters/quickjs` (`Dockerfile`, `expected.sha256`); `scripts/pinned-interpreter.sh`; `scripts/fetch-interpreter.sh`.
- **Checks:**
  - the workflow rebuilds the pinned interpreter from its recipe (`docker build`) and compares the SHA-256 of `/out/qjs-wasi.wasm` with `expected.sha256`; a mismatch is a review item, never silently accepted;
  - `scripts/pinned-interpreter.sh url|sha256` prints one field of the pin, read from `crates/mimlys-exec/src/interpreters.rs` alone, so that CI and the product cannot disagree about which artifact is pinned;
  - `scripts/fetch-interpreter.sh <dest>` downloads the pinned file (`curl --fail --retry 8 --retry-all-errors`, exponential backoff, about four minutes in all, each attempt bounded by 120 s) and verifies its SHA-256 before `<dest>` exists; the jobs cache the file by that hash and the tests use it through `MIMLYS_QJS_WASM`.
- **Must not:** let a test download the interpreter itself, or leave a file that failed its hash in place.
- **Holds:** REQ-ARCH-007, and REQ-SBX-001 for the interpreter the tests install.

## Downloads in the workflows

What a workflow downloads, and how a failed download ends:

- the pinned interpreter, by `scripts/fetch-interpreter.sh` (see above);
- Verus, by `scripts/fetch-verus.sh`: retried the same way, and its SHA-256 compared before anything is unpacked;
- rypsok, from crates.io by `cargo install --locked`, cached by version, OS and compiler (see [The real rypsok](#the-real-rypsok));
- Rosetta, by `softwareupdate --install-rosetta`, Apple's own (the `rosetta` job and the release workflow's Intel macOS build);
- `mdbook` and `cargo-deny`, from crates.io by `cargo install --locked` (cargo's index, not a release asset), cached by `actions/cache`; the book's workflow installs `mdbook` in every run and never restores it from a cache;
- the Rust toolchain, by `dtolnay/rust-toolchain` (its own curl retry);
- the model and the engines of the model jobs, by `scripts/model-pins.sh`, which checks size and SHA-256 before anything runs (see [The model jobs](./releasing.md#the-model-jobs));
- cargo-deny's advisory database, by cargo-deny itself, on every run (see [The deny job](#the-deny-job)).

A download that fails its hash fails the job; none falls back to an unchecked copy.
