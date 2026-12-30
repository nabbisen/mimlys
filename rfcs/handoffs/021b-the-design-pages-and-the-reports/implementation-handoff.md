# Handoff 021b: the design pages and the reports

**Status:** done (#353, `0ad869b`, 2026-12-31). 0.17.1 is released with it. Opened 2026-12-30. [RFC 021](../../done/021-the-documentation.md), decisions 2 (rules 10 to 12, and the check of rule 11), 7, 8 and 10's design items, read with its Amendment 1. **Documentation only**, but for item 8's code text: what the program does does not change.
**Input.**
- The dev team's audit, `findings/F.md`, `G.md`, `H1.md`, `H2.md` and `I.md`, under `.git-exclude/review-requests/documentation-audit/`.
- The map of facts with more than one home, `.git-exclude/reviewed/documentation-restructure/duplicates.md` (`dup A…`, `dup B…`), and the reading of the design pages, `design-pages.md` beside it.
- What 021a carried here: `.git-exclude/review-requests/021a-the-pages-for-users-and-the-reference/carried-to-021b.md`.
**Base.** `main` with 021a and 021c landed, and the commit that carries this handoff.

## The rule

**The code at 0.17.0 is the truth**, as in 021a. One thing is different here: **the requirements are normative.** Where a requirement and the code differ, read both, and decide which one is wrong:
- the requirement describes what the code does less exactly, or less well than the code does it: the requirement changes (item 6 gives one, rollback's coverage);
- the code does less than a requirement asks, in a way a user or a boundary could feel: **stop on that point**, say so in the request, and leave both. That is a defect, and it goes to its own handoff.

**Move, never lose.** Every fact that leaves a page is in its home afterwards; the request lists the moves.

**The section numbers of the external design never change** (decision 7). A section whose content moves keeps its heading and one line that says where the content is.

## Items, in this order

1. **Semantic line breaks** (rule 10), alone, as the first commit: every page under `docs/src/maintainers/` but the reports. A line holds a sentence, or one clause of a long one; a table row stays one line. **Show that the rendered text is unchanged:** for each page, the text with its whitespace collapsed is the same before and after (a short script, in the request with its output), and `mdbook build` gives the same HTML once whitespace is collapsed.
2. **External design** (decision 7):
   - §19.1's sample → a link to the configuration page; the rules of validation stay, made true (dup A1 and A2, by the code);
   - §19.2's table → a link to the command line (dup B38); `ready:`, the exit codes (101 and §20.1's `SIGABRT` exception, decision 10) and the signals stay as rules, the paragraph on signals as a list;
   - the parts of §19.4 and §19.5 that are for a user → links (dup B17, B10);
   - §10.1 keeps how a card is rendered and kept safe; the keys are the command line's (dup B7);
   - §14.1 → a link to the storage page's table (dup B12), and §14.3 and §14.4 take the snapshot internals that 021a carried (the links never followed, the 40 hops, the staging name in hexadecimal);
   - §22.1 to §22.5 → **Landing and releasing** (item 5); their headings stay with a link; §22.6's heading loses its history;
   - §23 → **Baseline and milestones** (item 7), its heading kept with a link;
   - §24: two columns, the id and the sections that carry it; every id points at a section that carries it, REQ-CLI-010 to 012 included (H2-14, G-25);
   - inline history and the words of the work out (rule 1, rule 5), in the text and in the headings; a heading keeps its REQ ids; the links to the anchors that change follow;
   - the book's parts named as they are now (lines 1389 to 1391 and 1432 on `main`: "For new users" is gone);
   - the findings of `H1.md` and `H2.md`, and the map's rows whose home is here.
3. **Requirements** (decision 7):
   - headings `### REQ-XXX-nnn Title · T` (the milestone goes); `check-req-tests.sh`'s comment follows, and the script still finds every `T`;
   - the bodies without history, without the words of the work, and without the startup's tags ("(D-02, C-01)", "(A-10; …)", "(FR-098 of the draft)"); an RFC as a link where it gives the reason;
   - §0 gains the index of the features that cut across sections;
   - §26 and Appendix A → Baseline and milestones;
   - decision 10's items: INV-14, REQ-SCHED-001 (and REQ-CLI-007), REQ-MCP-002, REQ-SEC-011, REQ-ENG-004, REQ-PLAT-001's reason, the line on the unused REQ-TASK id;
   - the findings of `G.md`.
4. **Architecture** becomes the entry to the Design part (decision 7: the components with the daemon and the registry; one step; the order in which the pages decide; where each thing is specified; a reading order). The findings of `F.md` for it (F-2 to F-7).
5. **Landing and releasing** (new, `docs/src/maintainers/releasing.md`): external design §22.1 to §22.5 with repository guards' rows for the same jobs (the release, the book, the tested blocks, the sign-off, the model jobs), and the rules for landing a change.
6. **The registers and repository guards** (decision 7):
   - limits: the living status line; Basis says why and links a report; "Range" as decision 10 defines it, with "no key" on each row that has a range and no key; the rows the code cites and the register lacks; LIM-E4's basis (decision 10); the `operator` column named for what it means (F-17);
   - **rollback's coverage:** REQ-WS (the requirement at `requirements.md:316` on `main`), external design §7.2's `workspace_write` row and §14 say what the code does: snapshots cover the whole workspace, a path that LIM-W4 or LIM-W5 name included, and the exclusions apply when a workspace is made and when it is promoted (`snapshot.rs:513, 640, 747, 924`; `workspace.rs` about 648; `snapshot.rs:751-753`). Read those lines first: if the walks do exclude, the pages stay;
   - the threat register: short control cells and notes; the review log → **Threat reviews** (`threat-reviews.md`), as it stands, with its newest row in the short form (a line, linking to the CHANGELOG or the RFC); F-25's residuals;
   - repository guards: an index table, then one section per job or script with the same fields; the hostile corpus, the Verus proof and the timing rule as sections of their own; the "state on" lines out; `check-license-files.sh` and its test (021c) listed; the landing rules → Landing and releasing;
   - the maintainers' glossary made true (dup A7; B-20), the exact companion of Words used in this book;
   - the findings of `F.md` for these pages.
7. **The reports** (decision 8): the as-of line of each; the index page `maintainers/reports.md`; **Baseline and milestones** (`maintainers/milestones.md`) from external design §23, requirements §26 and Appendix A; the corrections I-5, I-8, I-14, I-22, I-25; "superseded, see …" where I-13, I-16 and the sweeper of I-18 stand; the "M2 report" cited by its two figures (decision 8). `SUMMARY.md` gains the four new pages where decision 3 puts them.
8. **Code text**, and nothing else:
   - `readiness.rs:93` and `messages/first_hour.rs:149`: the book's place is "Your model" (021a moved it); a test that asserts the text follows;
   - `rejection.rs:24`: the doc comment of `Denied` without "an effect the profile does not allow" (no stage does that);
   - `DeniedReason::PromoteNotAllowed` stays in the vocabulary (it is covered); external design §6.4 says that this release produces it nowhere.
9. **The check of rule 11** (decision 2): a script in `scripts/`, run by the `rules` job, over the pages the rule names, with fixtures that make it fail and a `--mutants` mode as `test-check-license-files.sh` has. Its allow-list names each line it must accept with its reason: `CONTRIBUTING.md`'s rules (they quote the words), and the program's messages quoted as printed (`cli.md`'s "by a release before 0.16", `messages.rs:2423`). Run it last, on the whole book.

## Checks

- `sh scripts/check-doc-refs.sh`, `check-rfcs.sh`, `check-book-blocks.sh`, `check-req-tests.sh` (still "0 of 219"), the new check and its fixtures.
- `cargo test -p mimlys --test error_kinds_list --test contract_page --test book_guard`, and the tests of the messages of item 8 (by the thermal rule).
- `mdbook build docs` and `python3 -I scripts/book/check-links.py`: every link and anchor resolves.
- **Sizes:** each page's words and longest line, before and after; the words of history and of the work per page, before and after (the reading's table in `design-pages.md` is the before).

## Pull request

One pull request: item 1 as its first commit, then one commit per page or new page. Sign off every commit (DCO).

## What to return

`.git-exclude/review-requests/021b-the-design-pages-and-the-reports/README.md`: every finding of `F.md` (those not done by 021a or 021c), `G.md`, `H1.md`, `H2.md` and `I.md`, and every map row of yours, with its outcome; every move; every point where a requirement and the code differed, and which one you judged wrong, with the lines; the proof of item 1; the checks' output and the sizes.
