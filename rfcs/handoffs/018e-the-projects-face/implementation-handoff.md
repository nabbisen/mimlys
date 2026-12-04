# Handoff 018e — The project's face (release 0.15, phase 5)

**Status (2026-12-03): landed at `ee6036d`** (`.git-exclude/reviewed/handoff-018e/README.md`); **018e-2 landed at `8471c1b`** (`.git-exclude/reviewed/handoff-018e-2/README.md`). Nothing further is open in this handoff.

**RFC.** [RFC 018](../../accepted/018-the-first-hour.md), decision 9. **From.** The scope of 0.15, authorized by the owner on 2026-11-30:
- contributions accepted, under the DCO;
- private vulnerability reporting turned on, with the owner's authorization.

**Specification:** **REQ-ENG-010**, and RFC 018 decision 9.

**Purpose.** A person who finds a bug, a vulnerability or a change to offer knows where it goes, what to give, and what happens to it, without asking.

**Embargo:** none. **Independent of 018b-6 and 018d-5.**

## Today

These are as found on `main` at `c67c855`; check them.

- **There is no `SECURITY.md`, `CONTRIBUTING.md`, issue template or pull-request template.**
- **The license is Apache-2.0** (`LICENSE`, the workspace's `license`).
- **Private vulnerability reporting is on.** Its form is at `https://github.com/nabbisen/mimlys/security/advisories/new`.
- **The `internal` error's ending** points at `https://github.com/nabbisen/mimlys/issues` and asks for `mimlys --version` and `mimlys status --json` (external design §18).
- **The commits on `main` have no `Signed-off-by:` trailer.** From this handoff on, every commit of a pull request has one, the dev team's included (`git commit -s`).

## Items

1. **`SECURITY.md`:**
   - **How to report:** GitHub's private vulnerability reporting, with the form's address, and nothing else. **No email address, personal or other, appears in any file of this handoff.**
   - **What counts:** a way past one of mimlys's boundaries. Name them, linking the book's "What mimlys may do to your machine":
     - the sandbox;
     - the worker's confinement;
     - the private workspace and promotion;
     - approval;
     - the redaction of secrets;
     - the daemon's checks of who connects;
     - the release archives' tag check and attestations.
   - **What does not:** a model choosing badly within what it was granted. That is the design, and it belongs in an ordinary issue.
   - **What is supported:** the latest release only, until 1.0.
   - **What happens next, honestly.** One maintainer reads it, at no fixed time. A fix is made in private and released, and the report is published with it. Credit is given unless the reporter declines. Promise no response time.
2. **`CONTRIBUTING.md`:**
   - **The terms:** contributions are welcome, under the Developer Certificate of Origin. Quote the DCO 1.1 text, or link it at `https://developercertificate.org/`, and say how to sign off with `git commit -s`. There is no CLA. The license is Apache-2.0, inbound and outbound.
   - **How a change goes:**
     - an issue first for anything beyond a small fix;
     - a design change goes through an RFC (`rfcs/`, its README);
     - every change is reviewed by the architect;
     - history stays linear: rebase, no merge commits;
     - CI must pass, and the book's command blocks follow §22.3.
   - **Where the rules live:** the requirements and the external design in the book's maintainers' part, and `docs/src/maintainers/repository-guards.md`.
   - **Keep it short.** It points to those documents, and does not repeat them.
3. **The sign-off check,** `scripts/check-dco.sh`, a job of its own in `ci.yml` on `pull_request` only. A new job never changes what an existing one runs.
   - **Every commit** between the base and the head must carry `Signed-off-by: <author name> <author email>`, equal to the commit's own author.
   - **Merge commits are refused** too: history is linear.
   - **The job checks out with `fetch-depth: 0`** and holds no permission beyond `contents: read`.
4. **The templates:**
   - **`.github/ISSUE_TEMPLATE/bug.yml`** (an issue form) asks for:
     - what you did;
     - what you expected, and what happened;
     - `mimlys --version`;
     - the platform;
     - `mimlys status --json`, with a line asking the reporter to look it over for anything they would rather not share. It holds paths, and a path can hold a name;
   - **`feature.yml`;**
   - **`config.yml`:** blank issues off. It links to:
     - private reporting for a vulnerability, "do not open an issue";
     - the book;
   - **`.github/PULL_REQUEST_TEMPLATE.md`:** what and why, the issue or RFC, the requirement ids, the tests, and the sign-off.
5. **The README** links `CONTRIBUTING.md` and `SECURITY.md` in its links section. The book's introduction links them once.
6. **The CHANGELOG:** `### Added`, how to report a vulnerability, and how to contribute.

## Tests

- **`check-dco.sh`,** with a committed test like `test-verify-release-tag.sh`'s: a throwaway repository in a temporary directory. It accepts a signed-off commit, and refuses each of these with its own reason:
  - no trailer;
  - a trailer naming another person;
  - a merge commit.
- **The PR itself passes the new job:** its commits are signed off.
- **The issue forms parse:** GitHub shows a form's errors on the repository's "New issue" page, so open that page for the PR's branch if the forms can be previewed. Otherwise check them against GitHub's issue-form schema, and say how.
- **A search:** no file of this handoff holds an email address (`grep -E '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}'` on them). Paste its empty output.

## Mutations

1. `check-dco.sh` accepting any `Signed-off-by:`, not the author's: its test fails.
2. `check-dco.sh` not refusing a merge commit: its test fails.

## Return

- **The review request** at `.git-exclude/review-requests/018e-the-projects-face/README.md`, citing RFC 018 decision 9 and REQ-ENG-010.
- **What it holds:** each file's full text, the check's test output, the mutations, and CI's run, with every skip against its baseline (28, 28, 21, 25; 0, 0, 0, 2; 0, 0, 0, 2).
- **Questions expected:** a promise in `SECURITY.md` that one maintainer could not keep. Say so, rather than soften it yourself.

## After review: 018e-2

**Status (2026-12-04): done**, landed at `8471c1b` with the review's wording of item 2. Small, one PR. External design §22.4 is written (it was missing, and turned `main`'s documentation job red from `4fb8ace` until `a8a214f`).

