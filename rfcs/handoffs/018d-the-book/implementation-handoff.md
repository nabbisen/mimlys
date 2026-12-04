# Handoff 018d — The book, published and rewritten for a newcomer (release 0.15, phase 4)

**Status (2026-12-03): PRs 1 to 3 landed at `abb1c15`** (`.git-exclude/reviewed/handoff-018d/README.md`); **018d-4 landed at `b98ba4e`** (`.git-exclude/reviewed/handoff-018d-4/README.md`); **018d-5 landed at `038036d`** (`.git-exclude/reviewed/handoff-018d-5/README.md`); **018d-6 landed at `cac5f8b`** (`.git-exclude/reviewed/handoff-018d-6/README.md`); **018d-7 landed at `de64b64`** (`.git-exclude/reviewed/handoff-018d-7/README.md`); **018d-8 landed at `2055677`** (`.git-exclude/reviewed/handoff-018d-8/README.md`). Nothing further is open in this handoff: the next change to the check is a Markdown parser, in the release that prepares 1.0 (ROADMAP).

**RFC.** [RFC 018](../../accepted/018-the-first-hour.md), decision 8, and its 018d row. **From.** The scope of 0.15, authorized by the owner on 2026-11-30. The owner's answer on publishing: not only at release tags. The owner configured Pages to build from a workflow.

**Specification** (written before this handoff):
- **REQ-ENG-008** and **external design §22.2:** the published book;
- **REQ-ENG-009** and **external design §22.3:** tested blocks;
- **§22.1:** the floors, what a user checks, and what mimlys writes outside its data directory;
- **§19.6:** `demo` and `init`;
- **§18:** the error kinds, whose words "When something goes wrong" uses.

**Purpose.** A newcomer reads one path, from "before you start" to a first promoted change, on their own platform, in a book that matches what they installed. Every command they copy works, because CI ran it.

**Embargo:** none. **Independent of 018b-6.**

## Today

These are as found on `main` at `f242daa`; check them.

