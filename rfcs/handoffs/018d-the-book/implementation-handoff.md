# Handoff 018d — The book, published and rewritten for a newcomer (release 0.15, phase 4)

**Status (2026-12-03): ready.**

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
