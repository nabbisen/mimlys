# Handoff 018e — The project's face (release 0.15, phase 5)

**Status (2026-12-03): ready.**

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
