# Handoff 018c — The release archives (release 0.15, phase 3)

**Status (2026-12-02): ready.**

**RFC.** [RFC 018](../../accepted/018-the-first-hour.md), decision 7, with its refinement of 2026-12-02. **From.** The scope of 0.15, authorized by the owner on 2026-11-30, whose answers fix the shape:
- the owner's signed tag is the human approval, and CI automates the rest;
- CI never holds the owner's key;
- no paid signing.

**Specification** (written before this handoff): **REQ-ENG-007**, and **external design §22.1**, whole. §22.1 is the source of truth for every behaviour below.

**Purpose.** A newcomer installs mimlys without a Rust toolchain, and can check that what they downloaded is what this repository built from the owner's tag.

**Embargo:** none. **Independent of 018b-6:** both can go at once, on separate branches.

## Today

These are as found on `main` at `a9a52e0`; check them.

- **Workflows:** `ci.yml` and `interpreters.yml`; there is no release workflow. Actions are pinned by commit hash with a comment naming the version, and the toolchain is `dtolnay/rust-toolchain` at a pinned commit.
- **The Rosetta job** (`ci.yml`, `rosetta`) builds `--target x86_64-apple-darwin` on `macos-latest` after `softwareupdate --install-rosetta`. Reuse its steps.
- **The binaries:**
  - `mimlys` and `mimlys-worker` are bins of `crates/mimlys` (other bins there are test-only: check each one's `required-features`);
  - `LICENSE`, `NOTICE` and `README.md` are at the root.
- **No key file in the repository.** The owner's public key is on GitHub (`gh api users/nabbisen/gpg_keys`, or `https://github.com/nabbisen.gpg`). Its primary fingerprint is `25757DA6CBF7022C4E14CCAC1B3066B87DB99A34`. Release tags `0.7.1` to `0.14.0` are signed with it.
- **The release practice until now:** the architect makes the GitHub release by hand after the tag. From 0.15 the workflow drafts it (§22.1, step 4).

## Items

1. **`.github/release-signing-key.asc`:** the owner's public key, armoured, exported as GitHub serves it. Check that its primary fingerprint is the pin, and paste that output in the request.
2. **`scripts/verify-release-tag.sh <tag>`,** exactly as §22.1 step 1 says.
   - **The keyring:** an empty `GNUPGHOME` of its own, made in a temporary directory and removed afterwards.
   - **What decides:** the parsed `VALIDSIG` primary-key fingerprint, never the human-readable output.
   - **On refusal:** exit non-zero with one line naming the reason.
   - **Portable bash:** it runs on the Ubuntu runner only, but make no GNU-only assumption you do not need.
3. **`.github/workflows/release.yml`,** exactly as §22.1 says:
   - the triggers;
   - the tag check as the first job;
   - the five builds, `--locked`, with the toolchain pinned as in `ci.yml`;
   - the archives;
   - the smoke test of each unpacked archive on its own runner, in a temporary data directory;
   - on a tag only: `SHA256SUMS`, one attestation per archive (`actions/attest-build-provenance` pinned by hash) and a **draft** release.
   - **Permissions** as §22.1 says, job by job.
   - **The pull-request dry run** keeps the archives and `SHA256SUMS` as artifacts for three days.
4. **The smoke test's data directory.** Use the platform variables the suites already move (`XDG_DATA_HOME` and the like), or a `--config` naming a temporary `data_dir`. Show in the request that the runner's own data directory was not written.
5. **The guard.** If `ci.yml` or `docs/src/maintainers/repository-guards.md` lists the workflows or their rules, add `release.yml` there. No change to what `ci.yml` runs.
6. **The CHANGELOG:** `### Added`, ready-made archives for five targets, with `SHA256SUMS` and build attestations. Install wording waits for 018d (the book).

## Tests

**The workflow is its own test:** its pull-request run is the evidence. Open the PR so that it touches `release.yml`, and let the dry run go through. It must show:
- **the tag check:**
  - the latest release tag (`0.14.0`) **accepted**;
  - **refused:** an unsigned annotated tag, a tag signed by a key generated in the job, a lightweight tag, and a tag whose name is not the workspace version, each with its reason;
- **five archives,** each with the five files at the right place (list each archive's contents in the log);
- **the smoke test** on each of the five runners: `--version` and the demo's `--json` (`completed`, `promoted: true`);
- **`SHA256SUMS`** written and checked back (`sha256sum -c`).

**The publication cannot run on a pull request.** Show its steps as written, and say what was checked by reading only: permissions, the draft flag, the pinned hashes.

## Mutations

Run each against the script, locally or in the dry run, and report what refuses:
1. the fingerprint check removed, so any good signature passes: the job-made key must then be accepted, showing that the check is what refuses it;
2. the version check removed;
3. the human-readable `gpg` output parsed instead of `VALIDSIG`. Say how a key with the owner's name in its user id would pass.

## Return

- **The review request** at `.git-exclude/review-requests/018c-release-archives/README.md`, citing RFC 018 and §22.1.
- **What it holds:**
  - the dry run's id, and each job's result;
  - the archives' listings, the smoke tests' output, and `SHA256SUMS`;
  - the tag check's five verdicts;
  - the key file's fingerprint;
  - the mutations;
  - CI's usual run, with every skip against its baseline: not served 28, 28, 21 and 25; skipped 0, 0, 0 and 2; other skips 0, 0, 0 and 2.
- **Questions expected and welcome:**
  - **if `ubuntu-22.04` or `ubuntu-22.04-arm` is not offered,** say what is, and do not choose a newer floor yourself;
  - **if an archive's binary needs something** the target machine may not have (a runtime DLL on Windows, for example), report it.
- **Never:** push a tag, publish a release, or run the publication job by any means.
