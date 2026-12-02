# Handoff 018c — The release archives (release 0.15, phase 3)

**Status (2026-12-02): items 1 to 6 landed at `f6d6a33`** (`.git-exclude/reviewed/handoff-018c/README.md`); **018c-2 landed at `f242daa`** (`.git-exclude/reviewed/handoff-018c-2/README.md`). **018c is done**; three small edges of the floors step are carried to 018f (RFC 018's 018f row).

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

## After review: 018c-2

**Status (2026-12-03): done** (landed at `f242daa`). These are the answers to 018c's questions, written into external design §22.1 first. Build on `main` at or after the commit that carries this section.

1. **An exact compiler** (question 4). `RELEASE_RUSTC` in `release.yml`'s `env` names one version, and the toolchain step installs exactly it.
   - **Set it now** to the `rustc` of `main`'s latest green CI run, and say which run. The release candidate (018f) sets it again.
   - **The build step prints `rustc -vV`** and fails if the version is not `RELEASE_RUSTC`.
   - **`ci.yml` does not change.**
2. **Windows links the C runtime statically** (question 2): `-C target-feature=+crt-static` for `x86_64-pc-windows-msvc` only, through that job's `RUSTFLAGS` or a target-scoped `[target.…]` setting in the workflow. Not in `.cargo/config.toml`, which every build would read.
   - **The smoke test fails** if either `.exe` names `VCRUNTIME140.dll`, or any `vcruntime`/`msvcp` DLL.
   - **The demo still passes** on the static build.
3. **macOS 11 for both targets** (question 6): `MACOSX_DEPLOYMENT_TARGET=11.0` in both macOS jobs. The smoke test reads each binary's minimum (`vtool -show-build`, or `otool -l` for `LC_BUILD_VERSION` or `LC_VERSION_MIN_MACOSX`) and fails unless it is 11.0.
4. **The glibc floor is checked** (question 1): the Linux smoke test fails if any `GLIBC_` symbol of either binary is above 2.35, and prints the highest.
5. **One attestation for every archive** (question 5): one `attest-build-provenance` step whose `subject-path` names `dist/*.tar.gz` and `dist/*.zip` (check the action's syntax for several paths). The five named steps go.
   - **The step is not run before a tag,** so say how the pattern was checked: by reading the pinned action's source, as you did, and by a `ls` of the same patterns in the dry run's `sums` job.
6. **A tampered tag in the test** (the review's case). In the made-key tree:
   - **the case:** a signed tag whose message was altered after signing (a new tag object from the signed one's text with a line added, made by `git mktag`);
   - **the verdict:** refused, `the signature is bad`;
   - **add it to `--mutants`** with the `BADSIG` refusal removed. The verdict must then still be a refusal, by the `VALIDSIG` count, with the other reason. Make the mutant's expected result say so: the layers are two, and the test shows both.

**Answered with no change:**
- **The floor's runner:** `ubuntu-22.04` and its arm runner, as used (question 1).
- **The registry and the AppContainer profile** outside the data directory (question 3): the demo's promise is about the person's project, tasks and configuration, and stays true. §22.1 now lists what mimlys writes outside the data directory, for the book's "tidying up" (018d).
- **The unsigned binaries** (question 7): as §22.1 says.
- **The untested tag path:** it is first run in 018f. Proposed there: a pre-release tag the owner signs, whose draft is deleted after. The owner decides then.

**Tests:** the dry run again, showing:
- `rustc -vV` equal to `RELEASE_RUSTC` on each of the five jobs;
- each new check passing, with what it read;
- the tampered verdict, and its mutant.

**Mutations,** each reported as the dry-run step or local run that fails:
1. `RELEASE_RUSTC` set to a version different from the installed one;
2. the Windows job without `+crt-static`;
3. one macOS job without `MACOSX_DEPLOYMENT_TARGET`.

If one of these can only be shown in a dry run, put the mutants on a throwaway branch with a draft PR of its own, never on the work's branch. Say which run showed each, then close that PR and delete the branch.

**CHANGELOG:** the `### Added` line names the floors (glibc 2.34, macOS 11, and Windows needing nothing more). **Return:** `.git-exclude/review-requests/018c-2-after-review/README.md`.