1. **A place for a question** (question 5). With blank issues off, a newcomer who has a question, neither a bug nor a feature, has nowhere to go and may be confused. Add `.github/ISSUE_TEMPLATE/question.yml`:
   - what you are trying to do;
   - what you have read (a page of the book, if any);
   - `mimlys --version`, not required.

   The chooser then offers a bug, a feature, a question, private reporting and the book. Validate the form as you did the others.
2. **Updating a branch on GitHub** (question 4). In `CONTRIBUTING.md`, after the sign-off commands, one line: GitHub's "Update branch" merges, and the check refuses a merge commit; choose "Update with rebase", or rebase locally. A suggestion committed from a review has no sign-off either; the same commands add it. **This was wrong** (the dev team's finding): only the commit's author can add the sign-off the check wants. The landed wording is: make the change in a commit of your own instead. No repository setting is used for this: the owner keeps the repository's configuration plain.

**Answered:**
- **Question 1:** the architect reworded "What happens next" in `SECURITY.md`, in the landed commit `ee6036d`. A fix is prepared in private where it can be, and tested on `main` before its release, because GitHub runs no CI on a temporary private fork. A report with no fix is published with what is known.
- **Question 2:** accepted. A reporter without a GitHub account has no private channel. REQ-ENG-010 allows no address in project files.
- **Question 3:** right. A no-reply address is not personal; §22.4 says so.
- **Question 6:** the README's links to new pages answer 404 until 0.15.0 is published. That is expected, and checked at the publication.
- **Decisions 1 to 11:** accepted, the Rust test `dco_rule.rs` included.

**Tests:** the issue forms validated, as before, and the chooser seen on GitHub after landing (by the architect).

**Return:** `.git-exclude/review-requests/018e-2-after-review/README.md`.
