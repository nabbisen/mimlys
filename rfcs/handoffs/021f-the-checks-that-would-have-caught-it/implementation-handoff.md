# Handoff 021f: the checks that would have caught it

**Status.** Open (2026-12-31). [RFC 021](../../done/021-the-documentation.md) Amendment 3, point 11.
**Base.** `main` at the commit that carries this handoff.
**Beside** 021e (the pages) and 022a to 022d (the program). A check that fails on a page 021e corrects is landed after 021e, or with the correction. Say which in the request.

## Why

The guards we have confirm that names match: an identifier cited exists, a page's tested block runs. They do not confirm that what a page says the program does, it does. An audit of the whole book against the code found about 300 points, none high. Each check below turns one class of them into a failing build, so that the next audit finds fewer.

Each check is small. Each has the shape of a guard we already have: a test in `crates/mimlys/tests/` that reads a page, or a script in `scripts/` run by the `check` job. Line numbers are those of `0.17.1`.

## Items

1. **Every command that prints JSON has a row in the JSON table.** Model it on `book_guard.rs`, which already walks `Cli::command()`.
   - Walk the grammar, and require a row in `reference/cli.md`'s "JSON output" table for each command that prints with `--json`.
   - Today four have none: `daemon start`, `toolchain list`, `toolchain grant` and `toolchain revoke`. 021e writes their rows.
   - Where the code can tell, also require the row's top-level fields to be the ones the command prints. If it cannot without running each command, say so; the row check alone is the item.
2. **Every TOML block in the book is parsed by the loader.** No test parses the book's configuration samples today. The annotated example in `reference/configuration.md` would fail:
   - it loads only when `BRAVE_API_KEY` is set;
   - its `[interpreters]` override makes `run_script` unusable.

   Parse each block marked `toml` with the configuration loader, with the environment a block declares (a fixed test value for an `env:` secret), and require it to load, or to fail with the error the page says it gives. A fragment that is not a whole file is marked as one, the way `untested=` marks a block, and the marking is checked.
3. **The citations in the code resolve.** `scripts/check-doc-refs.sh` reads the book, not `crates/`. Four citations in the code are stale today; for example, `crates/mimlys-mcp/src/lib.rs:14` cites requirements §21 for REQ-MCP, which is §20.
   - Extend the script, or add one, so that every `REQ-…`, `LIM-…`, `THR-…`, `INV-…` and `§N` cited in `crates/` exists.
   - A `§` names a section of the external design unless it says another page.
4. **The contract's environment list, both ways.** The contract page's test checks that each variable listed is read by the code. It does not check that each variable the code reads is listed. Missing today:
   - the lowercase proxy variables and `REQUEST_METHOD`, read by the HTTP client's proxy support;
   - `NO_COLOR`, `CLICOLOR` and `TERM`, read by the command line's colour support.

   Hold the other direction for mimlys's own reads (`std::env::var` and its kin in `crates/`, debug-only seams excepted, as the page excepts them). Name the dependencies' reads in the page by their crate, as 021e does. A dependency's read cannot be found by a grep of our code, so the item is to list them once, from their source at the locked versions, and to say on the page that a dependency update re-reads them.
5. **`check-req-tests.sh --strict` in CI.** Its page says CI runs it so; `ci.yml:382` passes no flag, so it reports and never fails. It reports zero today, so the flag costs nothing now and holds the line later. While you are there:
   - the script does not read the test modules inside source files;
   - about 60 tests sit inline in 14 source files, against REQ-ENG-003's layout.

   Make the script read them, or say in REQ-ENG-003 where tests live. Read first which is true of the layout the project keeps, and say which you chose.
6. **The limits register against the code.** For every LIM row with a constant, the constant's value equals the row's default, and a configuration key's range equals the row's range. The register's own test checks part of this; say what it misses, and close that.
7. **§18's `detail` keys and the `denied` reasons against the code.** The keys external design §18 lists for each error kind, and the reasons the reference lists for `denied`, are the ones the code emits. Today §18 no longer lists six keys that the audit found only in rejections sent to the model; 021e item settles which is true first.
8. **The macOS profile's lists against external design §13.3.** 021e states the macOS read set, its one mach service and its self-check in §13.3, as Linux's set is stated. A test holds `crates/mimlys-exec/src/confine/macos.rs`'s lists to that text, as the Linux lists are held (read how they are, and do the same).
9. **Two tests the design names and nothing holds:**
   - **Rollback's coverage:** what a snapshot and a restore cover today, excluded paths included. RFC 022 decision 16 measures whether that should change. Until it does, a test says what holds, so that a change is seen.
   - **The worker's containment of a panic:** a panic in the worker's handling of one request ends that execution as `host_fault` and leaves the runtime serving (RFC 020 decision 2; read how 020b's tests reach the worker).
10. **A clause-by-clause reading of three groups of requirements against their tests:** security (§17), persistence (§14) and approval (§8). For each `T` requirement, find the test that asserts each clause.
    - Report a clause no test asserts, and add the test, where the clause holds in the code.
    - Where it does not hold, stop on it and say so: that is RFC 022's, not yours.
    - The audit found, for example, that REQ-TASK-003 and REQ-APR-006 hold by construction with tests covering part of them. Seven rules in §0 to §9 have no test where they act.

## Not in this handoff

- **A page's correction.** It is 021e's. A check that cannot pass until 021e lands says so in the request.
- **A change to what the program does.** If a check finds the program short of a page, stop on it and report it.

## Checks

`scripts/check-rfcs.sh`, `check-doc-refs.sh`, `check-doc-rules.sh`, `check-book-blocks.sh`, `check-req-tests.sh --strict`, and `cargo test --workspace --all-features`. CI on the head, every platform.

## What to return

`.git-exclude/review-requests/021f-the-checks-that-would-have-caught-it/README.md`:
- each item: done, or why not, with what you read;
- what each new check found on its first run, and where each finding was fixed (here, in 021e, or reported);
- the CI run of the head.
