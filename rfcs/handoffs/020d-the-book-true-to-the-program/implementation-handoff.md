# Handoff 020d: the book true to the program

**Status.** Open (2026-12-29). RFC 020 Amendment 3, which holds every decision this handoff applies. **Documentation only:** what the program does does not change.
**Input.** The dev team's audit, `.git-exclude/review-requests/documentation-audit/` (its README and `findings/A.md` … `findings/I.md`, 275 findings). The finding ids below (`A-7`, `H2-16`) are that audit's.
**Base.** `main` at the commit that carries this handoff (on 0.17.0, `7cfcf13`).

## The rule

**The code at 0.17.0 is the truth.** Where a page and the code differ, the page changes. If the code looks wrong instead, stop on that finding, say so in the request, and leave the code. Read the deciding code yourself before changing a sentence: the audit's readers quote both sides, but "probable" and "unsure" are questions until you have read the code.

## Scope

**In 020d:** every finding whose kind is `wrong`, `stale`, `inconsistent`, `gap`, `broken-link`, `misleading`, `duplicate` or `jargon`, on every page of the book (`docs/src/`) and in `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `ROADMAP.md` and `CHANGELOG.md`. It also takes the `messy` findings that are small structure:
- a heading that does not match its content (B-8, C-7, D-26, E-20, E-26, H1-15, H2-3);
- a dangling lead-in (C-20, D-7);
- a section that sends the reader to itself (H2-19);
- a paragraph rendered as a heading (H1-14);
- stray rules (H2-13);
- a misplaced section (A-13);
- a sentence that says the same thing twice (E-23);
- the garble of C-4.

**Not in 020d (it is 020e's, written while 020d is reviewed):**
- splitting long paragraphs and table cells (B-5, C-2, D-18, A-14, E-7, H1-26, F-32's cells);
- taking change history and work-process words out of the **maintainers'** normative pages (G-3, H1-24, H2-15, F-27, I-28's maintainers' part).

**One exception belongs here:** a handoff that stands for a release ("from 014d", "from 018b-8") becomes the release ("from 0.14", "from 0.15").

## Items

1. **The pages for users** (slices A to E): `introduction`, `getting-started`, `install`, `what-mimlys-may-do`, `uninstalling`, `upgrading`, `how-a-task-runs`, `several-tasks`, `glossary`, `when-something-goes-wrong`, `running-as-a-daemon`, `reference/*`, and `README.md`, `CONTRIBUTING.md`, `SECURITY.md`.
   - Fix each finding of its files.
   - Apply Amendment 3 items 4 to 7: no work-process words; history moved to `upgrading.md`; limit ids given as values; one home per fact; the decisions on what writes to your project, where the registry is (a `run/` row in storage's table, linked from the others), and the model named.
   - **C-6:** the `daemon restart` blocks take `--config "$config"`, as every other block of the page does.
   - **D-22:** the configuration page says that an unresolvable secret reference stops the whole configuration, for every command. Its example of `backend_unusable` becomes a script that cannot be read: a missing key can no longer reach `Backend::make` (`config.rs:1296`; `backends.rs:380-390`).
2. **The maintainers' pages** (slices F, G, H1 and H2):
   - fix each finding that is not 020e's;
   - apply Amendment 3 item 3 (the status line; no "v1") and item 7:
     - INV-14, REQ-SCHED-001 (and REQ-CLI-007), REQ-MCP-002, REQ-SEC-011, REQ-ENG-004;
     - the exit codes and §20.1's `SIGABRT` exception;
     - the register's "Range" with "no key" on every row that has a range and no key;
     - LIM-E4's basis;
     - REQ-PLAT-001's reason;
     - the line on the unused REQ-TASK id;
   - external design §24:
     - one row for each of REQ-CLI-010, REQ-CLI-011 and REQ-CLI-012;
     - every row that points at a section that does not carry the requirement points at the one that does (H2-14, G-25);
     - REQ-WS-012's title is the requirements page's.
3. **The milestone reports** (slice I), by Amendment 3 item 7:
   - an as-of line at the top of each;
   - an index page `maintainers/reports.md` in `SUMMARY.md` under a "Reports" entry, with the six as its children;
   - the corrections I-5, I-8, I-14, I-22 and I-25;
   - "superseded, see …" where I-13, I-16 and I-18 stand.

   Nothing else in them is rewritten.
4. **The M2 report** (F-20, G-15, I-27). Look for it in the repository's history (`git log --all -- '*m2*'`).
   - If it existed, cite it as it was.
   - If it never did, the rows and requirements that cite it say what was measured at M2 and that no report of it is in the book.
5. **ROADMAP, CHANGELOG, CONTRIBUTING:** Amendment 3 item 7 (ROADMAP; CHANGELOG link definitions and the garble) and item 4 (CONTRIBUTING's "architect"). **No tracked page of the book and no root file cites a `.git-exclude/` path or "the owner's archive"** (item 5).
6. **The "unsure" findings: settle each one by the code,** and write in the request how it was settled. The lead has settled these:
   - **C-22:** the page is right. On Windows the data directory is created with a protected DACL of the current user alone, and brought back to it at every start (`mimlys-exec/src/confine/windows.rs:1268-1300`). No change.
   - **H2-17:** INV-14 as Amendment 3 words it.
   - **A-4:** Amendment 3.
   - **G-12:** Amendment 3. `cargo metadata` gives 1.95 as the highest `rust-version` of a dependency (Wasmtime 48's `wiggle-*`).
   - **D-22:** item 1 above.
   - **D-29:** the range in the heading widens to REQ-CFG-007.
   - **H1-27:** the sentence says the column came with schema 3 and that the store is at 4.
   - **E-18:** take the revision from the output of CI's rypsok job (the `status` line). If no run shows it, the example writes the revision as `<negotiated>`, and the text says that it is the one both sides agree on.
   - **C-10, H2-9:** the known limit stays, labelled "known limit, open since 0.15", unless a test shows it fixed.
   - **I-3, I-6, I-12, I-19:** records. The as-of line is all.
   - **F-19:** the register says it governs the values, and that a page that repeats one cites its id ("never repeat" goes).
   - **F-26:** no new threat in this handoff. Write in the request whether you think one is owed.
7. **Code, where its text is wrong, and nothing else:**
   - `model probe`'s help, "the first two" → `incomplete` and `plans_only` (D-5, `cli.rs:341`);
   - the comments of F-22 (`limits.rs:81-87`, `:263-271`) and H1-16 (`mimlys-core/src/context.rs:46`);
   - the line for REQ-ENG-008 in `scripts/req-test-map.txt`: met structurally by `.github/workflows/book.yml` and the tests under `scripts/book/`.

   Then `sh scripts/check-req-tests.sh` names no requirement. Say if a test asserts the old help text.

## Checks

- `sh scripts/check-doc-refs.sh`, `sh scripts/check-rfcs.sh`, `sh scripts/check-book-blocks.sh` and `sh scripts/check-req-tests.sh` pass.
- Your link and anchor script from the audit finds nothing broken.
- CI runs the tested blocks of every page (book-blocks, book-blocks-run and the model job's `tested=model` blocks): a block you change must still pass there.
- Build locally only by the thermal rule.

## Pull request

**One pull request, one commit per group,** so that each group is reviewed on its own:
1. pages for users;
2. reference pages;
3. maintainers' registers, architecture, contract, guards and glossary;
4. requirements;
5. external design;
6. reports;
7. ROADMAP, CHANGELOG and CONTRIBUTING;
8. code text.

Sign off every commit (DCO).

## What to return

A request README beside the audit's, `.git-exclude/review-requests/020d-the-book-true-to-the-program/README.md`. It holds:
- **a table of every finding:** done (the commit), settled with no change (why, with the code's path and line), or 020e's;
- every finding where the code looked wrong instead of the page;
- the "unsure" settlements;
- the checks' output;
- anything you found that the audit did not.
