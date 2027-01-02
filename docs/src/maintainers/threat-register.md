# Threat Register

**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG.
First baseline 2026-10-02.

The register is reviewed at every release and whenever a data flow, an external integration or an authority mechanism changes (REQ-SEC-001).
The review of each release is a row of [Threat reviews](./threat-reviews.md).

Boundaries B1 to B9 are defined in requirements §3.
Every threat names its controls as requirements and the tests that verify them.
"Tests of REQ-x" means the tests that requirement carries itself.
A control that needs more than a sentence has a note under the table.

| ID | Threat | Boundary | Impact | Controls | Verified by |
|---|---|---|---|---|---|
| THR-01 | Prompt injection: workspace content, tool results, documents or answers carry text meant to steer the model | B3, B6 | Unsafe proposal | REQ-CTX-002, REQ-SEC-002, REQ-CAP-001, REQ-APR-001 | REQ-TEST-010, REQ-TEST-017 |
| THR-02 | Malformed or oversized model output | B2 | Parser hazard; silent misinterpretation | REQ-DEC-003, REQ-SEC-009, REQ-MDL-007 | REQ-TEST-004 |
| THR-03 | Unauthorized filesystem access through an action: traversal, symbolic links, case tricks, reserved names, existence probing | B3 | Read or write outside scope; information leak | REQ-DEC-007, REQ-TOOL-004, REQ-WS-011, REQ-DEC-008 | REQ-TEST-005 |
| THR-04 | Infinite or excessive computation in generated code | B5 | CPU exhaustion; a stuck task | REQ-SBX-002, REQ-TASK-009 | REQ-TEST-008 |
| THR-05 | Memory exhaustion in generated code | B5 | Host instability | REQ-SBX-002, REQ-SCHED-003 | REQ-TEST-008 |
| THR-06 | Output flood | B4, B5 | Context and storage exhaustion | REQ-SBX-005, REQ-TOOL-008, REQ-PERS-005, REQ-MCP-006 (see the note) | REQ-TEST-008 |
| THR-07 | Self-correction pollution: a failed attempt damages unrelated files | B8 | Unrecoverable workspace | REQ-TOOL-010, REQ-WS-004, REQ-WS-006 | REQ-TEST-009 |
| THR-08 | Replay of an irreversible action after a crash | B7 | Duplicate external effect | REQ-PERS-004, REQ-PERS-007, REQ-PERS-008 | REQ-TEST-007 |
| THR-09 | Capability escalation through model text, plan revision or tool chaining | B2 | Broader permissions | REQ-CAP-001, REQ-CAP-006, REQ-SEC-002 | REQ-TEST-006, REQ-TEST-017 |
| THR-10 | Malicious tool output steering the model | B3, B6 | Unsafe proposal | REQ-CTX-002, REQ-CTX-009, REQ-MCP-006 | REQ-TEST-010, REQ-TEST-012 |
| THR-11 | Network exfiltration from generated code or the worker | B5 | Data leaves the host | REQ-SBX-004, REQ-SEC-006, REQ-CONF-002, REQ-CONF-012 (`io_uring` denied; Landlock TCP rules) | REQ-TEST-008, REQ-TEST-013 |
| THR-12 | Supply chain: a vulnerable dependency, engine drift, a hostile interpreter build, a tampered release archive (the crates are THR-42) | — | Any of the above | REQ-SEC-012, REQ-ARCH-007, REQ-SBX-007, REQ-ENG-007 (the signed tag, the attestation) | REQ-TEST-014; tests of REQ-ENG-007 |
| THR-13 | Policy misconfiguration: a ceiling or profile that grants too much | B9 | Excess authority | REQ-CFG-001, REQ-CFG-004, REQ-CAP-009, REQ-SEC-014 | tests of REQ-CFG-001 |
| THR-14 | Compromise of the runtime process or the operating system | — | Everything | Out of scope beyond REQ-SEC-008, REQ-CONF-002 and REQ-ARCH-008 | accepted residual |
| THR-15 | Task flooding and scheduler exhaustion | B1 | Resource consumption | REQ-SCHED-001, REQ-TASK-012 | REQ-TEST-011 |
| THR-16 | Sensitive data exposure: secrets or private files reach the model or a remote backend | B2, B8 | Disclosure | REQ-WS-003, REQ-PRIV-001, REQ-PRIV-002, REQ-CTX-007, REQ-SEC-010 | REQ-TEST-015 |
| THR-17 | Sandbox escape through a Wasmtime flaw or a configuration error | B5 | Host access | REQ-ARCH-007, REQ-SBX-004, REQ-CONF-002, REQ-ARCH-008 | REQ-TEST-008, REQ-TEST-013 |
| THR-18 | Audit manipulation or loss | B7 | Loss of evidence | REQ-PERS-003, REQ-OBS-001, REQ-SEC-008 | REQ-TEST-003; integrity deferred to DR-010 |
| THR-19 | Timing side channel from the sandbox | B5 | Inference about the host | REQ-SBX-004 | REQ-TEST-008 |
| THR-20 | Approval spoofing: model-authored text on the approval screen | B1 | The user approves the wrong thing | REQ-APR-002, REQ-APR-008 | REQ-TEST-006 |
| THR-21 | Approval display spoofing with control, invisible or bidirectional characters | B1 | The user approves the wrong thing | REQ-APR-003, REQ-CTX-008 | REQ-TEST-006 |
| THR-22 | Approval swap: action content or grants change after approval | B7 | Unapproved execution | REQ-APR-004, REQ-APR-005, REQ-CAP-007 | REQ-TEST-006 |
| THR-23 | Host tools execute project code (build scripts, macros, tests) with the user's privileges | B5 | Arbitrary code execution | REQ-CONF-001, REQ-CONF-004, REQ-CONF-005, REQ-CONF-011, REQ-CONF-012, REQ-SBX-010 (no compiler in the runtime process; a host tool's runs are confined, in the worker) | REQ-TEST-013 |
| THR-24 | Secret leakage through child environments | B4, B6 | Credential theft | REQ-PRIV-003, REQ-MCP-001, REQ-SBX-004, REQ-CONF-011, REQ-CONF-012 | REQ-TEST-015, REQ-TEST-013 |
| THR-25 | Tool-description poisoning and definition drift from MCP servers | B6 | Prompt injection; silent behaviour change | REQ-MCP-002, REQ-MCP-003, REQ-CTX-005 | REQ-TEST-012 |
| THR-26 | Misdeclared effects: a destructive external tool presented as read-only | B6 | Unapproved destructive call | REQ-MCP-004, REQ-APR-001 | REQ-TEST-012 |
| THR-27 | Snapshot or restore through symbolic links | B8 | Intra-host exfiltration; writes outside the workspace | REQ-WS-002, REQ-WS-005, REQ-TOOL-004 | REQ-TEST-009 |
| THR-28 | Unaudited or automatic promotion into the user's tree | B8 | Silent damage to the project | REQ-WS-007, REQ-SEC-015 | REQ-TEST-009 |
| THR-29 | Inconsistency between the database and the snapshots after a crash | B7 | Corrupt recovery | REQ-WS-004, REQ-PERS-009, REQ-PERS-006 | REQ-TEST-007 |
| THR-30 | A non-local backend used as an exfiltration channel | B2 | Disclosure | REQ-SEC-010, REQ-CFG-007 (see the note) | tests of REQ-SEC-010 and REQ-CFG-007 |
| THR-31 | Local file tampering or concurrent runtimes on one data directory | B7 | Corruption; disclosure to other local users | REQ-PERS-001, REQ-SEC-008, REQ-WS-001 | tests of REQ-PERS-001 |
| THR-32 | Orphaned processes surviving cancel, deadline or crash | B5 | Resource consumption; stale writes | REQ-CONF-009, REQ-TASK-006 | REQ-TEST-008, REQ-TEST-013 |
| THR-33 | Model-based summarization laundering injected content into runtime text | B2 | Instruction bypass | REQ-CTX-004, REQ-MDL-008 | REQ-TEST-010 |
| THR-34 | Approval fatigue: routine prompts train the user to approve without reading | B1 | Human control erodes | REQ-APR-001, REQ-SEC-014 | review (REQ-SEC-014) |
| THR-35 | The dependency step as an egress channel: a declared host tool with `network = true` reaches any destination, so project content (a crafted manifest, a build script's request) can leave the host without a destination check | B5 | Disclosure | REQ-CONF-007, REQ-CAP-001, REQ-CONF-004, REQ-SEC-006 (it states the exception); see the note | REQ-TEST-013 (the offline tool cannot connect; the step runs in its own worker) |
| THR-36 | Lasting permission changes on the user's directories (Windows): `toolchain grant` writes an entry for the container on a directory the user names, two installations writing one directory's permissions at once could drop an entry, and the entries and the container profile could outlive the installation | B5, B9 | A container that can read more than intended, for longer than intended; a tool unresolvable without a reason | REQ-CONF-008, REQ-CONF-011, a named mutex per directory, `mimlys toolchain revoke --all` (see the note) | REQ-TEST-013 (`revoke` leaves the entries as they were) |
| THR-37 | Several runtimes of one user exhaust the machine's memory, CPU or model engine, each within its own bounds | B5, B9 | A machine unusable for its user; every task slow | REQ-SCHED-006 (admission, LIM-X5), REQ-SCHED-007 (engine gate), REQ-CONF-013 (CPU part, LIM-H7), REQ-OBS-009; see the note | tests of REQ-SCHED-006, REQ-SCHED-007, REQ-CONF-013 and REQ-OBS-009; [the M7b report](./m7b-report.md) |
| THR-38 | A stale or crafted admission-registry entry (same user) blocks or bypasses admission | B9 | Work stopped, or the machine-wide bound defeated | REQ-SCHED-006; the registry is outside every confinement's write set (see the note) | tests of REQ-SCHED-006 |
| THR-39 | Another process of the same user drives the daemon through its socket; or a process of another user poses as the daemon (a socket or pipe made first) | B1 | Actions in the user's name; a client's requests read by another user | REQ-SEC-016 (see the note) | tests of REQ-SEC-016 |
| THR-40 | The fitness probe's scope or tools reach a user's file, or the probe sends to a remote backend unasked | B8 | A user's project changed by a probe; a request to another machine the user did not name | REQ-MDL-011 (see the note) | tests of REQ-MDL-011 |
| THR-41 | A tool server's own process acts with the user's rights: what it reads, writes or sends is not confined (a query the model wrote for a search server leaves the machine through it with no `network` grant) | B6 | What the user's account can reach is read, changed or sent by a program the user declared, at the model's request | REQ-MCP-001, REQ-MCP-004, REQ-MCP-005, REQ-MCP-009, REQ-APR-001, THR-39's refusal of the daemon's own tree (see the note) | tests of REQ-MCP-001 |
| THR-42 | The crates on crates.io: what `cargo install mimlys` builds is what a maintainer uploaded, and nothing but the procedure ties it to the signed tag | — | A user who installs from the registry runs code that the signed tag does not vouch for | REQ-TEST-014 (the `package` job), the crates' exact `=` pins, `cargo publish --workspace --locked` from a clean checkout of the signed tag and the checks after it ([Landing and releasing](./releasing.md#how-a-release-is-cut)); see the note | REQ-TEST-014 (the `package` job); the procedure is not verified by a test |

## Notes on threats

A control that needs more than a sentence is described here.

**THR-06.**
A stream's whole copy is bounded by three times LIM-S4 or LIM-H4 (a replaced byte becomes at most three), and is cleaned and redacted before it is written, so no secret reaches the disk (REQ-PERS-005).
A result is bounded in total by LIM-I19 (REQ-MCP-006).

**THR-30.**
A non-loopback URL must be declared `remote`.
The profile's rule is checked at every start of a task, not only at creation.
Every effort level is on local backends or on one remote endpoint, so a level never changes where a task's data goes (REQ-CFG-007).
A model backend's redirect is never followed.
A TLS connection to a backend uses ring's provider and the built-in Mozilla roots, HTTP/1.1, no proxy and no redirect; an authority outside the roots is refused, even when `SSL_CERT_FILE` names it.
A name is read as written, so a loopback port can be a tunnel: declare such a backend `remote`.

**THR-35.**
The dependency step is declared by the administrator, has the effect `external_read`, asks for approval as its profile says, and has every other clause in force.
A task holds a `host_tool` grant for it (REQ-CAP-001).
The status and the approval name the step and its network (REQ-CONF-004).

**THR-36.**
A named mutex per directory is held for the whole write and waited for up to LIM-O7.
Then the write fails closed with the reason `acl_not_applied: the permissions of <dir> are being written by another runtime`.
It fails closed too, with a reason of its own, when the system will not create or wait on the lock: no write is made without the lock or on a stale base.
`mimlys toolchain revoke --all` removes every entry and the profile before an uninstall.
**Residual:** the lock's name is predictable, so another local account can hold it and delay this user's grants, which are then refused after LIM-O7 and never lose an entry.

**THR-37.**
Admission (LIM-X5), the engine gate (LIM-O12) and the CPU part of clause C (LIM-H7) bound the machine's use.
The CPU part is enforced on Windows, is best effort on macOS, and is `unavailable` in practice on Linux (the runtime's cgroup holds the runtime; `systemd-run` is the way); `status` says which.
Waiters for a slot are not ordered.
**Residual:** the registry's fail-open is visible: a runtime that cannot use the registry runs unadmitted and says so (LIM-O11).

**THR-38.**
An entry is a lock its holder keeps, so a dead holder's entry is stale at once and a reused pid keeps nothing alive.
Entries are reaped at every take, and the files are owner-only.
An entry that cannot be parsed, is a link or is another user's is refused.
`status` names the entries, `waiting` ones included.
The registry is under the user's runtime directory, outside every confinement's write set (a test on each platform's job), so a host tool can neither forge nor remove an entry.
**Residual:** a same-user process can always spend the user's own resources, and a tool server is one (THR-41).

**THR-39.**
The socket has mode 0600 in a directory of mode 0700, and both ends check both.
The identity is checked in both directions: the peer's uid; on Windows the pipe is made as the name's first instance with a DACL of the user's SID alone, and the client checks the server's owner.
A peer with no process id is refused.
The daemon's own tree (the sessions of the worker and of the MCP servers; on Windows its Job Objects) is refused, and the refusal is recorded.
The audit names the client's pid from the system's peer credentials, never the client's claim.
**Residual:** a process of the user outside the daemon's tree has the user's authority already, as it has over the user's files; a descendant that leaves its session (on Windows, one that a tool server starts in the instant before the daemon marks it) is not caught.

**THR-40.**
The probe works in a scope made by the runtime under the data directory, with the built-in read and write tools only, and it never promotes: a promotion is the user's command under any profile.
The scope is deleted at the end, and the probe is refused while the store is in use.
Only local backends are probed, unless a remote one is named and allowed; the mini-task is fixed.

**THR-41.**
A tool server is a program the administrator declares.
mimlys starts it as a child with a cleared environment (only the variables its `env_allow` names and the secrets it declares), in a session of its own (a Job Object on Windows), with the data directory as its working directory, and nothing else.
It is not confined: it has the user's rights, as any program the user starts does (RFC 014 accepted this).
mimlys controls which of its tools are shown, the effect each declares, the approval of every `external_write` and the domains it passes on as arguments.
It does not control what the server process itself reads, writes or sends.
A search server's query is the model's own text, and it leaves the machine through the server without a `network` grant.
The daemon refuses a client that stands in the server's tree, and records the refusal (THR-39).
**Residual:** the server has the user's authority.
It is revisited with the measurement of what confining a server would cost on each platform, with the network it needs (RFC 022, decision 16).

**THR-42.**
The archives are signed, attested and checked (THR-12); the crates are not.
A maintainer publishes them with `cargo publish --workspace --locked` from a clean checkout of the signed tag, and checks the registry's versions and a clean `cargo install mimlys --version X.Y.Z --locked` afterwards.
The `package` job runs `cargo publish --workspace --dry-run` on every change.
The registry token is the maintainer's and is never in CI.
**Residual:** what the registry holds is what a maintainer uploads, and nothing ties it to the signed tag but the procedure.
The Install page says so in one line.

## Residual risks, accepted

| Risk | Why accepted | Owner of the residual |
|---|---|---|
| A compromised operating system or runtime process | mimlys is one layer; it cannot defend against its own host | User, operating system |
| A user who approves without reading | The screen is rendered by the runtime and reserved for real risk; the rest is the user's attention | User |
| A deliberately misdeclared effect by an administrator | Administrators are trusted to the extent of their configuration | Administrator |
| A WASM-hosted interpreter with its own defect | Bounded by the triple guard and WASI; pinned builds | Maintainers, through pinning |
| The worker's own Landlock domain reads `/proc` (its descendant walk); a Wasmtime escape (THR-17) would see the command lines of the user's processes | The walk cannot work without it; host tools do not have it, the guest has no host filesystem, and the escape is the residual of THR-17 | Maintainers |
| On macOS an unconfined program of the same user can read the runtime's environment, `env:`-referenced secrets included, through `sysctl KERN_PROCARGS2` | macOS offers no refusal of it to an unconfined reader; host tools are refused it by their profile; the residual is the same user's own unconfined programs | User, operating system |
| A host tool can learn whether a path exists, and its size and times, outside its read set (Linux: Landlock does not cover metadata; macOS: `file-read-metadata` is needed by the loader) | No content is readable; refusing metadata breaks toolchains on both platforms | Maintainers |
| On macOS a host tool can learn the numbers of every process on the machine (not names, owners, parents or arguments) | The membership kill loop of clause K needs the listing, and no listing restricted to the sandbox exists | Maintainers |
| On macOS the runtime's sweep from outside the sandbox signals by pid, and macOS has no process handle: between the last check of a member (its start time and the three answers of `sandbox_check`) and `SIGKILL` there is a gap, measured at most 126 µs natively and 532 µs under Rosetta, in which a freed pid reused by another process of the user would be signalled | Pids are allocated in sequence: the fastest reuse measured took 25.6 s (about 100 000 forks), and a tool cannot aim a process of its own at the gap, since what it forks is a member; the sweep is otherwise exact (measured on CI) | Maintainers, operating system |
| On macOS, if the runtime dies by itself and a tool then kills the worker's sweeper and the worker, the tool's processes (still confined, still writing the workspace) live until the next start of mimlys sweeps them from `worker.json` | The runtime cannot be signalled by a tool; only a crash of the runtime leaves the window open, and the next start closes it before anything else | Maintainers |
| On macOS the membership test uses `sandbox_check`, a private call that a macOS update could change | Each worker's start verifies it on a known member and a known outsider; when it fails the sweep from outside is not used and `status` says so, leaving the in-sandbox sweeper; a CI test on the macOS jobs fails if it stops telling a member from an outsider | Maintainers, operating system |
| The Linux dependency step's worker reads `/etc/resolv.conf` and the system's certificate bundle | Both are world-readable by design and needed to resolve and verify a registry; no other worker reads anything of `/etc` or `/opt` | Administrator |
| A workspace size limit that is best-effort between step boundaries | No portable kernel quota; the worker's OS limits add a ceiling where available | Administrator |
| Information in the model's `reason` that the user chooses to believe | Labelled untrusted and separated on the screen | User |
| The audit can be rewritten or deleted by an unconfined process of the same user | Cryptographic audit integrity is deferred (DR-010); no host tool, script or built-in tool reaches the store. A tool server is such an unconfined process, and the model drives it (THR-41) | User, maintainers (DR-010) |
| A tool server reads, writes or sends anything the user's account can | A tool server is the user's own program, declared by the administrator, and runs with the user's rights as any program the user starts does; mimlys controls what it is shown and what it asks for, not what the process does | User, administrator |
| A crate of the registry is not the tagged source | The crates are published by a maintainer from a clean checkout of the signed tag; the registry gives no proof of it, and the archives, which are attested, are the other way to install | Maintainers, user |
| A release archive is not signed for an operating system, and neither the checksum nor the attestation proves the source free of defect or malice | The archive is built by the release workflow from a signed tag and attested; macOS and Windows warn of a program that is not signed, and the Install page says what they show | Maintainers, user |
| `mimlys init`'s look at an engine: another program on the engine's port answers in its place | The look is made only when asked and only to this machine (loopback); the program that answers is sent nothing secret | User |
| A killed `mimlys demo` leaves its directory until the next demo | The demo has no engine and no network, and its directory holds no task and no file of the user's | User |
| The private reporting channel has one maintainer and no fixed response time, and a fix is tested on `main`, in public, before its release | GitHub runs no CI on the private copy where a fix is prepared | Maintainers |
| A name is read as written, so a loopback port can be a tunnel to another machine | The configuration is the user's own; a backend behind a tunnel is declared `remote` (THR-30) | User |
| Fuel accounting of `call_ref` is not exact in the engine's long-term-support line, and `call_ref` is reachable through `run_wasm` | Fuel is a budget, not a bound: every run is still bounded by its deadline and its memory limit | Maintainers, through pinning |
| A tool server that ends between two calls fails the next call once, before its connection is marked ended | The call is not retried, since its effect is unknown; the call after it restarts the server | Maintainers |
| ring's TLS provider has no post-quantum key exchange: a session to a remote backend, or a download, could be recorded now and decrypted later | A local engine is on loopback, and a download is public and checked against its pinned digest; the provider with those groups is C code in every `cargo install` and would change what is sent; revisited when rustls drops ring's default provider (0.24), or when a pure-Rust provider has the hybrid groups | Maintainers |
