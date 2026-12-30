# Handoff 021c: the root files, the policy's words and the packages

**Status:** done (#351, `a0c62c2`, 2026-12-30). 0.17.1 is released with it. Opened 2026-12-30. [RFC 021](../../done/021-the-documentation.md), decisions 2 (its home in `CONTRIBUTING.md`), 11 (but `README.md`, which is 021a's), 12 and 13, and decision 10's code text. **What the program does does not change.**
**Input.** The dev team's audit, `findings/F.md` (F-41 to F-48 for ROADMAP and the CHANGELOG; F-9, F-11 for the contract page) and `findings/A.md` (A-17 for CONTRIBUTING), under `.git-exclude/review-requests/documentation-audit/`.
**Base.** `main` at the commit that carries this handoff.
**Runs beside 021a:** the files do not overlap. It must land before 021b begins, since 021b reflows the external design that item 4 changes.

## The rule

The code at 0.17.0 is the truth, as in 021a. The CHANGELOG's released entries are what was said at each release: they do not change, but for item 2's garble and link definitions.

## Items

1. **`ROADMAP.md`** (decision 11), in this order and in about one screen:
   - a status line: the latest release (0.17.0, 2026-12-29); no release is scoped;
   - **1.0.0: not planned.** It is released only on the owner's explicit confirmation, asked as its own question; until then every release is a 0.x minor or patch;
   - **candidates, not scheduled,** one line each with why it waits: toml with TOML 1.1 (it would change what the configuration file accepts); similar 3 (only if the diffs it writes stay byte for byte); Wasmtime 60 (within its first year, by 2027-08); adaptive effort, part two; host paths under grants (DR-016, DR-017); LIM-X1 made configurable; `cargo` inside a Windows AppContainer (no remedy exists);
   - **not planned:** today's "Not in v1", under that name;
   - **how a release is made:** the four gates, four lines;
   - **the releases so far:** one row each: version (linked to its release), date, what it brought in a phrase, its RFC.

   The per-release scope tables, the milestone table, "After 0.11", the 1.0 definition and the RFC table leave it (the CHANGELOG, `rfcs/README.md` and git's history hold them). No `.git-exclude/` path stays.
2. **`CHANGELOG.md`:**
   - the opening paragraph says what a version number means now (decision 12), with no "Before 1.0.0";
   - each version heading gets its link definition at the end of the file: `[0.17.0]: https://github.com/nabbisen/mimlys/releases/tag/0.17.0`, for every release from 0.7.0 (each has a GitHub release);
   - the garble at :152 ("a record of its holds a word", C-4) is mended to what it meant;
   - nothing else in a released entry changes. 0.17.0's lead ("1.0.0, when it comes, follows …") is what was said at the release, and stays.
3. **`CONTRIBUTING.md`:** "Every change is reviewed by the architect" becomes "by a maintainer" (A-17); a section **"Writing the documentation"** holds RFC 021 decision 2's twelve rules, each in one or two lines, and says that the check of rule 11 holds four of them.
4. **The policy's words** (decision 12), in `docs/src/maintainers/contract.md` and external design §22.6, and in nothing else of the external design:
   - the page's second paragraph: "**Frozen at 0.16.0.** 0.17.0 changes no part this page covers. A defect is fixed in a patch of the latest release; a fix that must change a covered part is announced in the changelog." "1.0.0, when it comes …" and "1.0.0 waits for it" go;
   - "What a change is, from 1.0.0" becomes what holds now: the kinds stay as they are, named for what they are (a change that is not an addition; an addition; a fix), each with the release it comes in (a minor release; a minor release; a patch);
   - "How long a version stays readable": "is announced in the changelog, and comes only in a minor release";
   - the contract page's two tables keep their form (`contract_page.rs`); its environment variables' cell becomes a list under the table, and the cell links to it;
   - the exit codes' row adds 101 as not covered (F-9).

   The promise does not change: the page's Patch bullet already says that a fix changes no covered part. If you find a sentence that would change it, stop and ask.
5. **`SECURITY.md`:** "The latest release only." 
6. **The packages** (decision 13):
   - `crates/mimlys/README.md`, written for crates.io: what mimlys is, in three sentences; `cargo install mimlys --locked`, and that it installs `mimlys` and `mimlys-worker` together (and the interpreter's step, as `install.md` gives it); links to the book, the releases, the repository and SECURITY. Absolute links only; no command block (inline code), so that the book's block check has nothing to hold there.
   - `crates/mimlys/Cargo.toml`: `readme = "README.md"`, and `description`, `keywords` and `categories` from the workspace (add `command-line-utilities` to the workspace's categories). Its own description goes.
   - `LICENSE` and `NOTICE` in each of the six crates' directories, byte for byte the root's, and a check in `scripts/` (run by the `rules` job) that fails when one differs or is missing, with a fixture that shows it failing.
   - `cargo package --list -p <crate>` for each of the six shows them: put the output in the request.
7. **Code text** (decision 10, the last item), and nothing else:
   - `model probe`'s help, "the first two" (`crates/mimlys/src/cli.rs:342`): name the two classes (`incomplete` and `plans_only`) (D-5);
   - the comments of LIM-I9 (`crates/mimlys-core/src/limits.rs:81-87`): the register lists it, or 021b adds it; say which you found (F-22);
   - the observation marker's comment (`crates/mimlys-core/src/context.rs:46`): the marker as it is written, without the `action` attribute it never carries (H1-16);
   - `scripts/req-test-map.txt`: REQ-ENG-008 met structurally by `.github/workflows/book.yml` and the tests under `scripts/book/` (G-6, F-30). Then `sh scripts/check-req-tests.sh` names no requirement.

   Say if a test asserts the old help text.

## Checks

- `sh scripts/check-doc-refs.sh`, `sh scripts/check-rfcs.sh`, `sh scripts/check-book-blocks.sh`, `sh scripts/check-req-tests.sh`, the new license check and its fixture.
- `cargo test -p mimlys --test contract_page` and the tests of the help text, if any (by the thermal rule).
- `cargo package --list` for each crate, as item 6 says. Do not publish.

## Pull request

One pull request, one commit per item. Sign off every commit (DCO).

## What to return

`.git-exclude/review-requests/021c-the-root-files-and-the-packages/README.md`: each item with its commit; the findings F-9, F-11, F-41 to F-48 and A-17, each done or settled; the checks' output and the six package lists; anything you found besides.
