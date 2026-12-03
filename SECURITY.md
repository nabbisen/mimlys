# Security

## How to report a vulnerability

Report it privately, through GitHub's private vulnerability reporting:

**<https://github.com/nabbisen/mimlys/security/advisories/new>**

That form is the only channel, and it needs a GitHub account. **Do not open a public issue or pull request for a vulnerability.**

Say which version (`mimlys --version`), which platform, what you did, and which boundary it got past.

## What counts

A way past one of mimlys's boundaries. [What mimlys may do to your machine](./docs/src/what-mimlys-may-do.md) says what they promise and what they do not.

- **The sandbox:** generated code runs in WebAssembly, with no network.
- **The worker's confinement:** an action that runs code or a host tool runs in a separate process that the operating system confines. `mimlys status` says what yours enforces.
- **The private workspace and promotion:** a task works on a copy, and its changes reach your own files only through a promotion you approve.
- **Approval:** what needs your approval does not run without it, and the card you are shown is mimlys's own, never written by the model.
- **The redaction of secrets** that you configure.
- **The daemon's checks of who connects:** another user, and the daemon's own workers and tool servers, are refused.
- **The release archives' tag check and attestations** (archives from 0.15.0): an archive is built only from a tag signed with the pinned key, and carries GitHub's build attestation.

## What does not

A model choosing badly within what it was granted. mimlys bounds what a model may do; it does not make the model's choices good. That is the design, and it belongs in an [ordinary issue](https://github.com/nabbisen/mimlys/issues/new/choose).

## What is supported

The latest release only, until 1.0.

## What happens next

- One maintainer reads the report, at no fixed time. No response time is promised.
- A fix is prepared in private where it can be. GitHub runs no CI on the private copy where a fix is prepared, so a fix is tested on `main`, in public, in the time before its release.
- The report is published with the release that fixes it. A report with no fix (a limit of what a platform can confine) is published with what is known, and what you can do meanwhile.
- You are given credit, unless you decline it.