- **The book** is `docs/` (mdbook 0.5.4, built by `ci.yml`'s rules job and published nowhere). `SUMMARY.md` has three parts. "For new users" holds Getting started, How a task runs, Running as a daemon, and Storage.
- **`README.md`** has a long Quick start, and the upgrade history.
- **No page tests its blocks.** REQ-CLI-007 asks for tested examples on the storage and operation pages, and has none yet.
- **`init`'s template** cites `https://github.com/nabbisen/mimlys` (§19.6, until this handoff).
- **`toolchain revoke --all`** removes the Windows grants and deletes the AppContainer profile (`toolchain.rs`, `revoke_all`). Read it before writing "Uninstalling".

## Three PRs, in order

Each PR is based on the one below it. **When a lower PR changes after review, bring the change up by cherry-pick, never by merge** (018b's lesson).

### PR 1: the publication (§22.2)

1. **`.github/workflows/book.yml`,** exactly as §22.2 says: the triggers, the root from the release GitHub marks latest (its tag checked by `verify-release-tag.sh`), `/dev/` from `main`, `site-url` per book, the permissions, and the pinned actions.
2. **The decoration:** a script of the workflow's (`scripts/book/`), applied to built HTML. It adds the version line to every page of both books, the banner to every `/dev/` page, and links that resolve: same page if it exists, else the root.
3. **The dry run** on the PR: both books built and decorated, kept as an artifact for three days, and nothing deployed.

### PR 2: tested blocks (§22.3)

1. **`scripts/check-book-blocks.sh`,** a job of its own in `ci.yml`. A new job never changes what an existing one runs.
2. **`crates/mimlys/tests/book_blocks.rs`,** the runner, on the three platforms. It runs embedded, not served; if it must enter `NOT_SERVED`, give the reason.
3. **The existing pages for new users marked:**
   - each command block gets its mark and its twin, written now where missing;
   - each `bash`/`console` block becomes `sh`;
   - the content is unchanged otherwise, and PR 3 rewrites it.
   - The check passes on this PR.

### PR 3: the pages (RFC 018 decision 8)

1. **The README** (decision 8):
   - what mimlys is and is not;
   - what you need per platform;
   - four steps: install, `demo`, `init`, a first task;
   - links.
   - The upgrade history moves to "Upgrading".
2. **Getting started as one path,** in the nine steps of decision 8.
   - **Install:** each archive, the floors (glibc 2.34, macOS 11, Windows needing nothing more), and the checks (`sha256sum -c` / `Get-FileHash`, `gh attestation verify`). Then the unsigned program's warning: what macOS and Windows show, and how to proceed, cited from Apple's and Microsoft's own pages with the version they describe. Never guess the wording. `cargo install --locked mimlys` stays as the other way.
   - **Tidying up** names what mimlys writes outside its data directory (§22.1).
3. **New pages,** as decision 8 lists:
   - "What mimlys may do to your machine";
   - "When something goes wrong", in the words mimlys prints;
   - "Uninstalling", per platform, with Windows's `toolchain revoke --all` first, and why;
   - "Upgrading";
   - "Running several tasks", rewritten with the daemon;
   - a glossary for users.
4. **PowerShell beside `sh` for every command,** and each platform's limits where they matter, not on the first page.
5. **`init`'s template** cites `https://nabbisen.github.io/mimlys/`, and its test is updated. Do the same for any other link a user meets (help text, messages).
6. **`SUMMARY.md`:** the new-user part in the path's order.
7. **The CHANGELOG:** `### Changed` (the book published, the README).

**"When something goes wrong" quotes only words the code prints.** Take each from the messages module or a test's output, not from memory. Name, in the request, the source of each quoted line.

## Tests

- **PR 1:** the dry run's two books, with a decorated page of each shown in the request (its HTML around the version line and the banner), and a root page whose `/dev/` twin does not exist (the link falls back to the root).
- **PR 2:**
  - the check failing on each of its refusals, shown on a scratch page in a scratch run of the script, not committed;
  - the runner on the three platforms, with each tested block's page and position in its output.
- **PR 3:** every block of the new pages marked. On each platform the tested blocks run, the path from `demo` through a first promoted change included, with the fake backend standing in for a model where the page says a model is used.

## Mutations

1. **The decoration skipped on one page** (PR 1): the dry run's check that every page has the version line must fail. Write that check.
2. **A `sh` block without its twin** (PR 2): the check fails.
3. **A tested block that exits non-zero** (PR 2): the runner fails, naming the page and block.
4. **The root built from a tag that `verify-release-tag.sh` refuses** (PR 1, a mutant on a throwaway PR as in 018c-2): the run fails before deploy.

## Return

- **The review request** at `.git-exclude/review-requests/018d-the-book/README.md`, citing RFC 018, §22.2 and §22.3.
- **What it holds:**
  - the three PRs;
  - the dry run;
  - the decorated pages;
  - each tested block's result per platform;
  - the mutations;
  - CI's run, with every skip against its baseline (not served 28, 28, 21 and 25; skipped 0, 0, 0 and 2; other skips 0, 0, 0 and 2).
- **Questions expected and welcome:**
  - a page of decision 8 that does not fit the path;
  - a block that cannot be tested and fits no reason;
  - a message the code prints that would mislead a reader of "When something goes wrong". That is a defect of the message, and goes back as a question.
- **Never:** deploy the site from a branch, or run the deploy job by any means but its own trigger on `main`. Deploying happens only after the architect lands PR 1.

## After review: 018d-4

**Status (2026-12-03): done** (landed at `b98ba4e`). These are the answers to 018d's questions that change something, and two findings of the review. §22.2 and §22.3 are amended first. Build on `main` at or after the commit that carries this section. One PR.

1. **A published release rebuilds the book by dispatch** (question 2). The `github-pages` environment deploys from `main` only: one branch policy, `main`, read from the repository's settings. So a deploy on `release: published`, which runs on the tag's ref, would be refused at the first release.
   - **Today:** `book.yml` builds and deploys on that event.
   - **Needed:** on `release: published`, one job only, with `permissions: actions: write` and nothing else, runs `gh workflow run book.yml --ref main`. The build and deploy jobs gain `if: github.event_name != 'release'`.
   - **The dispatched run** is an ordinary `workflow_dispatch` on `main`, which already builds the root from `releases/latest`.
2. **mdbook installed in every run, never from a cache** (the lead's finding): `cargo install mdbook --version 0.5.4 --locked` in `book.yml`, with no `actions/cache` step. `ci.yml`'s rules job may keep its cache, since it publishes nothing.
3. **A committed test of the block check's refusals** (the review's mutation survived).
   - **The finding:** with `bash` removed from the refused languages in `check-book-blocks.sh`, the check still passed on the repository, because no page holds a `bash` block. Nothing in CI would see the rule go.
   - **Needed:** commit the fixture pages the request showed on a scratch tree (no mark, two marks, a reason outside the set, a twin missing either way, each refused language, and a control that passes), and a test script the check's job runs after the check.
   - **Each refusal** must be seen with its own reason.
4. **Links and anchors inside `/dev/`'s book are checked** in every build and dry run (§22.2). The build fails on a broken one. Use the check you ran by hand.
   - **First, fix the two broken anchors** (`reference/host-tools.html#what-a-tool-may-do-in-the-workspaces`) (question 10).

**Answered with no change:**
- **Question 1 (the audit):** the yanked crate was bumped by the architect, at `55a36ce`.
- **Question 3:** the pin's agreement is already checked (`book.yml`, "the pin is release.yml's").
- **Question 4:** the wider dry-run triggers are right.
- **Question 5:** `CARGO_BIN_EXE_*` is built by the same `cargo test`.
- **Question 6:** Windows's `init` blocks stay untested, as `model` or `machine`.
- **Question 7:** the figures were checked against their evidence (9 of 10, `m4-report.md`; 16 384, `m8-report.md`; about 4.7 GB in two parts, as the publisher lists the file).
- **Questions 8 and 9:** right.
- **The Microsoft quotes** ("Windows protected your PC", "Run anyway") are SmartScreen's words.

**Tests:**
- **item 1:** the dry run can show only the jobs' conditions. Show `gh workflow run`'s line, and read the conditions back in the request;
- **item 2:** the dry run's log, with no cache step;
- **item 3:** the check's job, with each fixture's verdict;
- **item 4:** the dry run's link check, with its count.

**Mutations:**
1. `bash` removed from the refused languages (the review's): the fixture test fails;
2. one internal link broken on a scratch page of `/dev/`'s book, on a throwaway PR: the link check fails.

**Return:** `.git-exclude/review-requests/018d-4-after-review/README.md`, with CI's skips against the baseline (28, 28, 21, 25; 0, 0, 0, 2; 0, 0, 0, 2).

## After review: 018d-5

**Status (2026-12-03): done** (landed at `038036d`, rebased by the architect on 018e). Small, one PR. §22.3 is amended first.

1. **The block check admits a list of languages and refuses the rest** (018d-4's question 1; the lead confirmed it in the code).
   - **Today:** `check-book-blocks.sh` refuses a fixed list of shell names, case-sensitively, and takes any other language for an output block. So `Bash`, `SH`, `PowerShell`, `ksh`, `dash`, `csh` or `nu` passes unmarked and untested.
   - **Needed, as §22.3 now says:**
     - `sh` and `powershell` are command languages;
     - `text`, `toml`, `json` and `diff` are output and configuration languages;
     - anything else, or none, is refused, naming the language. A wrong case is refused with the spelling to use.
   - **Fixtures:** the 12 refused-language fixtures stay, and fixtures for `Bash`, `SH`, `PowerShell`, `ksh` and `nu` are added. The test reads the allowed list from the check, so a language added there without a fixture fails, as today's test does for refused ones.
   - **If a page for new users uses another language today,** say which, and whether it belongs on the list. Do not add it silently.
2. **Fixtures for the check's structural refusals** (018d-4's question 3): a missing `README.md`, no "For new users" part, and a linked page that is not a file. Each must be refused with its own reason.

**Answered with no change:**
- **Question 2:** the 0.15 tag will contain the dispatch job. The architect checks, at the publication, that a `workflow_dispatch` run of Book appears on `main`.
- **Question 4:** the bare `<version>` was the architect's, in §22.2's banner text, and is fixed.
- **Question 5:** mdbook compiled by the runner's `rustc` is acceptable. It builds HTML, not what a user runs.

**Mutations:**
1. `ksh` taken for an output language (the check's old behaviour): a fixture fails;
2. a case-insensitive comparison: `SH` passes, and its fixture fails.

**Return:** `.git-exclude/review-requests/018d-5-after-review/README.md`, with CI's skips against the baseline.

## After review: 018d-6

**Status (2026-12-04): done** (landed at `cac5f8b`). Two fixtures, one PR; the check's code changes only if a fixture shows it must. §22.3 is amended first: it now names what the check refuses because it cannot read it (018d-5's question 1).

1. **`<pre>` with attributes** (the architect's mutation survived). In `check-book-blocks.sh`, the pattern `<pre([ \t\/>]|$)` narrowed to `<pre>`: every verdict stayed as written, because `read-pre.md` holds a bare `<pre>`. So `<pre class="language-ksh">`, which mdbook renders as a block the runner never runs, would pass unseen. Add a fixture with an attribute, and one with `<PRE>` in capitals if the check folds case there (it does: `tolower`).
2. **A widely spaced thematic break** (the lead's survivor). With the thematic-break line of `content()` removed, every verdict stayed as written. The line is what keeps `*     *     *` from being refused as indented code. Add a passing fixture holding such a rule, followed by a marked block, so that removing the line fails the test.

**Answered with no change:**
- **Question 1:** yes, §22.3 names them now, as a class with its members.
- **Question 2 (a Markdown parser):** not in 0.15. The awk reader with its fixtures, and the runner held to the check's counts, are enough for the pages we have. Raise it again if a third round of reading fixes is needed.
- **Decision 2** (free words after an output language): right.
- **Decision 3** (no CHANGELOG entry): right.
- **The awk:** gawk only, which is what CI has. A script that relies on gawk says so in its header, if it does not already.

**Mutations:**
1. the `<pre` pattern narrowed to `<pre>`: the new fixture fails;
2. the thematic-break line of `content()` removed: the new fixture fails.

**Return:** `.git-exclude/review-requests/018d-6-after-review/README.md`, with CI's skips against the baseline. Every commit is signed off (`git commit -s`): the `dco` job is on `main` from 018e.

## After review: 018d-7

**Status (2026-12-04): done** (landed at `de64b64`). One PR, on `main` at or after the commit that carries this section. **From:** the owner's finding of 2026-12-04, that the README shows `mimlys demo --yes` and `mimlys init` twice. **Specification:** §22.3, "Which shell, at a glance", and REQ-ENG-009, amended first.

**Today** (as read on `main` at `8780dc0`; check it). Neither GitHub nor the book shows a block's language, and no twin carries a label:
- **28 of the 37 pairs** on the 13 pages for new users are the same text in both shells. The reader sees each command twice: in the README, all four steps (`cargo install mimlys --locked`, `mimlys demo --yes`, `mimlys init`, `mimlys run …`).
- **The 9 pairs that differ** (`getting-started.md` 114, 164, 212, 235, 259; `install.md` 27, 63; `uninstalling.md` 39, 61) do not say which block is for which platform. A Windows reader meets the `sh` block first.

**Items:**
1. **The check** (`check-book-blocks.sh`) admits `both-shells` and refuses, each with its own reason:
   - twins of the same text, byte for byte (the reason says to write the command once, `both-shells`);
   - a twin, or a block for one platform, without its label; a `both-shells` block under a label;
   - `both-shells` on a `powershell` block, or beside `unix-only` or `windows-only`.

   The label is the last paragraph before the block, and is exactly `On Linux and macOS:` or `On Windows:`. A `<!-- tested -->` marker may stand between the label and the fence. The header comment states the rule.
2. **The runner** (`tests/book_blocks.rs`) runs a `both-shells` block with `sh -e` on Linux and macOS and as a `powershell` block on Windows. Its counts stay equal to the check's. `tests/book_examples.rs` reads a `both-shells` block after its marker as it reads a `sh` one today. Say what, if anything, it needed.
3. **The pages:**
   - every identical pair becomes one `both-shells` block;
   - every differing pair gets its two labels.

   Change no command. Where the prose before a pair said "in another terminal" or the like, it still reads right before one block. The README's four steps then show each command once.
4. **`repository-guards.md`'s row** for the `book-blocks` jobs names the new refusals and `both-shells`.
5. **The CHANGELOG:** 0.15 is not released, so amend 018d's entry under `[Unreleased]`, `### Changed`, and add none. Today it says "with PowerShell beside every `sh` block". It should say instead that a command the same in both shells is shown once, and a command that differs is labelled `On Linux and macOS:` and `On Windows:`. Its list of what the check refuses names the new refusals.

**Tests:**
- **One fixture for each new refusal:**
  - identical twins;
  - a `sh` twin with no label;
  - a `powershell` twin with no label;
  - `On Windows:` before a `sh` twin;
  - a `both-shells` block under a label;
  - `both-shells` on a `powershell` block;
  - `both-shells` with `unix-only`.
- **The control page** holds a `both-shells` block, a labelled pair with a `<!-- tested -->` marker between label and fence, and a labelled `unix-only` block.
- **A runner unit test:** a `both-shells` block is run on this platform, whichever it is.
- **After the change,** a scan of the pages finds no identical pair and no unlabelled twin. Paste its output, before and after.

**Mutations:**
1. the identical-twins refusal removed: its fixture fails;
2. the label compared without its colon, or case-insensitively: a fixture fails (add one if none does);
3. the runner skipping `both-shells` blocks on Windows: the check's and the runner's counts differ, and the test fails.

**Return:** `.git-exclude/review-requests/018d-7-after-review/README.md`, with:
- the README's "Four steps" as rendered, before and after;
- CI's skips against the baseline (28, 28, 21, 25; 0, 0, 0, 2; 0, 0, 0, 2).

Every commit is signed off (`git commit -s`).

## After review: 018d-8

**Status (2026-12-05): done** (landed at `2055677`, rebased onto 018g-2 with no change). One PR, on `main` at or after the commit that carries this section. §22.3 is amended first: "A command is shown once", "Which renderer judges", the unclosed `<!--`, and "What the check does not see".

1. **One command, shown once** (question 1). A `unix-only` block next to a `windows-only` one of the same text is refused, as identical twins are. The text is compared as for twins.
2. **A label over its own block only** (question 4). A label over an output block, over another label or over nothing is refused.
3. **A near-label** (question 5, the part a line reader can see). Over any command block, a paragraph that is a label in another case, without its colon, or in emphasis is refused, naming the exact label. Inline HTML that shows nothing is not chased: it is a limit, named in §22.3.
4. **A command block holds printable ASCII, tabs and line ends only** (question 2). Any other character is refused, naming its line and its code point (`U+00A0`). No command of the pages has one today: confirm it.
5. **The platform word is written last** (question 6): `sh,tested,both-shells`, not `sh,both-shells,tested`. The same for `unix-only` and `windows-only`.
6. **A label on a page's first line** (the lead's surviving mutation). A fixture's first line is its verdict today, so no fixture can hold one. Change the test so that one can (a verdict in another place, or a fixture of `structure/`), and add the fixture: a label on the first line passes.
7. **Getting started's first paragraph** (question 9). "Each block says whether CI runs it" is false to a reader, who sees no info string. Say what is true: CI runs the page's blocks on Linux, macOS and Windows, except those that need something a test machine lacks (a download, a model, your own machine's folders). Say how the reader tells those apart, and check that each such block's text says so. If one does not, say which.
8. **`repository-guards.md`'s row** names the new refusals. The CHANGELOG's 018d entry names items 1 to 4 among the check's refusals.

**Answered:**
- **Decisions 1 to 7:** accepted.
- **Decision 8 (the unclosed `<!--`):** kept. §22.3 names it, among what the check cannot read as it is rendered.
- **Question 3 (raw HTML that hides a block with its label):** not chased in awk. A tag can sit in a code span that runs across lines, so a line reader cannot tell a tag from text. No page has raw HTML but the marker, and every change to these pages is reviewed. §22.3 names it as a limit.
- **Question 7:** both renderers judge. `README.md` is read on GitHub, the book's pages in the book and on GitHub too; the stricter reading wins (§22.3).
- **Question 8 (a parser):** yes, but not in 0.15. In the release that prepares 1.0, a Markdown parser replaces the line reader (ROADMAP, 0.15's "Next"). The pages are right today, and the check holds them.
- **`8e4314f`'s message:** left in history. `16a75cc`'s message corrects it, and the row and the header are right.

**Tests:**
- a fixture for each new refusal, each with its own reason;
- the control page passes with a `both-shells` block whose text contains a tab;
- **identical twins that are `untested`** (the architect's surviving mutation: with the identical-twins refusal limited to `tested` blocks, every verdict stayed as written). Three of the README's four duplicates were `untested=model` or `untested=install`. Add the fixture.

**Mutations:**
1. item 1's comparison removed: its fixture fails;
2. item 4's range widened to all of Latin-1 (`U+00A0` let through): its fixture fails;
3. item 5's order check removed: its fixture fails;
4. the identical-twins refusal limited to `tested` blocks: the new fixture fails.

**Return:** `.git-exclude/review-requests/018d-8-after-review/README.md`, with CI's skips against the baseline. Every commit is signed off (`git commit -s`).
