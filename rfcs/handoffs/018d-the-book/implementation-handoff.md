# Handoff 018d — The book, published and rewritten for a newcomer (release 0.15, phase 4)

**Status (2026-12-03): PRs 1 to 3 landed at `abb1c15`** (`.git-exclude/reviewed/handoff-018d/README.md`); **018d-4 landed at `b98ba4e`** (`.git-exclude/reviewed/handoff-018d-4/README.md`); **018d-5 landed at `038036d`** (`.git-exclude/reviewed/handoff-018d-5/README.md`); **018d-6 landed at `cac5f8b`** (`.git-exclude/reviewed/handoff-018d-6/README.md`). Nothing further is open in this handoff.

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
